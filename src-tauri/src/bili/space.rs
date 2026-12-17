use crate::bili::client::BiliClient;
use crate::bili::content::{fmt_date, format_count};
use crate::bili::models::VideoCard;
use crate::error::AppResult;
use serde::Deserialize;

const API: &str = "https://api.bilibili.com";

/// UP主信息（含 banner、粉丝数、签名等）
///
/// 序列化统一 camelCase，键名必须与 `src/types/index.ts` 的 `UserSpaceInfo` 一致
/// （前端读 `follower/followingCount/videoCount/official`，不要随意 rename 成
/// `fans/following/video/official_title`，否则页面恒显示 `--`）。
#[derive(Debug, Clone, Deserialize, Default, serde::Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UserSpaceInfo {
    pub mid: i64,
    pub uname: String,
    pub face: String,
    pub sign: String,
    pub banner: String,
    pub follower: String,
    pub following_count: String,
    pub likes: String,
    pub video_count: String,
    pub level: i64,
    pub official: String,
}

/// 动态项（精简）
#[derive(Debug, Clone, Deserialize, Default, serde::Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DynamicItem {
    pub desc: String,
    pub like: String,
    pub reply: String,
    pub dynamic_id: String,
    pub videos: Vec<VideoCard>,
    pub pubdate_str: String,
    pub bvid: String,
    pub title: String,
    pub pic: String,
    pub duration: String,
}

/// 获取 UP 主空间信息
pub async fn space_info(client: &BiliClient, mid: i64) -> AppResult<UserSpaceInfo> {
    let json = client
        .get(
            &format!("{}/x/space/wbi/acc/info", API),
            vec![("mid".to_string(), mid.to_string())],
            true,
        )
        .await?;

    // B 站 /x/space/wbi/acc/info 返回的 data 就是用户卡片本身，
    // 所有字段（face/name/mid/sign 等）都在根层级，没有 card 子对象
    let owner = &json;
    let stat = &json["stat"];
    let banner = json["space"]["bgi_image"]
        .as_str()
        .or_else(|| json["bannerImage"].as_str())
        .unwrap_or("")
        .to_string();
    let official = owner["official"]["title"]
        .as_str()
        .unwrap_or("")
        .to_string();
    let face = owner["face"].as_str().unwrap_or("").to_string();

    Ok(UserSpaceInfo {
        mid: owner["mid"].as_i64().unwrap_or(mid),
        uname: owner["name"].as_str().unwrap_or("").to_string(),
        face,
        sign: owner["sign"].as_str().unwrap_or("").to_string(),
        banner,
        follower: format_count(stat["fans"].as_i64().unwrap_or(0)),
        following_count: stat["attention"].as_i64().unwrap_or(0).to_string(),
        likes: format_count(stat["like"].as_i64().unwrap_or(0)),
        // acc/info 接口的 stat 里没有 video 字段，先用 0
        video_count: "0".to_string(),
        level: json["levelInfo"]["current_level"].as_i64().unwrap_or(0),
        official,
    })
}

/// 获取 UP 主投稿列表
pub async fn space_videos(
    client: &BiliClient,
    mid: i64,
    pn: i64,
) -> AppResult<Vec<VideoCard>> {
    let json = client
        .get(
            &format!("{}/x/space/wbi/arc/search", API),
            vec![
                ("mid".to_string(), mid.to_string()),
                ("pn".to_string(), pn.to_string()),
                ("ps".to_string(), "20".to_string()),
            ],
            true,
        )
        .await?;

    let vlist = &json["list"]["vlist"];
    let mut out = Vec::new();
    if let Some(arr) = vlist.as_array() {
        for v in arr {
            out.push(VideoCard {
                bvid: v["bvid"].as_str().unwrap_or("").to_string(),
                aid: v["aid"].as_i64().unwrap_or(0),
                cid: v["cid"].as_i64().unwrap_or(0),
                title: v["title"].as_str().unwrap_or("").to_string(),
                pic: v["pic"].as_str().unwrap_or("").to_string(),
                owner: v["author"].as_str().unwrap_or("").to_string(),
                mid: v["mid"].as_i64().unwrap_or(mid),
                duration: v["length"].as_str().unwrap_or("").to_string(),
                play: format_count(v["play"].as_i64().unwrap_or(0)),
                danmaku: v["comment"].as_i64().unwrap_or(0).to_string(),
                pubdate: fmt_date(v["created"].as_i64().unwrap_or(0)),
                reason: None,
            });
        }
    }
    Ok(out)
}

