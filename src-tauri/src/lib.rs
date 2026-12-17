pub mod bili;
pub mod download;
pub mod error;
pub mod mpv;
pub mod mpv_embed;
pub mod settings;
mod store_util;

use bili::client::BiliClient;
use bili::models::{
    AppSettings, Comment, Credentials, DependencyStatus, InterpMode, PlayInfo, QrLoginState,
    UserInfo, VideoCard, VideoDetail,
};
use base64::Engine;
use download::{DownloadItem, DownloadManager};
use error::{AppError, AppResult};
use mpv::MpvController;
use mpv_embed::MpvEmbedController;
use settings::{Store, WatchProgress};
use std::sync::Arc;
use tauri::{Emitter, Manager, State};

struct AppState {
    client: BiliClient,
    store: Store,
    mpv: MpvController,
    mpv_embed: Arc<MpvEmbedController>,
    download_mgr: Arc<DownloadManager>,
}

// ---------------- 账号命令 ----------------

#[tauri::command]
async fn get_login_user(state: State<'_, AppState>) -> AppResult<Option<UserInfo>> {
    bili::auth::current_user(&state.client).await
}

#[tauri::command]
async fn get_login_qrcode(state: State<'_, AppState>) -> AppResult<QrLoginState> {
    bili::auth::generate_qrcode(&state.client).await
}

#[tauri::command]
async fn poll_login_qrcode(state: State<'_, AppState>) -> AppResult<QrLoginState> {
    let (qr, creds) = bili::auth::poll_qrcode(&state.client).await?;
    if let Some(c) = creds {
        state.store.save_credentials(c).await?;
    }
    Ok(qr)
}

#[tauri::command]
async fn logout(state: State<'_, AppState>) -> AppResult<()> {
    state.client.set_credentials(Credentials::default()).await;
    state.store.clear_credentials().await
}

// ---------------- 内容命令 ----------------

#[tauri::command]
async fn get_recommend(
    state: State<'_, AppState>,
    refresh_index: i64,
) -> AppResult<Vec<VideoCard>> {
    bili::content::recommend(&state.client, refresh_index).await
}

#[tauri::command]
async fn search_videos(
    state: State<'_, AppState>,
    keyword: String,
    page: i64,
) -> AppResult<Vec<VideoCard>> {
    bili::content::search(&state.client, &keyword, page).await
}

#[tauri::command]
async fn get_video_detail(
    state: State<'_, AppState>,
    bvid: String,
) -> AppResult<VideoDetail> {
    bili::content::video_detail(&state.client, &bvid).await
}

// ---------------- 互动命令 ----------------

#[tauri::command]
async fn get_comments(state: State<'_, AppState>, aid: i64) -> AppResult<Vec<Comment>> {
    bili::interact::comments(&state.client, aid).await
}

#[tauri::command]
async fn video_like(state: State<'_, AppState>, aid: i64, on: bool) -> AppResult<()> {
    bili::interact::like(&state.client, aid, on).await
}

#[tauri::command]
async fn video_coin(state: State<'_, AppState>, aid: i64) -> AppResult<()> {
    bili::interact::coin(&state.client, aid).await
}

#[tauri::command]
async fn video_favorite(
    state: State<'_, AppState>,
    aid: i64,
    on: bool,
) -> AppResult<()> {
    bili::interact::favorite(&state.client, aid, on).await
}

#[tauri::command]
async fn report_history(
    state: State<'_, AppState>,
    aid: i64,
    cid: i64,
    progress: i64,
) -> AppResult<()> {
    bili::interact::report_history(&state.client, aid, cid, progress).await
}

// ---------------- 播放与弹幕 ----------------

#[tauri::command]
async fn get_watch_progress(
    state: State<'_, AppState>,
    bvid: String,
    cid: i64,
) -> AppResult<Option<WatchProgress>> {
    Ok(state.store.get_progress(&bvid, cid).await)
}

#[tauri::command]
async fn save_watch_progress(
    state: State<'_, AppState>,
    bvid: String,
    cid: i64,
    position: f64,
    duration: f64,
    aid: Option<i64>,
    mid: Option<i64>,
    title: Option<String>,
    pic: Option<String>,
    owner: Option<String>,
) -> AppResult<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let old = state.store.get_progress(&bvid, cid).await;
    state.store.save_progress(WatchProgress {
        bvid,
        aid: aid.or_else(|| old.as_ref().map(|p| p.aid)).unwrap_or(0),
        cid,
        mid: mid.or_else(|| old.as_ref().map(|p| p.mid)).unwrap_or(0),
        position,
        duration,
        updated_at: now,
        title: title.unwrap_or_else(|| old.as_ref().map(|p| p.title.clone()).unwrap_or_default()),
        pic: pic.unwrap_or_else(|| old.as_ref().map(|p| p.pic.clone()).unwrap_or_default()),
        owner: owner.unwrap_or_else(|| old.as_ref().map(|p| p.owner.clone()).unwrap_or_default()),
    }).await
}

