use crate::bili::client::BiliClient;
use crate::bili::models::DanmakuElem;
use crate::error::AppResult;

const DM_API: &str = "https://api.bilibili.com/x/v2/dm/web/seg.so";
const SEG_SECS: i64 = 360; // 每段 6 分钟

// ---------- 极简 Protobuf 线格式解码 ----------

fn read_varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut result: u64 = 0;
    let mut shift = 0;
    loop {
        if *pos >= buf.len() || shift >= 64 {
            return None;
        }
        let b = buf[*pos];
        *pos += 1;
        result |= ((b & 0x7F) as u64) << shift;
        if b & 0x80 == 0 {
            return Some(result);
        }
        shift += 7;
    }
}

/// 解析单条 DanmakuElem（仅提取需要的字段，其余忽略）
fn parse_elem(buf: &[u8]) -> DanmakuElem {
    let mut pos = 0;
    let mut progress = 0u64;
    let mut mode = 0i32;
    let mut fontsize = 25i32;
    let mut color = 0xFFFFFFu32;
    let mut content = String::new();

    while pos < buf.len() {
        let Some(key) = read_varint(buf, &mut pos) else { break };
        let field = (key >> 3) as u32;
        let wire = (key & 0x7) as u32;
        match wire {
            0 => {
                let Some(val) = read_varint(buf, &mut pos) else { break };
                match field {
                    2 => progress = val,
                    3 => mode = val as i32,
                    4 => fontsize = val as i32,
                    5 => color = val as u32,
                    _ => {}
                }
            }
            2 => {
                let Some(len) = read_varint(buf, &mut pos) else { break };
                let len = len as usize;
                if pos + len > buf.len() {
                    break;
                }
                let slice = &buf[pos..pos + len];
                pos += len;
                if field == 7 {
                    content = String::from_utf8_lossy(slice).to_string();
                }
            }
            _ => break, // 未知 wire type，安全退出
        }
    }

    DanmakuElem {
        time: progress as f64 / 1000.0,
        mode,
        size: fontsize,
        color,
        text: content,
    }
}

/// 解析 DmSegMobileReply，提取 repeated elems（field 1, wire 2）
fn parse_seg(buf: &[u8]) -> Vec<DanmakuElem> {
    let mut pos = 0;
    let mut out = Vec::new();
    while pos < buf.len() {
        let Some(key) = read_varint(buf, &mut pos) else { break };
        let field = (key >> 3) as u32;
        let wire = (key & 0x7) as u32;
        if wire == 2 {
            let Some(len) = read_varint(buf, &mut pos) else { break };
            let len = len as usize;
            if pos + len > buf.len() {
                break;
            }
            if field == 1 {
                out.push(parse_elem(&buf[pos..pos + len]));
            }
            pos += len;
        } else if wire == 0 {
            if read_varint(buf, &mut pos).is_none() {
                break;
            }
        } else {
            break;
        }
    }
    out
}

/// 拉取全部分段弹幕
pub async fn fetch_danmaku(
    client: &BiliClient,
    cid: i64,
    duration_secs: i64,
) -> AppResult<Vec<DanmakuElem>> {
    let seg_count = ((duration_secs.max(1) + SEG_SECS - 1) / SEG_SECS).max(1);
    let mut all = Vec::new();
    for idx in 1..=seg_count {
        let resp = client
            .get_response(
                DM_API,
                vec![
                    ("type".into(), "1".into()),
                    ("oid".into(), cid.to_string()),
                    ("segment_index".into(), idx.to_string()),
                ],
            )
            .await?;
        let bytes = resp.bytes().await?;
        all.extend(parse_seg(&bytes));
    }
    all.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
    Ok(all)
}

// ---------- ASS 生成 ----------