/// 获取 UP 主动态
pub async fn space_dynamics(client: &BiliClient, mid: i64) -> AppResult<Vec<DynamicItem>> {
    let json = client
        .get(
            "https://api.bilibili.com/x/polymer/web-dynamic/v1/feed/space",
            vec![("host_mid".to_string(), mid.to_string())],
            true,
        )
        .await?;

    let items = json["items"].as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for item in items {
        let module_author = &item["modules"]["module_author"];
        let module_dyn_desc = &item["modules"]["module_dynamic"]["desc"];
        let module_dyn_major = &item["modules"]["module_dynamic"]["major"];
        let module_stat = &item["modules"]["module_stat"];
        let dyn_id = item["id_str"].as_str().unwrap_or("").to_string();

        // 视频动态：major.archive
        let videos = if let Some(archive) = module_dyn_major.get("archive") {
            vec![VideoCard {
                bvid: archive["bvid"].as_str().unwrap_or("").to_string(),
                aid: archive["aid"].as_i64().unwrap_or(0),
                cid: archive["cid"].as_i64().unwrap_or(0),
                title: archive["title"].as_str().unwrap_or("").to_string(),
                pic: archive["cover"].as_str().unwrap_or("").to_string(),
                owner: module_author["name"].as_str().unwrap_or("").to_string(),
                mid: module_author["mid"].as_i64().unwrap_or(mid),
                duration: archive["duration_text"].as_str().unwrap_or("").to_string(),
                play: archive["stat"]["view"].as_str()
                    .or_else(|| archive["duration_text"].as_str())
                    .unwrap_or("").to_string(),
                danmaku: "".to_string(),
                pubdate: module_author["pub_ts"].as_i64()
                    .map(|t| fmt_date(t))
                    .unwrap_or_default(),
                reason: None,
            }]
        } else {
            vec![]
        };

        // 互动计数：B 站 API 有时给数字有时给字符串，统一尝试
        let like_count = module_stat["like"]["count"].clone();
        let like_str = if let Some(n) = like_count.as_i64() {
            format_count(n)
        } else {
            like_count.as_str().unwrap_or("").to_string()
        };
        let reply_str = if let Some(n) = module_stat["reply"]["count"].as_i64() {
            format_count(n)
        } else {
            module_stat["reply"]["count"].as_str().unwrap_or("").to_string()
        };

        // 先从 videos clone 首项的 bvid/title/pic/duration，再 move videos
        let first_bvid = videos.first().map(|v| v.bvid.clone()).unwrap_or_default();
        let first_title = videos.first().map(|v| v.title.clone()).unwrap_or_default();
        let first_pic = videos.first().map(|v| v.pic.clone()).unwrap_or_default();
        let first_duration = videos.first().map(|v| v.duration.clone()).unwrap_or_default();
        out.push(DynamicItem {
            desc: module_dyn_desc["text"].as_str().unwrap_or("").to_string(),
            like: like_str,
            reply: reply_str,
            dynamic_id: dyn_id,
            videos,
            pubdate_str: module_author["pub_ts"].as_i64()
                .map(|t| fmt_date(t))
                .unwrap_or_default(),
            bvid: first_bvid,
            title: first_title,
            pic: first_pic,
            duration: first_duration,
        });
    }
    Ok(out)
}
