// 弹幕链路自检：拉取真实分段弹幕 -> 手写 protobuf 解码 -> 生成 ASS（手动运行）
//   cargo run --example danmaku_check
use bilibili_mpv_client_lib::bili::{client::BiliClient, content, danmaku, player};

#[tokio::main]
async fn main() {
    let client = BiliClient::new();
    let card = content::recommend(&client, 0).await.expect("推荐失败");
    let bvid = &card.first().unwrap().bvid;
    let detail = content::video_detail(&client, bvid).await.expect("详情失败");
    let info = player::play_info(&client, bvid, detail.cid)
        .await
        .expect("取流失败");

    println!("[1] cid={} duration={}s", detail.cid, info.duration);
    let elems = danmaku::fetch_danmaku(&client, detail.cid, info.duration)
        .await
        .expect("弹幕拉取失败");
    println!("[2] decoded danmaku elems = {}", elems.len());
    if let Some(e) = elems.first() {
        println!(
            "    sample: time={:.2}s mode={} size={} color={:#X} text={}",
            e.time, e.mode, e.size, e.color, e.text
        );
    }

    let ass = danmaku::to_ass(&elems, 1.0, 1.0);
    println!("[3] ASS length = {} bytes", ass.len());
    println!("    has Script Info = {}", ass.contains("[Script Info]"));
    println!("    has Events      = {}", ass.contains("[Events]"));
    let dialogue_count = ass.matches("Dialogue:").count();
    println!("    Dialogue lines  = {}", dialogue_count);
    if let Some(line) = ass.lines().find(|l| l.starts_with("Dialogue:")).map(String::from) {
        println!("    sample dialogue = {}", &line[..line.len().min(160)]);
    }
}
