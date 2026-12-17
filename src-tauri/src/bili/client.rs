use crate::bili::models::Credentials;
use crate::error::{AppError, AppResult};
use md5::{Digest, Md5};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::RwLock;

const BASE: &str = "https://api.bilibili.com";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";

/// WBI mixin key 重排表（来自 bilibili-API-collect，固定常量）
const MIXIN_KEY_ENC_TAB: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13, 37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25,
    54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

/// 模拟 JS encodeURIComponent，但额外过滤 !'()* ，并使用大写百分号编码、空格为 %20
fn encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if matches!(ch, '!' | '\'' | '(' | ')' | '*') {
            continue; // WBI 规则：过滤这些字符
        }
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            out.push(ch);
        } else {
            let mut buf = [0u8; 4];
            for b in ch.encode_utf8(&mut buf).bytes() {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

/// 由 img_key + sub_key 生成 32 位 mixin key
fn make_mixin_key(img_key: &str, sub_key: &str) -> String {
    let raw: String = format!("{}{}", img_key, sub_key);
    let bytes: Vec<char> = raw.chars().collect();
    MIXIN_KEY_ENC_TAB
        .iter()
        .take(32)
        .map(|&i| bytes[i])
        .collect()
}

/// 纯函数：对参数执行 WBI 签名，返回带 w_rid/wts 的有序查询串
/// `wts` 由外部传入以便单元测试固定时间戳
fn sign_query(
    mut params: Vec<(String, String)>,
    img_key: &str,
    sub_key: &str,
    wts: i64,
) -> String {
    params.push(("wts".to_string(), wts.to_string()));
    // BTreeMap 按 key 字典序排序
    let sorted: BTreeMap<String, String> = params.into_iter().collect();
    let mixin = make_mixin_key(img_key, sub_key);

    let query: String = sorted
        .iter()
        .map(|(k, v)| format!("{}={}", encode_component(k), encode_component(v)))
        .collect::<Vec<_>>()
        .join("&");

    let mut hasher = Md5::new();
    hasher.update(format!("{}{}", query, mixin).as_bytes());
    let w_rid: String = hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect();

    format!("{}&w_rid={}", query, w_rid)
}

#[derive(Clone)]
pub struct BiliClient {
    pub http: reqwest::Client,
    /// 缓存的 (img_key, sub_key)
    wbi_keys: Arc<RwLock<Option<(String, String)>>>,
    /// 登录凭据
    creds: Arc<RwLock<Credentials>>,
    /// 二维码登录会话 key
    qr_key: Arc<RwLock<Option<String>>>,
    /// 设备指纹 cookie buvid3（从访问主页获得，coin 等接口需要）
    buvid3: Arc<RwLock<Option<String>>>,
}

impl BiliClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .user_agent(UA)
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .expect("构建 reqwest 客户端失败");
        Self {
            http,
            wbi_keys: Arc::new(RwLock::new(None)),
            creds: Arc::new(RwLock::new(Credentials::default())),
            qr_key: Arc::new(RwLock::new(None)),
            buvid3: Arc::new(RwLock::new(None)),
        }
    }

    /// 异步初始化 buvid3（在 setup 里用 tauri::async_runtime::spawn 调用）
    pub async fn init_buvid3(&self) {
        if self.buvid3.read().await.is_some() {
            return;
        }
        let resp = self
            .http
            .get("https://www.bilibili.com/")
            .header("User-Agent", UA)
            .header("Referer", "https://www.bilibili.com/")
            .send()
            .await;
        if let Ok(r) = resp {
            let headers = r.headers();
            let mut iter = headers.get_all("set-cookie").iter();
            while let Some(v) = iter.next() {
                if let Ok(s) = v.to_str() {
                    if let Some(part) = s.split(';').next() {
                        let mut kv = part.splitn(2, '=');
                        let k = kv.next().unwrap_or("");
                        let val = kv.next().unwrap_or("");
                        if k == "buvid3" && !val.is_empty() {
                            *self.buvid3.write().await = Some(val.to_string());
                            return;
                        }
                    }
                }
            }
        }
    }

    pub async fn set_qr_key(&self, key: Option<String>) {
        *self.qr_key.write().await = key;
    }

    pub async fn qr_key(&self) -> Option<String> {
        self.qr_key.read().await.clone()
    }

    /// 发起 GET 并返回原始 Response（用于读取 Set-Cookie 等响应头）
    pub async fn get_response(
        &self,
        url: &str,
        params: Vec<(String, String)>,
    ) -> AppResult<reqwest::Response> {
        let creds = self.creds.read().await.clone();
        let query = params
            .iter()
            .map(|(k, v)| format!("{}={}", encode_component(k), encode_component(v)))
            .collect::<Vec<_>>()
            .join("&");
        let final_url = if query.is_empty() {
            url.to_string()
        } else {
            format!("{}?{}", url, query)
        };
        let mut req = self
            .http
            .get(&final_url)
            .header("Referer", "https://www.bilibili.com/")
            .header("Accept", "application/json");
        let cookie = self.cookie_header(&creds).await;
        if !cookie.is_empty() {
            req = req.header("Cookie", cookie);
        }
        Ok(req.send().await?)
    }

    pub async fn set_credentials(&self, creds: Credentials) {
        *self.creds.write().await = creds;
    }

    #[allow(dead_code)]
    pub async fn credentials(&self) -> Credentials {
        self.creds.read().await.clone()
    }

    pub async fn is_logged_in(&self) -> bool {
        !self.creds.read().await.sessdata.is_empty()
    }

    /// 从 nav 接口获取并缓存 WBI 密钥（直接走无签名请求，避免与 get_raw 形成 async 互递归）
    pub(crate) async fn ensure_wbi_keys(&self) -> AppResult<(String, String)> {
        {
            let guard = self.wbi_keys.read().await;
            if let Some(keys) = guard.as_ref() {
                return Ok(keys.clone());
            }
        }
        let resp = self
            .get_response(&format!("{}/x/web-interface/nav", BASE), Vec::new())
            .await?;
        let json: Value = resp.json().await?;
        let wbi = &json["data"]["wbi_img"];
        let img_url = wbi["img_url"].as_str().unwrap_or("");
        let sub_url = wbi["sub_url"].as_str().unwrap_or("");
        let img_key = url_basename_stem(img_url);
        let sub_key = url_basename_stem(sub_url);
        if img_key.is_empty() || sub_key.is_empty() {
            return Err(AppError::parse("nav 接口未返回 wbi_img 密钥"));
        }
        let keys = (img_key, sub_key);
        *self.wbi_keys.write().await = Some(keys.clone());
        Ok(keys)
    }

    /// 发起 WBI 签名的 POST 表单请求，返回已校验 code==0 的 data
    ///
    /// 命中 -352/-412 时刷新 WBI 密钥重新签名并重试一次（这两个码属于签名/风控前置拦截，
    /// 重试不会产生重复业务操作）。
    pub async fn post_signed(
        &self,
        url: &str,
        params: Vec<(String, String)>,
    ) -> AppResult<Value> {
        let creds = self.creds.read().await.clone();
        if creds.sessdata.is_empty() || creds.bili_jct.is_empty() {
            return Err(AppError::other("该操作需要登录后才能进行"));
        }
        let cookie = self.cookie_header(&creds).await;

        for attempt in 0..2 {
            // 每轮重新追加 csrf 并重新签名（wts/w_rid 必须是最新的）
            let mut signed_params = params.clone();
            signed_params.push(("csrf".into(), creds.bili_jct.clone()));
            let (img_key, sub_key) = self.ensure_wbi_keys().await?;
            let wts = chrono::Utc::now().timestamp();
            let body = sign_query(signed_params, &img_key, &sub_key, wts);

            let resp = self
                .http
                .post(url)
                .header("Referer", "https://www.bilibili.com/")
                .header("Content-Type", "application/x-www-form-urlencoded")
                .header("Cookie", cookie.clone())
                .body(body)
                .send()
                .await?;
            let json: Value = resp.json().await?;
            let code = json["code"].as_i64().unwrap_or(-1);
            if code == 0 {
                return Ok(json["data"].clone());
            }
            if attempt == 0 && matches!(code, -352 | -412) {
                eprintln!("[bili] POST {url} 返回 code={code}，刷新 WBI 密钥后重试一次");
                self.invalidate_wbi_keys().await;
                continue;
            }
            return Err(AppError::Bili {
                code,
                message: json["message"].as_str().unwrap_or("操作失败").to_string(),
            });
        }
        unreachable!("retry 循环最多两轮，成功/失败均已 return")
    }

    /// 失效缓存的 WBI 密钥。
    /// 遇到 -352（风控/校验失败）、-412（请求被拦截）等可能由密钥过期或签名引起的错误时调用，
    /// 下一次请求会重新走 nav 接口获取最新 img_key/sub_key。
    pub async fn invalidate_wbi_keys(&self) {
        *self.wbi_keys.write().await = None;
    }

    /// 发起 GET 直接返回 bytes（用于图片代理等原始资源下载，带 Referer 头）
    pub async fn raw_get_bytes(&self, url: &str) -> AppResult<Vec<u8>> {
        let resp = self
            .http
            .get(url)
            .header("Referer", "https://www.bilibili.com/")
            .header("User-Agent", UA)
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(AppError::player(format!(
                "图片请求失败 {} {}",
                status.as_u16(),
                url.chars().take(80).collect::<String>()
            )));
        }
        Ok(resp.bytes().await?.to_vec())
    }

    async fn cookie_header(&self, creds: &Credentials) -> String {
        let mut parts = vec![];
        if !creds.sessdata.is_empty() {
            parts.push(format!("SESSDATA={}", creds.sessdata));
        }
        if !creds.dede_user_id.is_empty() {
            parts.push(format!("DedeUserID={}", creds.dede_user_id));
        }
        if !creds.bili_jct.is_empty() {
            parts.push(format!("bili_jct={}", creds.bili_jct));
        }
        // buvid3 是设备指纹，coin 等反刷接口必须要
        if let Some(ref bv) = self.buvid3.read().await.as_ref() {
            parts.push(format!("buvid3={}", bv));
        }
        parts.join("; ")
    }

    /// 发起 GET，可选 WBI 签名；返回已校验 code==0 的 data 字段。
    ///
    /// 签名请求若命中 -352/-412（WBI 风控/密钥失效），会清空缓存密钥重新签名并重试一次，
    /// 避免密钥长期缓存后接口策略变化导致永久失败。
    pub async fn get(
        &self,
        path: &str,
        params: Vec<(String, String)>,
        signed: bool,
    ) -> AppResult<Value> {
        for attempt in 0..2 {
            let json = self.get_raw(path, params.clone(), signed).await?;
            let code = json["code"].as_i64().unwrap_or(-1);
            if code == 0 {
                return Ok(json["data"].clone());
            }
            if attempt == 0 && signed && matches!(code, -352 | -412) {
                eprintln!("[bili] GET {path} 返回 code={code}，刷新 WBI 密钥后重试一次");
                self.invalidate_wbi_keys().await;
                continue;
            }
            return Err(AppError::Bili {
                code,
                message: json["message"].as_str().unwrap_or("未知错误").to_string(),
            });
        }
        unreachable!("retry 循环最多两轮，成功/失败均已 return")
    }

    async fn get_raw(
        &self,
        url: &str,
        params: Vec<(String, String)>,
        signed: bool,
    ) -> AppResult<Value> {
        let creds = self.creds.read().await.clone();
        let final_url = if signed {
            let (img_key, sub_key) = self.ensure_wbi_keys().await?;
            let wts = chrono::Utc::now().timestamp();
            let query = sign_query(params, &img_key, &sub_key, wts);
            format!("{}?{}", url, query)
        } else {
            let query = params
                .iter()
                .map(|(k, v)| format!("{}={}", encode_component(k), encode_component(v)))
                .collect::<Vec<_>>()
                .join("&");
            if query.is_empty() {
                url.to_string()
            } else {
                format!("{}?{}", url, query)
            }
        };

        let mut req = self
            .http
            .get(&final_url)
            .header("Referer", "https://www.bilibili.com/")
            .header("Accept", "application/json");
        let cookie = self.cookie_header(&creds).await;
        if !cookie.is_empty() {
            req = req.header("Cookie", cookie);
        }

        let resp = req.send().await?;
        let json: Value = resp.json().await?;
        Ok(json)
    }
}