#[tauri::command]
async fn list_watch_progress(state: State<'_, AppState>) -> AppResult<Vec<WatchProgress>> {
    Ok(state.store.list_progress().await)
}

#[tauri::command]
async fn remove_watch_progress(state: State<'_, AppState>, bvid: String, cid: i64) -> AppResult<()> {
    state.store.remove_progress(&bvid, cid).await
}

// ---- 稍后再看 ----

#[tauri::command]
async fn add_watch_later(
    state: State<'_, AppState>,
    bvid: String,
    cid: i64,
    aid: i64,
    mid: i64,
    title: String,
    pic: String,
    owner: String,
    position: f64,
    duration: f64,
) -> AppResult<()> {
    use crate::settings::WatchLaterItem;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    state
        .store
        .add_watch_later(WatchLaterItem {
            bvid,
            cid,
            aid,
            mid,
            title,
            pic,
            owner,
            position,
            duration,
            added_at: now as i64,
        })
        .await
}

#[tauri::command]
async fn remove_watch_later(
    state: State<'_, AppState>,
    bvid: String,
    cid: i64,
) -> AppResult<()> {
    state.store.remove_watch_later(&bvid, cid).await
}

#[tauri::command]
async fn list_watch_later(state: State<'_, AppState>) -> AppResult<Vec<crate::settings::WatchLaterItem>> {
    Ok(state.store.list_watch_later().await)
}

#[tauri::command]
async fn is_in_watch_later(
    state: State<'_, AppState>,
    bvid: String,
    cid: i64,
) -> AppResult<bool> {
    Ok(state.store.is_in_watch_later(&bvid, cid).await)
}

// ---- 离线缓存 ----

#[tauri::command]
async fn start_download(
    state: State<'_, AppState>,
    app: tauri::AppHandle,
    bvid: String,
    cid: i64,
    aid: i64,
    mid: i64,
    title: String,
    pic: String,
    owner: String,
    duration: f64,
    video_url: String,
    audio_url: String,
) -> AppResult<()> {
    let http_client = state.client.http.clone();
    crate::download::spawn_download(
        state.download_mgr.clone(),
        app,
        bvid,
        cid,
        aid,
        mid,
        title,
        pic,
        owner,
        duration,
        video_url,
        audio_url,
        http_client,
    )
    .await;
    Ok(())
}

#[tauri::command]
async fn list_downloads(state: State<'_, AppState>) -> AppResult<Vec<DownloadItem>> {
    Ok(state.download_mgr.list().await)
}

#[tauri::command]
async fn remove_download(state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.download_mgr.remove(&id).await;
    Ok(())
}

#[tauri::command]
async fn is_downloaded(
    state: State<'_, AppState>,
    bvid: String,
    cid: i64,
) -> AppResult<bool> {
    Ok(state.download_mgr.is_downloaded(&bvid, cid).await)
}

// ---- 番剧已移除 ----

#[tauri::command]
async fn get_play_info(
    state: State<'_, AppState>,
    bvid: String,
    cid: i64,
) -> AppResult<PlayInfo> {
    bili::player::play_info(&state.client, &bvid, cid).await
}

#[tauri::command]
async fn get_danmaku_ass(
    state: State<'_, AppState>,
    cid: i64,
    duration_sec: i64,
) -> AppResult<String> {
    let elems = bili::danmaku::fetch_danmaku(&state.client, cid, duration_sec).await?;
    let s = state.store.settings.read().await.clone();
    let ass = bili::danmaku::to_ass_with_filter(
        &elems,
        s.danmaku_opacity,
        s.danmaku_scale,
        s.danmaku_density,
        &s.danmaku_block_types,
        s.danmaku_display_area,
    );
    let path = state.store.data_dir().unwrap_or_else(|| std::path::Path::new("."))
        .join(format!("danmaku-{}.ass", chrono_lite_ts()));
    tokio::fs::write(&path, &ass).await?;
    state.mpv_embed.set_danmaku_path(path.to_string_lossy().to_string());
    Ok(ass)
}

