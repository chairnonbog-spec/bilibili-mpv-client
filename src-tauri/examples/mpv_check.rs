// 播放链路自检：真实取流 -> 调起 mpv 播放 6 秒 -> 报告是否正常解码（手动运行）
//   cargo run --example mpv_check
use bilibili_mpv_client_lib::bili::{client::BiliClient, content, player};
use std::process::Command;
use std::time::Duration;

#[tokio::main]
async fn main() {
    let client = BiliClient::new();
    let cards = content::recommend(&client, 0).await.expect("推荐失败");
    let card = cards.first().expect("推荐为空");
    println!("[1] video bvid={} title={}", card.bvid, card.title);

    let detail = content::video_detail(&client, &card.bvid).await.expect("详情失败");
    println!("[2] cid={} pages={}", detail.cid, detail.pages.len());

    let info = player::play_info(&client, &card.bvid, detail.cid)
        .await
        .expect("取流失败");
    println!(
        "[3] qualities={:?} current={}",
        info.accept_qualities.iter().map(|q| q.qn).collect::<Vec<_>>(),
        info.current_quality
    );

    // 选一个可用清晰度（优先 480/720，未登录也能拿）
    let qn = [32i64, 64, 80, 16]
        .iter()
        .copied()
        .find(|q| info.streams.contains_key(q))
        .unwrap_or_else(|| *info.streams.keys().next().unwrap());
    let stream = &info.streams[&qn];
    println!(
        "[4] pick qn={} video_len={} audio_present={}",
        qn,
        stream.video_url.len(),
        !stream.audio_url.is_empty()
    );

    let mpv = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("mpv")
        .join("mpv.exe");
    println!("[5] mpv path exists = {}", mpv.exists());

    let log_file = std::env::temp_dir().join("mpv_check.log");
    let _ = std::fs::remove_file(&log_file);

    // 播放 6 秒后自动退出；写详细日志用于诊断
    let mut child = Command::new(&mpv)
        .arg("--no-border")
        .arg("--length=6")
        .arg("--ao=null")
        .arg(format!("--log-file={}", log_file.to_string_lossy()))
        .arg("--msg-level=all=info")
        .arg("--http-header-fields=Referer: https://www.bilibili.com/")
        .arg(&stream.video_url)
        .arg(format!("--audio-files={}", stream.audio_url))
        .spawn()
        .expect("启动 mpv 失败");

    std::thread::sleep(Duration::from_secs(4));
    let alive = child.try_wait().ok().flatten().is_none();
    println!("[6] after 4s mpv still running = {} (true 表示成功拉流并解码，非 403)", alive);
    let _ = child.wait();
    println!("[7] log file = {}", log_file.display());
}
