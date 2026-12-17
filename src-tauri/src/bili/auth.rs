use crate::bili::client::BiliClient;
use crate::bili::models::{Credentials, QrLoginState};
use crate::error::{AppError, AppResult};
use base64::Engine;
use qrcode::QrCode;
use serde_json::Value;

const PASSPORT: &str = "https://passport.bilibili.com";

/// 将文本编码为 PNG 二维码 data URI
fn render_qr_png(content: &str) -> AppResult<String> {
    let code = QrCode::new(content.as_bytes())
        .map_err(|e| AppError::parse(format!("生成二维码失败: {e}")))?;
    let img_buf: image::GrayImage = code
        .render::<image::Luma<u8>>()
        .min_dimensions(200, 200)
        .build();
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageLuma8(img_buf)
        .write_to(&mut buf, image::ImageFormat::Png)
        .map_err(|e| AppError::parse(format!("编码 PNG 失败: {e}")))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(buf.get_ref());
    Ok(format!("data:image/png;base64,{}", b64))
}

/// 生成登录二维码
pub async fn generate_qrcode(client: &BiliClient) -> AppResult<QrLoginState> {
    let url = format!("{}/x/passport-login/web/qrcode/generate", PASSPORT);
    let resp = client.get_response(&url, Vec::new()).await?;
    let json: Value = resp.json().await?;
    if json["code"].as_i64().unwrap_or(-1) != 0 {
        return Err(AppError::Bili {
            code: json["code"].as_i64().unwrap_or(-1),
            message: json["message"].as_str().unwrap_or("二维码生成失败").into(),
        });
    }
    let qr_url = json["data"]["url"].as_str().unwrap_or("").to_string();
    let qrcode_key = json["data"]["qrcode_key"].as_str().unwrap_or("").to_string();
    client.set_qr_key(Some(qrcode_key)).await;
    let data_uri = render_qr_png(&qr_url)?;
    Ok(QrLoginState {
        status: "waiting".into(),
        qrcode_url: data_uri,
        message: "等待扫码".into(),
    })
}

/// 从 Set-Cookie 头中提取指定 cookie 值
fn extract_cookie(headers: &reqwest::header::HeaderMap, name: &str) -> Option<String> {
    headers.get_all("set-cookie").iter().find_map(|v| {
        let s = v.to_str().ok()?;
        let pair = s.split(';').next()?;
        let mut kv = pair.splitn(2, '=');
        let k = kv.next()?.trim();
        let val = kv.next()?.trim();
        if k == name {
            Some(val.to_string())
        } else {
            None
        }
    })
}

/// 轮询二维码状态；登录成功时返回填充好的凭据
pub async fn poll_qrcode(client: &BiliClient) -> AppResult<(QrLoginState, Option<Credentials>)> {
    let key = client
        .qr_key()
        .await
        .ok_or_else(|| AppError::other("二维码会话不存在，请先刷新二维码"))?;
    let url = format!("{}/x/passport-login/web/qrcode/poll", PASSPORT);
    let resp = client
        .get_response(&url, vec![("qrcode_key".to_string(), key)])
        .await?;
    let headers = resp.headers().clone();
    let json: Value = resp.json().await?;
    let outer = json["code"].as_i64().unwrap_or(-1);
    if outer != 0 {
        return Err(AppError::Bili {
            code: outer,
            message: json["message"].as_str().unwrap_or("轮询失败").into(),
        });
    }
    let inner_code = json["data"]["code"].as_i64().unwrap_or(-1);
    match inner_code {
        0 => {
            // 登录成功，先从 passport.bilibili.com Set-Cookie 取凭据
            let sessdata = extract_cookie(&headers, "SESSDATA").unwrap_or_default();
            let bili_jct_passport = extract_cookie(&headers, "bili_jct").unwrap_or_default();
            let dede_user_id = extract_cookie(&headers, "DedeUserID").unwrap_or_default();
            if sessdata.is_empty() {
                return Ok((
                    QrLoginState {
                        status: "error".into(),
                        qrcode_url: String::new(),
                        message: "未获取到登录凭据".into(),
                    },
                    None,
                ));
            }

            let mut creds = Credentials {
                sessdata: sessdata.clone(),
                bili_jct: bili_jct_passport.clone(),
                dede_user_id: dede_user_id.clone(),
                ..Default::default()
            };
            client.set_credentials(creds.clone()).await;

            // 再调 api 域的 nav 接口：一是拉用户信息，二是 api 域会下发 SESSDATA/bili_jct cookie（比 passport 域新）
            let nav_resp = client
                .get_response("https://api.bilibili.com/x/web-interface/nav", Vec::new())
                .await;
            if let Ok(nr) = nav_resp {
                // api 域 Set-Cookie 覆盖 passport 域的（csrf cookie 常在 api 域）
                if let Some(bj) = extract_cookie(nr.headers(), "bili_jct") {
                    creds.bili_jct = bj;
                }
                if let Some(dude) = extract_cookie(nr.headers(), "DedeUserID") {
                    creds.dede_user_id = dude;
                }
                if let Some(ss) = extract_cookie(nr.headers(), "SESSDATA") {
                    creds.sessdata = ss;
                }
                if let Ok(nav) = nr.json::<Value>().await {
                    creds.mid = nav["mid"].as_i64().unwrap_or(0);
                    creds.uname = nav["uname"].as_str().unwrap_or("").to_string();
                    creds.face = nav["face"].as_str().unwrap_or("").to_string();
                    if creds.mid == 0 {
                        creds.mid = dede_user_id.parse::<i64>().unwrap_or(0);
                    }
                }
            }

            client.set_credentials(creds.clone()).await;
            client.set_qr_key(None).await;
            Ok((
                QrLoginState {
                    status: "success".into(),
                    qrcode_url: String::new(),
                    message: "登录成功".into(),
                },
                Some(creds),
            ))
        }
        86090 => Ok((
            QrLoginState {
                status: "scanned".into(),
                qrcode_url: String::new(),
                message: "已扫码，请在手机上确认".into(),
            },
            None,
        )),
        86038 => Ok((
            QrLoginState {
                status: "expired".into(),
                qrcode_url: String::new(),
                message: "二维码已过期".into(),
            },
            None,
        )),
        _ => Ok((
            QrLoginState {
                status: "waiting".into(),
                qrcode_url: String::new(),
                message: "等待扫码".into(),
            },
            None,
        )),
    }
}

/// 查询当前登录用户
pub async fn current_user(client: &BiliClient) -> AppResult<Option<crate::bili::models::UserInfo>> {
    if !client.is_logged_in().await {
        return Ok(None);
    }
    let nav = client
        .get("https://api.bilibili.com/x/web-interface/nav", Vec::new(), false)
        .await?;
    let is_login = nav["isLogin"].as_bool().unwrap_or(false);
    if !is_login {
        return Ok(None);
    }
    Ok(Some(crate::bili::models::UserInfo {
        mid: nav["mid"].as_i64().unwrap_or(0),
        uname: nav["uname"].as_str().unwrap_or("").to_string(),
        face: nav["face"].as_str().unwrap_or("").to_string(),
        is_login: true,
    }))
}
