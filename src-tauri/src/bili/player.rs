use crate::bili::client::BiliClient;
use crate::bili::models::{DashStream, PlayInfo, Quality, SubtitleTrack};
use crate::error::{AppError, AppResult};
use serde_json::Value;
use std::collections::HashMap;

const API: &str = "https://api.bilibili.com";

/// qn 到清晰度名称的兜底映射
fn quality_name(qn: i64) -> &'static str {
    match qn {
        6 => "240P 极速",
        16 => "360P 流畅",
        32 => "480P 清晰",
        64 => "720P 高清",
        74 => "720P60 高帧率",
        80 => "1080P 高清",
        100 => "智能修复",
        112 => "1080P+ 高码率",
        116 => "1080P60 高帧率",
        120 => "4K 超清",
        125 => "HDR 真彩色",
        126 => "杜比视界",
        127 => "8K 超高清",
        _ => "未知清晰度",
    }
}

/// 收集一个 DASH 流的所有候选地址（baseUrl + backupUrl）
fn collect_urls(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for key in ["baseUrl", "base_url"] {
        if let Some(s) = v[key].as_str() {
            out.push(s.to_string());
        }
    }
    for key in ["backupUrl", "backup_url"] {
        if let Some(arr) = v[key].as_array() {
            out.extend(arr.iter().filter_map(|x| x.as_str().map(String::from)));
        }
    }
    out
}

/// 优先官方 bilivideo.com CDN：B 站有时把 PCDN 节点放在 baseUrl，
/// 这类节点在部分网络下不可达（音频轨加载失败）。
fn pick_url(v: &Value) -> String {
    let urls = collect_urls(v);
    urls.iter()
        .find(|u| u.contains("bilivideo.com"))
        .cloned()
        .or_else(|| urls.first().cloned())
        .unwrap_or_default()
}

/// 获取某视频分 P 的播放信息（DASH 流 + 可用清晰度）
pub async fn play_info(
    client: &BiliClient,
    bvid: &str,
    cid: i64,
) -> AppResult<PlayInfo> {
    // fnval=4048 请求全部 DASH 编码变体，fourk=1 放开 4K
    let data = client
        .get(
            &format!("{}/x/player/wbi/playurl", API),
            vec![
                ("bvid".into(), bvid.to_string()),
                ("cid".into(), cid.to_string()),
                ("qn".into(), "127".into()),
                ("fnval".into(), "4048".into()),
                ("fnver".into(), "0".into()),
                ("fourk".into(), "1".into()),
                ("platform".into(), "pc".into()),
            ],
            true,
        )
        .await?;

    let current = data["quality"].as_i64().unwrap_or(0);
    let accept_q: Vec<i64> = data["accept_quality"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_i64()).collect())
        .unwrap_or_default();
    let accept_desc: Vec<String> = data["accept_description"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();

    let accept_qualities: Vec<Quality> = accept_q
        .iter()
        .enumerate()
        .map(|(i, &qn)| Quality {
            qn,
            name: accept_desc
                .get(i)
                .cloned()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| quality_name(qn).to_string()),
        })
        .collect();

    let dash = &data["dash"];
    let videos = dash["video"].as_array().cloned().unwrap_or_default();
    let audios = dash["audio"].as_array().cloned().unwrap_or_default();

    // 选最高码率音频
    let best_audio = audios
        .iter()
        .max_by_key(|a| a["bandwidth"].as_i64().unwrap_or(0))
        .map(pick_url)
        .unwrap_or_default();

    // 按清晰度分组视频，优先 AVC(codecid=7) 以获得最好兼容性
    let mut by_qn: HashMap<i64, Vec<Value>> = HashMap::new();
    for v in videos {
        let qn = v["id"].as_i64().unwrap_or(0);
        by_qn.entry(qn).or_default().push(v);
    }

    let mut streams: HashMap<i64, DashStream> = HashMap::new();
    for (qn, mut list) in by_qn {
        list.sort_by_key(|v| {
            // AVC(7) 优先，其次按带宽降序
            let codec = v["codecid"].as_i64().unwrap_or(7);
            (if codec == 7 { 0 } else { 1 }, -v["bandwidth"].as_i64().unwrap_or(0))
        });
        let video_url = list
            .first()
            .map(pick_url)
            .ok_or_else(|| AppError::parse("DASH 视频流为空"))?;
        streams.insert(
            qn,
            DashStream {
                video_url,
                audio_url: best_audio.clone(),
                quality: qn,
                quality_name: quality_name(qn).to_string(),
            },
        );
    }

    if streams.is_empty() {
        return Err(AppError::parse("未解析到可用的 DASH 流（可能需要登录或版权限制）"));
    }

    let duration = data["timelength"].as_i64().unwrap_or(0) / 1000;

    Ok(PlayInfo {
        accept_qualities,
        current_quality: if streams.contains_key(&current) {
            current
        } else {
            *streams.keys().max().unwrap_or(&current)
        },
        streams,
        duration,
    })
}