fn ass_time(sec: f64) -> String {
    let sec = sec.max(0.0);
    let h = (sec / 3600.0) as u32;
    let m = ((sec % 3600.0) / 60.0) as u32;
    let s = (sec % 60.0) as u32;
    let cs = ((sec.fract() * 100.0).round() as u32).min(99);
    format!("{}:{:02}:{:02}.{:02}", h, m, s, cs)
}

/// 0xRRGGBB -> ASS 的 &HAABBGGRR（不透明 alpha=00）
fn ass_color(rgb: u32) -> String {
    let r = rgb & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = (rgb >> 16) & 0xFF;
    format!("&H00{:02X}{:02X}{:02X}", b, g, r)
}

fn escape_text(t: &str) -> String {
    t.replace('{', "(").replace('}', ")").replace('\n', " ")
}

/// 将弹幕转换为 ASS 字幕文本（参考分辨率 1920x1080，mpv 会自动缩放）
pub fn to_ass(elems: &[DanmakuElem], opacity: f64, scale: f64) -> String {
    to_ass_with_filter(elems, opacity, scale, 100, &[], 100)
}

pub fn to_ass_with_filter(
    elems: &[DanmakuElem],
    opacity: f64,
    scale: f64,
    density: i64,
    block_types: &[String],
    display_area_pct: i64,
) -> String {
    let (w, h) = (1920.0f64, 1080.0f64);
    let base_font = 36.0 * scale.clamp(0.5, 2.0);
    let lane_h = base_font * 1.5;
    let all_lanes = (h / lane_h).floor() as usize;
    // 显示区域 0-100%：控制弹幕在画面垂直方向的覆盖范围。
    // 25% → 只在顶部 1/4 飘；100% → 覆盖整个画面。
    let area = display_area_pct.clamp(5, 100) as f64 / 100.0;
    let lanes = ((all_lanes as f64) * area).floor() as usize;
    let alpha_byte = ((1.0 - opacity.clamp(0.1, 1.0)) * 255.0).round() as u32;
    let density = density.clamp(10, 100);
    let blocked = |e: &DanmakuElem| -> bool {
        let kind = match e.mode {
            4 => "bottom",
            5 => "top",
            _ => "scroll",
        };
        if block_types.iter().any(|b| b == kind) { return true; }
        if e.color != 0xFFFFFF && block_types.iter().any(|b| b == "color") { return true; }
        false
    };
    // 稳定抽样：同一条弹幕在任意次重新生成时保留/丢弃结果一致。
    let density_accept = |e: &DanmakuElem| -> bool {
        if density >= 100 { return true; }
        let mut hash = 2166136261u32;
        for b in e.text.as_bytes() {
            hash ^= *b as u32;
            hash = hash.wrapping_mul(16777619);
        }
        hash ^= (e.time * 1000.0) as u32;
        hash % 100 < density as u32
    };

    let mut scroll_free = vec![0.0f64; lanes];
    let mut top_free = vec![0.0f64; lanes];
    let mut bottom_free = vec![0.0f64; lanes];

    let mut events = String::new();
    for e in elems {
        if e.text.trim().is_empty() || blocked(e) || !density_accept(e) {
            continue;
        }
        let color = ass_color(e.color);
        let font = (e.size as f64 / 25.0 * base_font).round().max(14.0);
        let text = escape_text(&e.text);
        let est_w = font * 0.6 * (e.text.chars().count() as f64 + 2.0);
        // 滚动持续时长随文本长度增加
        let duration = (6.0 + est_w / (w / 8.0)).clamp(6.0, 14.0);
        let start = ass_time(e.time);
        let end = ass_time(e.time + duration);
        // 所有覆盖标签必须合并在同一个 {...} 块中，否则后续标签会被当成正文。
        let tags = format!("\\fs{:.0}\\1a&H{:02X}&\\1c{}", font, alpha_byte, color);

        let lane_idx = |free: &mut Vec<f64>| -> Option<usize> {
            free.iter_mut().position(|free_at| *free_at <= e.time)
        };

        match e.mode {
            4 => {
                // 底部
                if let Some(i) = lane_idx(&mut bottom_free) {
                    let y = format!("{:.0}", h - (i as f64 + 1.0) * lane_h);
                    bottom_free[i] = e.time + duration;
                    events.push_str(&format!(
                        "Dialogue: 0,{},{},Danmaku,,0,0,0,,{{\\an2\\pos({},{}){}}}{}\n",
                        start, end, w / 2.0, y, tags, text
                    ));
                }
            }
            5 => {
                // 顶部
                if let Some(i) = lane_idx(&mut top_free) {
                    let y = format!("{:.0}", i as f64 * lane_h + font);
                    top_free[i] = e.time + duration;
                    events.push_str(&format!(
                        "Dialogue: 0,{},{},Danmaku,,0,0,0,,{{\\an8\\pos({},{}){}}}{}\n",
                        start, end, w / 2.0, y, tags, text
                    ));
                }
            }
            _ => {
                // 滚动（mode 1/2/3/6 等）
                if let Some(i) = lane_idx(&mut scroll_free) {
                    let y = format!("{:.0}", i as f64 * lane_h + font);
                    let x_from = format!("{:.0}", w + est_w);
                    let x_to = format!("{:.0}", -est_w);
                    // 该车道下一条弹幕需等本条完全移出左屏
                    scroll_free[i] = e.time + (w / (w + est_w)) * duration;
                    events.push_str(&format!(
                        "Dialogue: 0,{},{},Danmaku,,0,0,0,,{{\\move({},{},{},{}){}}}{}\n",
                        start, end, x_from, y, x_to, y, tags, text
                    ));
                }
            }
        }
    }

    format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {:.0}\nPlayResY: {:.0}\nWrapStyle: 2\nScaledBorderAndShadow: yes\n\n\
[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
Style: Danmaku,Microsoft YaHei,{:.0},&H00FFFFFF,&H00000000,&H64000000,0,0,0,0,100,100,0,0,1,2,0,2,0,0,0,1\n\n\
[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n{}",
        w, h, base_font, events
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ass_override_tags_stay_inside_one_block() {
        let elems = vec![DanmakuElem {
            time: 1.0, mode: 1, size: 25, color: 0xFFFFFF, text: "测试弹幕".into(),
        }];
        let ass = to_ass(&elems, 1.0, 1.0);
        let line = ass.lines().find(|l| l.starts_with("Dialogue:")).unwrap();
        let fields: Vec<_> = line.splitn(10, ',').collect();
        assert_eq!(fields.len(), 10, "Dialogue 必须有 10 个字段：{line}");
        assert_eq!(fields[3], "Danmaku");
        assert_eq!(fields[4], ""); // Name
        assert_eq!(fields[5], "0"); // MarginL
        assert_eq!(fields[6], "0"); // MarginR
        assert_eq!(fields[7], "0"); // MarginV
        assert_eq!(fields[8], ""); // Effect
        let text = fields[9];
        assert!(text.starts_with("{\\move("), "{text}");
        assert!(text.contains("\\fs36\\1a&H00&\\1c&H00FFFFFF}测试弹幕"), "{text}");
        assert!(!text.contains("}}"), "标签被拆成多个花括号块：{text}");
    }

    #[test]
    fn density_and_type_filter_reduce_events() {
        let elems: Vec<_> = (0..20).map(|i| DanmakuElem {
            time: i as f64, mode: if i % 2 == 0 { 4 } else { 1 },
            size: 25, color: 0xFFFFFF, text: format!("弹幕{i}"),
        }).collect();
        let all = to_ass_with_filter(&elems, 1.0, 1.0, 100, &[], 100);
        let no_bottom = to_ass_with_filter(&elems, 1.0, 1.0, 100, &["bottom".into()], 100);
        assert_eq!(all.matches("Dialogue:").count(), 20);
        assert_eq!(no_bottom.matches("Dialogue:").count(), 10);
    }
}