/// 字幕轨道列表
#[tauri::command]
async fn get_subtitles(
    state: State<'_, AppState>,
    bvid: String,
    cid: i64,
) -> AppResult<Vec<bili::models::SubtitleTrack>> {
    bili::player::subtitle_list(&state.client, &bvid, cid).await
}

/// 下载并加载指定字幕到 mpv（写入 srt 后 sub-add）；url 为空则关闭字幕
#[tauri::command]
async fn player_load_subtitle_track(
    state: State<'_, AppState>,
    url: String,
) -> AppResult<String> {
    if url.is_empty() {
        if use_embed(&state) {
            state.mpv_embed.set_cc_subtitle("", false)?;
        } else {
            let _ = state.mpv.set_danmaku_visible(false).await;
        }
        return Ok(String::new());
    }
    let srt = bili::player::subtitle_srt(&state.client, &url).await?;
    let dir = state
        .store
        .data_dir()
        .unwrap_or_else(|| std::path::Path::new("."))
        .to_path_buf();
    let path = dir.join(format!("subtitle-{}.srt", chrono_lite_ts()));
    tokio::fs::write(&path, &srt).await?;
    let path_s = path.to_string_lossy().to_string();
    if use_embed(&state) {
        state.mpv_embed.set_cc_subtitle(&path_s, true)?;
    } else {
        state.mpv.load_subtitle(&path_s).await?;
    }
    Ok(path_s)
}

fn chrono_lite_ts() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 仅切换 CC 字幕显隐（不影响弹幕）
#[tauri::command]
async fn player_set_sub_visible(state: State<'_, AppState>, visible: bool) -> AppResult<()> {
    if use_embed(&state) {
        state.mpv_embed.set_cc_visible(visible)?;
    } else if !visible {
        state.mpv.set_danmaku_visible(false).await?;
    }
    Ok(())
}

// ---------------- 设置命令 ----------------

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> AppResult<AppSettings> {
    Ok(state.store.settings.read().await.clone())
}

#[tauri::command]
async fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> AppResult<()> {
    state.store.save_settings(settings).await
}

