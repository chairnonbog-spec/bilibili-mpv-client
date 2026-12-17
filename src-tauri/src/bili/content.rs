use crate::bili::client::BiliClient;
use crate::bili::models::{VideoCard, VideoDetail, VideoPage};
use crate::error::AppResult;
use serde_json::Value;

const API: &str = "https://api.bilibili.com";

/// 去除搜索标题中的 <em class="keyword"> 高亮标签
fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

/// 大数字转中文简写（1.2万 / 3.4亿）
pub(crate) fn format_count(n: i64) -> String {
    if n >= 100_000_000 {
        format!("{:.1}亿", n as f64 / 100_000_000.0)
    } else if n >= 10_000 {
        format!("{:.1}万", n as f64 / 10_000.0)
    } else {
        n.to_string()
    }
}

fn fmt_duration_secs(secs: i64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}", m, s)
    }
}

pub(crate) fn fmt_date(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

fn s(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or("").to_string()
}

/// 首页推荐
pub async fn recommend(client: &BiliClient, refresh_idx: i64) -> AppResult<Vec<VideoCard>> {
    let data = client
        .get(
            &format!("{}/x/web-interface/wbi/index/top/feed/rcmd", API),
            vec![
                ("ps".into(), "20".into()),
                ("refresh_idx".into(), refresh_idx.to_string()),
            ],
            true,
        )
        .await?;
    let mut cards = Vec::new();
    if let Some(items) = data["item"].as_array() {
        for it in items {
            // 仅保留普通视频（含 bvid）
            let bvid = s(it, "bvid");
            if bvid.is_empty() {
                continue;
            }
            // 新推荐接口 aid 常为 null，实际 id 藏在 id 字段
            let aid = it["aid"].as_i64()
                .or_else(|| it["id"].as_i64())
                .unwrap_or(0);
            let cid = it["cid"].as_i64().unwrap_or(0);
            cards.push(VideoCard {
                bvid,
                aid,
                cid,
                title: s(it, "title"),
                pic: s(it, "pic"),
                owner: it["owner"]["name"].as_str().unwrap_or("").to_string(),
                mid: it["owner"]["mid"].as_i64().unwrap_or(0),
                duration: fmt_duration_secs(it["duration"].as_i64().unwrap_or(0)),
                play: format_count(it["stat"]["view"].as_i64().unwrap_or(0)),
                danmaku: format_count(it["stat"]["danmaku"].as_i64().unwrap_or(0)),
                pubdate: fmt_date(it["pubdate"].as_i64().unwrap_or(0)),
                reason: it["rcmd_reason"]["content"].as_str().map(|x| x.to_string())
                    .or_else(|| it["rc_reason"]["content"].as_str().map(|x| x.to_string())),
            });
        }
    }
    Ok(cards)
}

/// 搜索视频
pub async fn search(client: &BiliClient, keyword: &str, page: i64) -> AppResult<Vec<VideoCard>> {
    // 首次冷启动（WBI 密钥刚拉取）偶发返回空，做一次重试
    let mut data = client
        .get(
            &format!("{}/x/web-interface/wbi/search/type", API),
            vec![
                ("search_type".into(), "video".into()),
                ("keyword".into(), keyword.to_string()),
                ("page".into(), page.to_string()),
            ],
            true,
        )
        .await?;
    if data["result"].is_null() || data["result"].as_array().map(|a| a.is_empty()).unwrap_or(true) {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        data = client
            .get(
                &format!("{}/x/web-interface/wbi/search/type", API),
                vec![
                    ("search_type".into(), "video".into()),
                    ("keyword".into(), keyword.to_string()),
                    ("page".into(), page.to_string()),
                ],
                true,
            )
            .await?;
    }
    let mut cards = Vec::new();
    if let Some(items) = data["result"].as_array() {
        for it in items {
            let bvid = s(it, "bvid");
            if bvid.is_empty() {
                continue;
            }
            let aid = it["aid"].as_i64()
                .or_else(|| it["id"].as_i64())
                .unwrap_or(0);
            let cid = it["cid"].as_i64().unwrap_or(0);
            cards.push(VideoCard {
                bvid,
                aid,
                cid,
                title: strip_tags(&s(it, "title")),
                pic: s(it, "pic").replace("http://", "https://"),
                owner: s(it, "author"),
                mid: it["mid"].as_i64().unwrap_or(0),
                duration: fmt_duration_secs(it["duration"].as_i64().unwrap_or(0)),
                play: s(it, "play"),
                danmaku: s(it, "danmaku"),
                pubdate: fmt_date(it["pubdate"].as_i64().unwrap_or(0)),
                reason: None,
            });
        }
    }
    Ok(cards)
}

/// 视频详情（含分 P 与相关推荐）
pub async fn video_detail(client: &BiliClient, bvid: &str) -> AppResult<VideoDetail> {
    let d = client
        .get(
            &format!("{}/x/web-interface/view", API),
            vec![("bvid".into(), bvid.to_string())],
            false,
        )
        .await?;

    let aid = d["aid"].as_i64().unwrap_or(0);

    // 相关推荐：B 站已从 /web-interface/view 拆到 /archive/related，单独请求。
    // 失败不影响主详情（用户仍可看到视频，只是侧边栏空）。
    let recommends = fetch_related(client, aid, bvid).await.unwrap_or_default();

    let pages = d["pages"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|p| VideoPage {
                    cid: p["cid"].as_i64().unwrap_or(0),
                    page: p["page"].as_i64().unwrap_or(0),
                    part: p["part"].as_str().unwrap_or("").to_string(),
                    duration: fmt_duration_secs(p["duration"].as_i64().unwrap_or(0)),
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(VideoDetail {
        bvid: s(&d, "bvid"),
        aid,
        cid: d["cid"].as_i64().unwrap_or(0),
        title: s(&d, "title"),
        pic: s(&d, "pic"),
        desc: s(&d, "desc"),
        owner: d["owner"]["name"].as_str().unwrap_or("").to_string(),
        mid: d["owner"]["mid"].as_i64().unwrap_or(0),
        face: d["owner"]["face"].as_str().unwrap_or("").to_string(),
        pubdate: fmt_date(d["pubdate"].as_i64().unwrap_or(0)),
        duration: fmt_duration_secs(d["duration"].as_i64().unwrap_or(0)),
        views: format_count(d["stat"]["view"].as_i64().unwrap_or(0)),
        danmaku: format_count(d["stat"]["danmaku"].as_i64().unwrap_or(0)),
        like: format_count(d["stat"]["like"].as_i64().unwrap_or(0)),
        coin: format_count(d["stat"]["coin"].as_i64().unwrap_or(0)),
        favorite: format_count(d["stat"]["favorite"].as_i64().unwrap_or(0)),
        share: format_count(d["stat"]["share"].as_i64().unwrap_or(0)),
        pages,
        recommends,
    })
}

/// 调 /x/web-interface/archive/related 拿相关推荐；空或失败都返回 Ok(Vec::new())。
async fn fetch_related(client: &BiliClient, aid: i64, bvid: &str) -> AppResult<Vec<VideoCard>> {
    if aid == 0 { return Ok(Vec::new()); }
    let resp = client
        .get(
            &format!("{}/x/web-interface/archive/related", API),
            vec![
                ("aid".into(), aid.to_string()),
                ("bvid".into(), bvid.to_string()),
            ],
            false,
        )
        .await;
    let arr = match resp {
        Ok(v) => v.as_array().cloned().unwrap_or_default(),
        Err(e) => {
            println!("[content] archive/related fail: {e}");
            return Ok(Vec::new());
        }
    };
    let out = arr
        .iter()
        .filter(|r| !s(r, "bvid").is_empty())
        .map(|r| VideoCard {
            bvid: s(r, "bvid"),
            aid: r["aid"].as_i64().unwrap_or(0),
            cid: r["cid"].as_i64().unwrap_or(0),
            title: s(r, "title"),
            pic: s(r, "pic"),
            owner: r["owner"]["name"].as_str().unwrap_or("").to_string(),
            mid: r["owner"]["mid"].as_i64().unwrap_or(0),
            duration: fmt_duration_secs(r["duration"].as_i64().unwrap_or(0)),
            play: format_count(r["stat"]["view"].as_i64().unwrap_or(0)),
            danmaku: format_count(r["stat"]["danmaku"].as_i64().unwrap_or(0)),
            pubdate: fmt_date(r["pubdate"].as_i64().unwrap_or(0)),
            reason: r["rcmd_reason"].as_str().filter(|s| !s.is_empty()).map(|s| s.to_string()),
        })
        .collect();
    Ok(out)
}