/// 拉取视频 CC 字幕列表（/x/player/wbi/v2）。
/// 未登录或无字幕时返回空列表而不是报错（字幕是可选项）。
pub async fn subtitle_list(
    client: &BiliClient,
    bvid: &str,
    cid: i64,
) -> AppResult<Vec<SubtitleTrack>> {
    let data = match client
        .get(
            &format!("{}/x/player/wbi/v2", API),
            vec![("bvid".into(), bvid.to_string()), ("cid".into(), cid.to_string())],
            true,
        )
        .await
    {
        Ok(v) => v,
        Err(e) => {
            println!("[subtitle] 拉取字幕列表失败（按无字幕处理）：{e}");
            return Ok(Vec::new());
        }
    };

    let subtitles = &data["subtitle"]["subtitles"];
    let arr = match subtitles.as_array() {
        Some(a) => a,
        None => {
            println!("[subtitle] 响应无 subtitles 数组（该视频无 CC 字幕或接口未开放）");
            return Ok(Vec::new());
        }
    };
    println!("[subtitle] 接口返回 {} 条原始字幕", arr.len());

    Ok(arr
        .iter()
        .filter_map(|s| {
            let url = s["subtitle_url"].as_str().unwrap_or("");
            if url.is_empty() {
                return None;
            }
            let url = if url.starts_with("//") {
                format!("https:{url}")
            } else {
                url.to_string()
            };
            Some(SubtitleTrack {
                id: s["id"].as_i64().unwrap_or(0),
                lan: s["lan"].as_str().unwrap_or("").to_string(),
                lan_doc: s["lan_doc"].as_str().unwrap_or("字幕").to_string(),
                subtitle_url: url,
            })
        })
        .inspect(|t| println!("[subtitle] 轨道: {} ({})", t.lan_doc, t.lan))
        .collect())
}

/// 下载 B 站字幕 JSON 并转换为 SRT 文本。
/// JSON body: { body: [{ from, to, content }] }
pub async fn subtitle_srt(client: &BiliClient, url: &str) -> AppResult<String> {
    let resp = client.get_response(url, Vec::new()).await?;
    let json: Value = resp.json().await?;
    let body = json["body"]
        .as_array()
        .ok_or_else(|| AppError::parse("字幕 JSON 缺少 body 数组"))?;

    let mut srt = String::new();
    for (i, item) in body.iter().enumerate() {
        let from = item["from"].as_f64().unwrap_or(0.0);
        let to = item["to"].as_f64().unwrap_or(from + 2.0);
        let content = item["content"].as_str().unwrap_or("");
        if content.trim().is_empty() {
            continue;
        }
        srt.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            srt_time(from, false),
            srt_time(to, false),
            content.trim()
        ));
    }
    Ok(srt)
}

/// 秒 → SRT 时间 `HH:MM:SS,mmm`
fn srt_time(sec: f64, dot: bool) -> String {
    let ms = (sec.max(0.0) * 1000.0).round() as u64;
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1000;
    let milli = ms % 1000;
    let sep = if dot { '.' } else { ',' };
    format!("{h:02}:{m:02}:{s:02}{sep}{milli:03}")
}