#[tauri::command]
async fn check_interp_deps(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> AppResult<DependencyStatus> {
    let dir = app.path().app_data_dir()?;
    let _ = state;
    Ok(mpv::check_dependencies(&dir))
}

/// 打开浏览器到 SVP/RIFE 下载页 + 写好 .vpy 脚本模板
#[tauri::command]
async fn open_interp_download(mode: String, app: tauri::AppHandle) -> AppResult<()> {
    let data_dir = app.path().app_data_dir()?;
    let vs_dir = data_dir.join("vs");
    std::fs::create_dir_all(&vs_dir).ok();

    let (url, vpy_content) = match mode.as_str() {
        "svp" => (
            // VapourSynth 官网 + SVPflow GitHub Release
            "https://www.svp-team.com/wiki/Download",
            r#"import vapoursynth as vs
import sys

core = vs.core

# 读取上游帧（由 mpv vapoursynth 滤镜传入）
clip = core.avsource.AVISource(sys.argv[1]) if len(sys.argv) > 1 else None
# 实际使用时由 mpv 传输入 clip，这里占位
"#.to_string(),
        ),
        "rife" => (
            "https://github.com/nihui/rife-ncnn-vulkan/releases",
            r#"import vapoursynth as vs
import sys

core = vs.core

# RIFE AI 补帧脚本模板
# 需要安装 vs_rife 插件和模型文件
"#.to_string(),
        ),
        _ => return Err(AppError::player(format!("未知的补帧模式: {mode}"))),
    };

    // 写 .vpy 模板（让 mpv 不会报"脚本不存在"）
    let vpy_path = vs_dir.join(match mode.as_str() {
        "svp" => "svp.vpy",
        "rife" => "rife.vpy",
        _ => unreachable!(),
    });
    std::fs::write(&vpy_path, &vpy_content).ok();

    // 打开浏览器（Windows: cmd /C start URL）
    #[cfg(windows)]
    let _ = std::process::Command::new("cmd")
        .arg("/C").arg("start").arg(url)
        .spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    println!("[interp_download] mode={mode}  打开 {url}  脚本 {}", vpy_path.display());
    Ok(())
}

// ---------------- 播放器命令 ----------------

/// embed 就绪就用 embed，否则 fallback 到 mpv.exe 进程
fn use_embed(state: &AppState) -> bool { state.mpv_embed.is_initialized() }

#[tauri::command]
async fn player_load(
    state: State<'_, AppState>,
    video_url: String,
    audio_url: String,
    ass_text: String,
) -> AppResult<()> {
    println!("[cmd] player_load 到达 Rust (embed_ready={})", state.mpv_embed.is_initialized());
    if use_embed(&state) {
        state.mpv_embed.load(&video_url, &audio_url, &ass_text).await
    } else {
        state.mpv.load(&video_url, &audio_url, &ass_text).await
    }
}

#[tauri::command]
async fn player_play(state: State<'_, AppState>) -> AppResult<()> {
    if use_embed(&state) { state.mpv_embed.set_pause(false); Ok(()) }
    else { state.mpv.set_pause(false).await }
}

#[tauri::command]
async fn player_pause(state: State<'_, AppState>) -> AppResult<()> {
    if use_embed(&state) { state.mpv_embed.set_pause(true); Ok(()) }
    else { state.mpv.set_pause(true).await }
}

#[tauri::command]
async fn player_seek(state: State<'_, AppState>, seconds: f64) -> AppResult<()> {
    if use_embed(&state) { state.mpv_embed.seek(seconds); Ok(()) }
    else { state.mpv.seek(seconds).await }
}

#[tauri::command]
async fn player_set_volume(state: State<'_, AppState>, volume: i64) -> AppResult<()> {
    if use_embed(&state) { state.mpv_embed.set_volume(volume); Ok(()) }
    else { state.mpv.set_volume(volume).await }
}

#[tauri::command]
async fn player_set_speed(state: State<'_, AppState>, speed: f64) -> AppResult<()> {
    if use_embed(&state) { state.mpv_embed.set_speed(speed); Ok(()) }
    else { state.mpv.set_speed(speed).await }
}

#[tauri::command]
async fn player_set_fullscreen(state: State<'_, AppState>, full: bool) -> AppResult<()> {
    if use_embed(&state) { state.mpv_embed.set_fullscreen(full); Ok(()) }
    else { state.mpv.set_fullscreen(full).await }
}

#[tauri::command]
async fn player_toggle_danmaku(state: State<'_, AppState>, visible: bool) -> AppResult<()> {
    if use_embed(&state) { state.mpv_embed.set_danmaku(visible); Ok(()) }
    else { state.mpv.set_danmaku_visible(visible).await }
}

#[tauri::command]
async fn player_reload_danmaku(state: State<'_, AppState>) -> AppResult<()> {
    if use_embed(&state) {
        state.mpv_embed.reload_danmaku()
    } else {
        // fallback 进程模式下 mpv 会检测同名 ASS 变化；无需重新拉取视频。
        Ok(())
    }
}

#[tauri::command]
async fn player_set_interp(state: State<'_, AppState>, mode: InterpMode) -> AppResult<()> {
    let target_fps = state.store.settings.read().await.target_fps;
    if use_embed(&state) { state.mpv_embed.set_interp(mode, target_fps) }
    else { state.mpv.set_interp(mode).await }
}

#[tauri::command]
async fn player_set_quality_enhancer(
    state: State<'_, AppState>,
    mode: crate::bili::models::QualityEnhancer,
) -> AppResult<()> {
    if use_embed(&state) {
        state.mpv_embed.set_quality_enhancer(mode).await
    } else {
        Err(AppError::player("画质增强仅支持 libmpv 嵌入模式"))
    }
}

/// 通知 Rust mpv 在 Tauri 主窗口内的位置（前端驱动，像素坐标）
#[tauri::command]
fn player_set_embed_rect(state: State<'_, AppState>, x: i32, y: i32, w: i32, h: i32) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static RECT_LOG: AtomicUsize = AtomicUsize::new(0);
    if RECT_LOG.fetch_add(1, Ordering::Relaxed) < 5 {
        println!("[cmd] embed_rect = ({x},{y},{w},{h})");
    }
    if use_embed(&state) { state.mpv_embed.set_child_rect(x, y, w, h); }
    else { state.mpv.set_embed_rect(x, y, w, h); }
}

/// 预热 mpv：应用启动后后台调用一次
#[tauri::command]
async fn player_prewarm(state: State<'_, AppState>) -> AppResult<()> {
    if use_embed(&state) { Ok(()) }
    else { state.mpv.ensure_started().await }
}

/// 播放器截图 → 返回保存路径
#[tauri::command]
async fn player_screenshot(state: State<'_, AppState>) -> AppResult<String> {
    if use_embed(&state) { state.mpv_embed.take_screenshot().await }
    else { state.mpv.screenshot().await }
}

/// 画中画切换
#[tauri::command]
async fn player_toggle_pip(state: State<'_, AppState>) -> AppResult<()> {
    if use_embed(&state) { state.mpv_embed.toggle_pip(); Ok(()) }
    else { state.mpv.toggle_pip().await }
}

/// 加载字幕
#[tauri::command]
async fn player_load_subtitle(state: State<'_, AppState>, url: String) -> AppResult<()> {
    if use_embed(&state) { state.mpv_embed.load_subtitle(&url) }
    else { state.mpv.load_subtitle(&url).await }
}

/// mpv 窗口三态切换（embed 模式下忽略，因为 child HWND 跟 Tauri 走）
#[tauri::command]
async fn player_set_window_mode(state: State<'_, AppState>, mode: String) -> AppResult<()> {
    if use_embed(&state) {
        match mode.as_str() {
            "pip" => state.mpv_embed.enter_pip(),
            "fullscreen" => state.mpv_embed.enter_fullscreen(),
            _ => state.mpv_embed.exit_to_inline(),
        }
    } else {
        crate::mpv::set_window_mode(&state.mpv, &mode);
    }
    Ok(())
}

/// mpv 窗口自由矩形
#[tauri::command]
async fn player_set_window_rect(
    state: State<'_, AppState>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> AppResult<()> {
    crate::mpv::set_window_rect(&state.mpv, x, y, w, h);
    Ok(())
}

/// mpv 窗口置顶切换
#[tauri::command]
async fn player_set_topmost(state: State<'_, AppState>, topmost: bool) -> AppResult<()> {
    crate::mpv::set_topmost(&state.mpv, topmost);
    Ok(())
}

// ---------------- 空间命令 ----------------

#[tauri::command]
async fn get_space_info(state: State<'_, AppState>, mid: i64) -> AppResult<bili::space::UserSpaceInfo> {
    bili::space::space_info(&state.client, mid).await
}

#[tauri::command]
async fn get_space_videos(
    state: State<'_, AppState>,
    mid: i64,
    pn: i64,
) -> AppResult<Vec<bili::models::VideoCard>> {
    bili::space::space_videos(&state.client, mid, pn).await
}

#[tauri::command]
async fn get_space_dynamics(
    state: State<'_, AppState>,
    mid: i64,
) -> AppResult<Vec<bili::space::DynamicItem>> {
    bili::space::space_dynamics(&state.client, mid).await
}

/// 图片代理：B 站 CDN 对没有 Referer 的请求返回 403；
/// 前端 <img> 标签带 Referer 不便，这里用 Rust 后端代拉并转 data URI。
/// 同时 http:// 协议在 WebView2 混合内容策略下可能被阻断，统一改成 https://。
#[tauri::command]
async fn proxy_image(
    state: State<'_, AppState>,
    url: String,
) -> AppResult<String> {
    let trimmed = url.trim().trim_end_matches('"');
    let fixed = if trimmed.starts_with("//") {
        format!("https:{}", trimmed)
    } else if trimmed.starts_with("http://") {
        trimmed.replace("http://", "https://")
    } else if !trimmed.starts_with("http") {
        // 兜底补 https
        format!("https://{}", trimmed.trim_start_matches("//"))
    } else {
        trimmed.to_string()
    };
    let bytes = state
        .client
        .raw_get_bytes(&fixed)
        .await
        .map_err(|e| AppError::player(format!("图片加载失败: {e}")))?;
    let mime = infer_mime(&bytes);
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}

fn infer_mime(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        "image/png"
    } else if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        "image/jpeg"
    } else if bytes.len() >= 4 && &bytes[..4] == b"GIF8" {
        "image/gif"
    } else if bytes.len() >= 12 && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "application/octet-stream"
    }
}