fn url_basename_stem(url: &str) -> String {
    let file = url.rsplit('/').next().unwrap_or("");
    file.split('.').next().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wbi_signature_matches_known_vector() {
        // 官方文档测试向量（bilibili-API-collect wbi.md）
        let img_key = "7cd084941338484aae1ad9425b84077c";
        let sub_key = "4932caff0ff746eab6f01bf08b70ac45";
        let params = vec![
            ("foo".to_string(), "114".to_string()),
            ("bar".to_string(), "514".to_string()),
            ("zab".to_string(), "1919810".to_string()),
        ];
        let query = sign_query(params, img_key, sub_key, 1702204169);
        assert_eq!(
            query,
            "bar=514&foo=114&wts=1702204169&zab=1919810&w_rid=8f6f2b5b3d485fe1886cec6a0be8c5d4"
        );
    }

    #[test]
    fn mixin_key_matches_known_vector() {
        let mixin = make_mixin_key(
            "7cd084941338484aae1ad9425b84077c",
            "4932caff0ff746eab6f01bf08b70ac45",
        );
        assert_eq!(mixin, "ea1db124af3c7062474693fa704f4ff8");
    }

    #[test]
    fn encoder_filters_special_chars() {
        assert_eq!(encode_component("a b"), "a%20b");
        assert_eq!(encode_component("a!b'c"), "abc");
        assert_eq!(encode_component("中文"), "%E4%B8%AD%E6%96%87");
    }
}
