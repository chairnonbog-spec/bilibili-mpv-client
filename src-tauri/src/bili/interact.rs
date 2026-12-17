use crate::bili::client::BiliClient;
use crate::bili::models::Comment;
use crate::error::AppResult;

const API: &str = "https://api.bilibili.com";

/// 获取视频评论（按热度）
pub async fn comments(client: &BiliClient, aid: i64) -> AppResult<Vec<Comment>> {
    let data = client
        .get(
            &format!("{}/x/v2/reply/main", API),
            vec![
                ("type".into(), "1".into()),
                ("oid".into(), aid.to_string()),
                ("mode".into(), "3".into()),
                ("ps".into(), "20".into()),
            ],
            false,
        )
        .await?;
    let mut out = Vec::new();
    if let Some(replies) = data["replies"].as_array() {
        for r in replies {
            out.push(Comment {
                mid: r["mid"].as_i64().unwrap_or(0),
                name: r["member"]["uname"].as_str().unwrap_or("").to_string(),
                avatar: r["member"]["avatar"].as_str().unwrap_or("").to_string(),
                content: r["content"]["message"].as_str().unwrap_or("").to_string(),
                like: crate::bili::content::format_count(r["like"].as_i64().unwrap_or(0)),
                ctime: crate::bili::content::fmt_date(r["ctime"].as_i64().unwrap_or(0)),
            });
        }
    }
    Ok(out)
}

/// 点赞（like=1 点赞 / like=2 取消）
pub async fn like(client: &BiliClient, aid: i64, on: bool) -> AppResult<()> {
    client
        .post_signed(
            &format!("{}/x/web-interface/archive/like", API),
            vec![
                ("aid".into(), aid.to_string()),
                ("like".into(), if on { "1" } else { "2" }.into()),
            ],
        )
        .await?;
    Ok(())
}

/// 投币（multiply=1 一枚硬币）
pub async fn coin(client: &BiliClient, aid: i64) -> AppResult<()> {
    client
        .post_signed(
            &format!("{}/x/web-interface/coin/add", API),
            vec![
                ("aid".into(), aid.to_string()),
                ("multiply".into(), "1".into()),
                ("select_like".into(), "0".into()),
            ],
        )
        .await?;
    Ok(())
}

/// 收藏到默认收藏夹
pub async fn favorite(client: &BiliClient, aid: i64, on: bool) -> AppResult<()> {
    let mid = client.credentials().await.mid;
    if mid == 0 {
        return Err(crate::error::AppError::other("登录态异常"));
    }
    // 取用户默认收藏夹（第一个）
    let folders = client
        .get(
            &format!("{}/x/v3/fav/folder/created/list-all", API),
            vec![
                ("up_mid".into(), mid.to_string()),
                ("type".into(), "2".into()),
            ],
            true,
        )
        .await?;
    let folder_id = folders["list"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|f| f["id"].as_i64())
        .ok_or_else(|| crate::error::AppError::other("未找到默认收藏夹"))?;

    let (add_ids, del_ids) = if on {
        (folder_id.to_string(), String::new())
    } else {
        (String::new(), folder_id.to_string())
    };
    client
        .post_signed(
            &format!("{}/x/v3/fav/resource/deal", API),
            vec![
                ("rid".into(), aid.to_string()),
                ("type".into(), "2".into()),
                ("add_media_ids".into(), add_ids),
                ("del_media_ids".into(), del_ids),
                ("platform".into(), "web".into()),
            ],
        )
        .await?;
    Ok(())
}

/// 上报观看历史（progress 单位秒）
pub async fn report_history(client: &BiliClient, aid: i64, cid: i64, progress: i64) -> AppResult<()> {
    if !client.is_logged_in().await {
        return Ok(()); // 未登录静默跳过
    }
    client
        .post_signed(
            &format!("{}/x/v2/history/report", API),
            vec![
                ("aid".into(), aid.to_string()),
                ("cid".into(), cid.to_string()),
                ("progress".into(), progress.to_string()),
                ("platform".into(), "web".into()),
            ],
        )
        .await?;
    Ok(())
}