/// 打包后的资源位于 `resource_dir()/resources/...`（保留 resources 前缀），
/// 开发运行时则可能直接位于 resource_dir()。统一在这里做兼容。
pub(crate) fn resources_root(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    let dir = app.path().resource_dir().ok()?;
    let nested = dir.join("resources");
    Some(if nested.is_dir() { nested } else { dir })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::new().build())
        .setup(|app| {
            println!("[setup] === 进入 setup ===");
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir).ok();
            let vs_dir = data_dir.join("vs");
            std::fs::create_dir_all(&vs_dir).ok();
            // 将随包的补帧参考脚本播种到数据目录（已存在则不覆盖）
            let res_root = resources_root(app.handle());
            if let Some(res_dir) = &res_root {
                for name in ["svp.vpy", "rife.vpy"] {
                    let src = res_dir.join("vs").join(name);
                    let dst = vs_dir.join(name);
                    if src.exists() && !dst.exists() {
                        let _ = std::fs::copy(src, dst);
                    }
                }
            }

            let store = Store::load(&data_dir)?;
            let download_mgr = Arc::new(DownloadManager::new(&data_dir));
            let client = BiliClient::new();
            // 后台拿 buvid3（coin 等接口需要反刷 cookie）
            let c_init = client.clone();
            tauri::async_runtime::spawn(async move {
                let _ = c_init.init_buvid3().await;
            });
            let creds = store.credentials.blocking_read().clone();
            if !creds.sessdata.is_empty() {
                let c = client.clone();
                tauri::async_runtime::block_on(async move { c.set_credentials(creds).await });
            }
            let data_dir_2 = data_dir.clone();
            let mpv = MpvController::new(app.handle().clone(), data_dir_2);
            let mpv_dir = if cfg!(debug_assertions) {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("resources").join("mpv")
            } else {
                res_root
                    .clone()
                    .or_else(|| app.handle().path().resource_dir().ok())
                    .unwrap_or_default()
                    .join("mpv")
            };
            let libmpv_dll = mpv_dir.join("libmpv-2.dll");
            let mpv_embed = Arc::new(MpvEmbedController::new(
                app.handle().clone(),
                data_dir.clone(),
                libmpv_dll.clone(),
            ));

            // 主线程预创建渲染 child HWND（避免后台线程建窗 + mpv 消息泵死锁）
            if libmpv_dll.exists() {
                if let Err(e) = mpv_embed.precreate_child() {
                    println!("[setup] ⚠️ 预创建渲染窗口失败：{}", e);
                }
            }

            // 后台 embed init
            let embed_for_init = Arc::clone(&mpv_embed);
            let app_for_emit = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if libmpv_dll.exists() {
                    match embed_for_init.init().await {
                        Ok(_) => {
                            println!("[setup] ✅ libmpv embed 就绪（wid = Tauri 主窗口）");
                            let _ = app_for_emit.emit("mpv-embed-ready", ());
                        }
                        Err(e) => println!("[setup] ⚠️ embed init 失败：{}", e),
                    }
                }
            });

            app.manage(AppState {
                client,
                store,
                mpv,
                mpv_embed,
                download_mgr,
            });
            println!("[setup] === setup 返回 ===");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_login_user,
            get_login_qrcode,
            poll_login_qrcode,
            logout,
            get_recommend,
            search_videos,
            get_video_detail,
            get_comments,
            video_like,
            video_coin,
            video_favorite,
            report_history,
            get_watch_progress,
            save_watch_progress,
            list_watch_progress,
            remove_watch_progress,
            add_watch_later,
            remove_watch_later,
            list_watch_later,
            is_in_watch_later,
            start_download,
            list_downloads,
            remove_download,
            is_downloaded,
            get_play_info,
            get_danmaku_ass,
            get_subtitles,
            player_load_subtitle_track,
            player_set_sub_visible,
            get_settings,
            save_settings,
            check_interp_deps,
            open_interp_download,
            player_load,
            player_play,
            player_pause,
            player_seek,
            player_set_volume,
            player_set_speed,
            player_set_fullscreen,
            player_toggle_danmaku,
            player_reload_danmaku,
            player_set_interp,
            player_set_quality_enhancer,
            player_set_embed_rect,
            player_prewarm,
            player_screenshot,
            player_toggle_pip,
            player_load_subtitle,
            player_set_window_mode,
            player_set_window_rect,
            player_set_topmost,
            get_space_info,
            get_space_videos,
            get_space_dynamics,
            proxy_image
        ])
        .build(tauri::generate_context!())
        .expect("构建应用失败")
        .run(|app_handle, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                // 退出前清理 mpv：停止事件线程、销毁 ctx/窗口、释放 DLL
                if let Some(state) = app_handle.try_state::<AppState>() {
                    println!("[shutdown] 清理 mpv embed...");
                    state.mpv_embed.destroy();
                    println!("[shutdown] 清理 mpv 进程...");
                    // 旧进程控制器的 shutdown 是 async，这里用 block_on 兜底
                    tauri::async_runtime::block_on(state.mpv.shutdown());
                }
            }
        });
}
