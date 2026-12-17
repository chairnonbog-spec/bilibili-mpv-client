// 真实接口连通性示例（不参与正常编译/测试，手动运行验证用）：
//   cargo run --example live_check
use bilibili_mpv_client_lib::bili::{client::BiliClient, content, interact};

#[tokio::main]
async fn main() {
    let client = BiliClient::new();

    // 1. 推荐流（WBI 签名）
    match content::recommend(&client, 0).await {
        Ok(cards) => {
            println!("[OK] recommend count = {}", cards.len());
            if let Some(first) = cards.first() {
                println!(
                    "  first: bvid={} title={} owner={}",
                    first.bvid, first.title, first.owner
                );
            }
        }
        Err(e) => println!("[FAIL] recommend: {e}"),
    }

    // 2. 搜索（WBI 签名）
    match content::search(&client, "藤丸立香", 1).await {
        Ok(cards) => println!("[OK] search count = {}", cards.len()),
        Err(e) => println!("[FAIL] search: {e}"),
    }
    // 搜索原始响应诊断
    match client
        .get(
            "https://api.bilibili.com/x/web-interface/wbi/search/type",
            vec![
                ("search_type".into(), "video".into()),
                ("keyword".into(), "藤丸立香".into()),
                ("page".into(), "1".into()),
            ],
            true,
        )
        .await
    {
        Ok(data) => {
            println!(
                "[DIAG] search keys={:?} numResults={:?} result_is_null={} result_len={:?}",
                data.as_object().map(|m| m.keys().count()).unwrap_or(0),
                data["numResults"],
                data["result"].is_null(),
                data["result"].as_array().map(|a| a.len())
            );
        }
        Err(e) => println!("[DIAG] search raw error: {e}"),
    }

    // 3. 视频详情（取推荐里的第一个 bvid）
    if let Ok(cards) = content::recommend(&client, 0).await {
        if let Some(c) = cards.first() {
            match content::video_detail(&client, &c.bvid).await {
                Ok(d) => {
                    println!(
                        "[OK] detail: title={} cid={} pages={}",
                        d.title, d.cid, d.pages.len()
                    );
                    // 4. 评论（免登录可读）
                    match interact::comments(&client, d.aid).await {
                        Ok(list) => {
                            println!("[OK] comments count = {}", list.len());
                            if let Some(top) = list.first() {
                                println!("  top: {} => {}", top.name, top.content);
                            }
                        }
                        Err(e) => println!("[FAIL] comments: {e}"),
                    }
                }
                Err(e) => println!("[FAIL] detail: {e}"),
            }
        }
    }
}
