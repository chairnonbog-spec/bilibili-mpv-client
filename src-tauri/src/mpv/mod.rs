use crate::bili::models::InterpMode;
use crate::error::{AppError, AppResult};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use tauri::{AppHandle, Emitter};
use tokio::io::{split, AsyncBufReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

static MPV_SEQ: AtomicU64 = AtomicU64::new(0);
static MPV_WINDOW_TITLE: &str = "mpv-bili-player";

/// mpv 播放控制器：子进程 + JSON IPC + HWND 内嵌到 Tauri 窗口
pub struct MpvController {
    child: Mutex<Option<Child>>,
    writer: Mutex<Option<WriteHalf<NamedPipeClient>>>,
    pipe_name: Mutex<String>,
    app: AppHandle,
    ass_path: PathBuf,
    vs_dir: PathBuf,
    screenshots_dir: PathBuf,
    /// mpv 子进程窗口的 HWND（嵌入成功后持有，作为 isize 存）
    mpv_hwnd: Arc<StdMutex<Option<isize>>>,

    /// mpv 是否已嵌入到父窗口
    embedded: Arc<StdMutex<bool>>,
}

impl MpvController {
    pub fn new(app: AppHandle, data_dir: PathBuf) -> Self {
        let seq = MPV_SEQ.fetch_add(1, Ordering::SeqCst);
        let pipe_name = format!(r"\\.\pipe\mpv-bili-{}-{}", std::process::id(), seq);
        let ass_path = data_dir.join("danmaku.ass");
        let vs_dir = data_dir.join("vs");
        let screenshots_dir = data_dir.join("screenshots");


        Self {
            child: Mutex::new(None),
            writer: Mutex::new(None),
            pipe_name: Mutex::new(pipe_name),
            app,
            ass_path,
            vs_dir,
            screenshots_dir,
            mpv_hwnd: Arc::new(StdMutex::new(None)),

            embedded: Arc::new(StdMutex::new(false)),
        }
    }

    pub fn set_embed_rect(&self, x: i32, y: i32, w: i32, h: i32) {
        if let Some(mpv) = *self.mpv_hwnd.lock().unwrap() {
            unsafe {
                move_window_win32(mpv, x, y, w, h);
            }
        }
    }

    fn locate_mpv(&self) -> String {
        if let Some(res) = crate::resources_root(&self.app) {
            let c = res.join("mpv").join("mpv.exe");
            if c.exists() {
                return c.to_string_lossy().to_string();
            }
        }
        let dev = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("mpv")
            .join("mpv.exe");
        if dev.exists() {
            return dev.to_string_lossy().to_string();
        }
        "mpv".to_string()
    }

    pub async fn ensure_started(&self) -> AppResult<()> {
        {
            let w = self.writer.lock().await;
            if w.is_some() {
                // writer 存在 → 检查 pipe 健康（发个 ping）
                if self.ping().await.is_ok() {
                    return Ok(());
                }
                // 死 pipe → 清掉
                *self.writer.lock().await = None;
                *self.child.lock().await = None;
                *self.mpv_hwnd.lock().unwrap() = None;
                *self.embedded.lock().unwrap() = false;
            }
        }
        cleanup_zombie_mpv();

        let exe = self.locate_mpv();
        // 查找 input.conf（随包资源 → 开发资源）
        let input_conf = {
            let p1 = crate::resources_root(&self.app)
                .map(|d| d.join("mpv").join("input.conf"))
                .filter(|p| p.exists());
            let p2 = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("resources")
                .join("mpv")
                .join("input.conf");
            p1.unwrap_or(p2).to_string_lossy().to_string()
        };
        let mut cmd = Command::new(&exe);
        cmd.arg(format!(
            "--input-ipc-server={}",
            self.pipe_name.lock().await.as_str()
        ))
        .arg(format!("--input-conf={input_conf}"))
        .arg("--force-window=yes")
        .arg("--idle=yes")
        .arg("--title=mpv-bili-player")
        .arg("--vo=gpu-next")
        .arg("--hwdec=auto-safe")
        .arg("--keep-open=yes")
        .arg("--really-quiet")
        .arg("--no-border")
        .arg("--geometry=800x450+200+150")
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

        // 注意：绝对不能用 CREATE_NO_WINDOW！那会导致 mpv 根本不出可见窗口

        println!("[mpv] 🟢 Spawning mpv: {exe}");
        let child = cmd
            .spawn()
            .map_err(|e| AppError::player(format!("无法启动 mpv（{exe}）：{e}")))?;
        println!("[mpv] ✅ Spawned, pid={}", child.id().unwrap_or(0));
        *self.child.lock().await = Some(child);

        let client = {
            let mut last_err = None;
            let mut ok = None;
            for _ in 0..80 {
                match ClientOptions::new().open(self.pipe_name.lock().await.as_str()) {
                    Ok(c) => {
                        ok = Some(c);
                        break;
                    }
                    Err(e) => {
                        last_err = Some(e);
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    }
                }
            }
            ok.ok_or_else(|| {
                AppError::player(format!("连接 mpv IPC 失败: {:?}", last_err))
            })?
        };

        let (read_half, write_half): (ReadHalf<NamedPipeClient>, WriteHalf<NamedPipeClient>) =
            split(client);
        *self.writer.lock().await = Some(write_half);

        let app = self.app.clone();
        tokio::spawn(async move {
            let mut buf = BufReader::new(read_half);
            let mut line = String::new();
            loop {
                line.clear();
                match buf.read_line(&mut line).await {
                    Ok(0) => break,
                    Ok(_) => {
                        if let Ok(v) = serde_json::from_str::<Value>(&line) {
                            if v.get("event").and_then(|e| e.as_str())
                                == Some("property-change")
                            {
                                let name = v
                                    .get("name")
                                    .and_then(|n| n.as_str())
                                    .unwrap_or("");
                                let data = v
                                    .get("data")
                                    .cloned()
                                    .unwrap_or(Value::Null);
                                let event = match name {
                                    "time-pos" => Some("player://time-pos"),
                                    "pause" => Some("player://pause"),
                                    "duration" => Some("player://duration"),
                                    "video-codec" => Some("player://loaded"),
                                    _ => None,
                                };
                                if let Some(ev) = event {
                                    let _ = app.emit(ev, data);
                                }
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            // 管道关了，emit disconnect
            let _ = app.emit("player://disconnect", Value::Null);
        });

        self.send(&json!(["observe_property", 1usize, "time-pos"])).await?;
        self.send(&json!(["observe_property", 2usize, "pause"])).await?;
        self.send(&json!(["observe_property", 3usize, "duration"])).await?;

        // 内嵌暂时禁用：WebView2 (DirectComposition) + mpv D3D 渲染混合有层级/崩溃问题
        // mpv 保持独立悬浮窗口，Rust 通过 HWND 控制尺寸/位置/置顶（空闲态小窗口→播放态放大）

        // 后台异步：等 mpv 窗口出现，存 HWND
        let hwnd_holder = self.mpv_hwnd.clone();
        let app_holder = self.app.clone();
        tokio::spawn(async move {
            for _ in 0..60 {
                if let Some(hwnd) = unsafe { find_window_by_title(MPV_WINDOW_TITLE) } {
                    *hwnd_holder.lock().unwrap() = Some(hwnd);
                    println!("[mpv] ✅ 找到 mpv HWND={hwnd}");
                    // 默认进入 idle 小窗口态
                    show_idle_window(hwnd);
                    let _ = app_holder.emit("mpv://window-ready", ());
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
            println!("[mpv] ⚠️ 超时未找到 mpv HWND");
        });

        Ok(())
    }

    async fn ping(&self) -> AppResult<()> {
        self.send(&json!(["get_property", "pause"])).await
    }

    async fn send(&self, args: &serde_json::Value) -> AppResult<()> {
        let mut guard = self.writer.lock().await;
        let w = guard
            .as_mut()
            .ok_or_else(|| AppError::player("mpv 未初始化"))?;
        let msg = format!(
            "{}\n",
            serde_json::to_string(&json!({ "command": args }))?
        );
        match w.write_all(msg.as_bytes()).await {
            Ok(_) => Ok(()),
            Err(e) => {
                // 写失败 → 清理 pipe
                drop(guard);
                *self.writer.lock().await = None;
                Err(AppError::player(format!("IPC 写入失败: {e}")))
            }
        }
    }

    pub async fn load(&self, video_url: &str, audio_url: &str, ass_text: &str) -> AppResult<()> {
        self.ensure_started().await?;
        if !ass_text.is_empty() {
            tokio::fs::write(&self.ass_path, ass_text).await?;
        }
        // B 站 CDN 需要 Referer，否则 403
        self.send(&json!(["set_property", "referrer", "https://www.bilibili.com/"])).await?;
        // Cookie 对 DASH 流也可能需要
        self.send(&json!(["set_property", "http-header-fields", ["User-Agent: Mozilla/5.0", "Referer: https://www.bilibili.com/"]])).await?;
        println!("[mpv] loadfile video={}", &video_url[..video_url.len().min(80)]);
        self.send(&json!(["loadfile", video_url, "replace"])).await?;
        if !audio_url.is_empty() {
            println!("[mpv] audio-add audio={}", &audio_url[..audio_url.len().min(80)]);
            self.send(&json!(["audio-add", audio_url, "select"])).await?;
        }
        if self.ass_path.exists() {
            self.send(&json!(["sub-add", self.ass_path.to_string_lossy(), "select"])).await?;
        }
        Ok(())
    }

    pub async fn set_pause(&self, pause: bool) -> AppResult<()> {
        self.send(&json!(["set_property", "pause", pause])).await
    }
    pub async fn seek(&self, secs: f64) -> AppResult<()> {
        self.send(&json!(["seek", secs, "absolute"])).await
    }
    pub async fn set_volume(&self, v: i64) -> AppResult<()> {
        self.send(&json!(["set_property", "volume", v])).await
    }
    pub async fn set_speed(&self, s: f64) -> AppResult<()> {
        self.send(&json!(["set_property", "speed", s])).await
    }
    pub async fn set_danmaku_visible(&self, visible: bool) -> AppResult<()> {
        self.send(&json!(["set_property", "sub-visibility", visible])).await
    }
    pub async fn set_fullscreen(&self, on: bool) -> AppResult<()> {
        self.send(&json!(["set_property", "fullscreen", on])).await
    }

    /// 截图 → data_dir/screenshots/ → 返回路径
    pub async fn screenshot(&self) -> AppResult<String> {
        std::fs::create_dir_all(&self.screenshots_dir).ok();
        let ts = chrono_lite();
        let path = self.screenshots_dir.join(format!("bili-{ts}.png"));
        let cmd = json!([
            "screenshot-to-file",
            path.to_string_lossy(),
            "subtitles"
        ]);
        self.send(&cmd).await?;
        Ok(path.to_string_lossy().to_string())
    }

    /// 画中画切换
    pub async fn toggle_pip(&self) -> AppResult<()> {
        self.send(&json!(["set_property", "picture-in-picture", true])).await
    }

    /// 加载字幕（vtt/srt URL → mpv sub-add 或 convert）
    pub async fn load_subtitle(&self, url: &str) -> AppResult<()> {
        self.send(&json!(["sub-add", url, "select"])).await
    }

    pub async fn set_interp(&self, mode: InterpMode) -> AppResult<()> {
        let _ = self.send(&json!(["vf", "remove", "@bili_vapoursynth"])).await;
        match mode {
            InterpMode::Off => {
                self.send(&json!(["set_property", "interpolation", false])).await?;
            }
            InterpMode::Builtin => {
                self.send(&json!(["set_property", "interpolation", true])).await?;
                self.send(&json!(["set_property", "video-sync", "display-resample"]))
                    .await?;
                self.send(&json!(["set_property", "tscale", "oversample"])).await?;
            }
            InterpMode::Svp | InterpMode::Rife => {
                let vpy = match mode {
                    InterpMode::Svp => self.vs_dir.join("svp.vpy"),
                    _ => self.vs_dir.join("rife.vpy"),
                };
                if !vpy.exists() {
                    return Err(AppError::player(
                        "补帧脚本缺失，请先在设置中按引导安装 VapourSynth 与对应插件",
                    ));
                }
                self.send(&json!(["set_property", "interpolation", false])).await?;
                self.send(&json!([
                    "vf",
                    "add",
                    format!(
                        "@bili_vapoursynth:vapoursynth={}",
                        vpy.to_string_lossy()
                    )
                ]))
                .await?;
            }
        }
        Ok(())
    }

    pub async fn shutdown(&self) {
        let _ = self.send(&json!(["quit"])).await;
        if let Some(mut child) = self.child.lock().await.take() {
            let _ = child.kill().await;
        }
        // SetParent 回桌面再销毁 HWND
        if let Some(mpv) = *self.mpv_hwnd.lock().unwrap() {
            unsafe {
                set_parent_win32(mpv, 0);
            }
        }
        *self.mpv_hwnd.lock().unwrap() = None;
        *self.embedded.lock().unwrap() = false;
        *self.writer.lock().await = None;
    }
}

fn chrono_lite() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

// =============== Win32 工具函数 ===============

#[link(name = "user32")]
extern "system" {
    fn FindWindowW(lpClass: *const u16, lpWindow: *const u16) -> isize;
    fn SetParent(hWndChild: isize, hWndNewParent: isize) -> isize;
    fn MoveWindow(hWnd: isize, X: i32, Y: i32, nWidth: i32, nHeight: i32, bRepaint: i32) -> i32;
    fn SetWindowPos(
        hWnd: isize,
        hWndInsertAfter: isize,
        X: i32,
        Y: i32,
        cx: i32,
        cy: i32,
        uFlags: u32,
    ) -> i32;
    #[allow(dead_code)]
    fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
    #[allow(dead_code)]
    fn GetDpiForWindow(hWnd: isize) -> u32;
    fn GetSystemMetrics(nIndex: i32) -> i32;
}

const HWND_TOPMOST: isize = -1;
const HWND_NOTOPMOST: isize = -2;
const SM_CXSCREEN: i32 = 0;
const SM_CYSCREEN: i32 = 1;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_SHOWWINDOW: u32 = 0x0040;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;

unsafe fn find_window_by_title(title: &str) -> Option<isize> {
    let wide: Vec<u16> = title.encode_utf16().collect();
    let hwnd = FindWindowW(std::ptr::null(), wide.as_ptr());
    if hwnd == 0 { None } else { Some(hwnd) }
}

unsafe fn set_parent_win32(child: isize, parent: isize) {
    SetParent(child, parent);
}

unsafe fn move_window_win32(hwnd: isize, x: i32, y: i32, w: i32, h: i32) {
    MoveWindow(hwnd, x, y, w, h, 1);
}

pub fn find_tauri_window_hwnd() -> Option<isize> {
    unsafe { find_window_by_title("哔哩哔哩 MPV 客户端") }
}

// =============== mpv 窗口三态控制 ===============

fn screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// 空闲小窗口（右下角，置顶，220×124）
fn show_idle_window(hwnd: isize) {
    let (sx, sy) = screen_size();
    let w = 240;
    let h = 135; // 16:9-ish idle preview
    let x = (sx - w - 20).max(0);
    let y = (sy - h - 60).max(0);
    unsafe {
        MoveWindow(hwnd, x, y, w, h, 1);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
    println!("[mpv] 🪟 idle mode @ ({x},{y}) {w}x{h} topmost");
}

/// 播放大窗口（居中，1280×720，取消置顶）
fn show_playing_window(hwnd: isize) {
    let (sx, sy) = screen_size();
    let w = 1280.min(sx - 100);
    let h = 720.min(sy - 100);
    let x = ((sx - w) / 2).max(0);
    let y = ((sy - h) / 2).max(0);
    unsafe {
        MoveWindow(hwnd, x, y, w, h, 1);
        SetWindowPos(
            hwnd,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
    println!("[mpv] 🪟 playing mode @ ({x},{y}) {w}x{h}");
}

/// 画中画（右下角置顶，320×180）
fn show_pip_window(hwnd: isize) {
    let (sx, sy) = screen_size();
    let w = 384;
    let h = 216;
    let x = (sx - w - 20).max(0);
    let y = (sy - h - 60).max(0);
    unsafe {
        MoveWindow(hwnd, x, y, w, h, 1);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
    println!("[mpv] 🪟 PiP mode @ ({x},{y}) {w}x{h} topmost");
}

/// 对外 API：按模式切窗口
pub fn set_window_mode(mpv: &MpvController, mode: &str) {
    let hwnd_opt = mpv.mpv_hwnd.lock().unwrap().clone();
    match hwnd_opt {
        Some(hwnd) => match mode {
            "playing" => show_playing_window(hwnd),
            "pip" => show_pip_window(hwnd),
            _ => show_idle_window(hwnd),
        },
        None => println!("[mpv] set_window_mode: 还没找到 HWND，跳过"),
    }
}

/// 对外 API：自由设置矩形
pub fn set_window_rect(mpv: &MpvController, x: i32, y: i32, w: i32, h: i32) {
    let hwnd_opt = mpv.mpv_hwnd.lock().unwrap().clone();
    if let Some(hwnd) = hwnd_opt {
        unsafe {
            MoveWindow(hwnd, x, y, w, h, 1);
        }
    }
}

/// 对外 API：置顶/取消置顶
pub fn set_topmost(mpv: &MpvController, topmost: bool) {
    let hwnd_opt = mpv.mpv_hwnd.lock().unwrap().clone();
    if let Some(hwnd) = hwnd_opt {
        let insert_after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
        unsafe {
            SetWindowPos(
                hwnd,
                insert_after,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

pub fn cleanup_zombie_mpv() {
    let _ = std::process::Command::new("taskkill")
        .args([
            "/F",
            "/IM",
            "mpv.exe",
            "/FI",
            "WINDOWTITLE eq mpv-bili-player",
        ])
        .output();
}

/// 检测 SVP/RIFE 所需的外部补帧依赖
pub fn check_dependencies(data_dir: &std::path::Path) -> crate::bili::models::DependencyStatus {
    use crate::bili::models::DependencyStatus;
    let mut candidates: Vec<std::path::PathBuf> = vec![
        std::path::PathBuf::from(r"C:\Program Files\VapourSynth\vapoursynth64\plugins"),
        std::path::PathBuf::from(r"C:\Program Files\VapourSynth\vapoursynth64\coreplugins"),
        data_dir.join("vapoursynth").join("plugins"),
    ];
    if let Some(extra) = std::env::var_os("VAPOURSYNTH_PLUGIN_PATH") {
        candidates.push(std::path::PathBuf::from(extra));
    }
    let exists_in = |name: &str| -> bool {
        candidates.iter().any(|dir| dir.join(name).exists())
    };
    let vapoursynth = candidates.iter().any(|d| d.exists())
        || std::path::PathBuf::from(r"C:\Program Files\VapourSynth").exists();
    let svpflow = exists_in("svpflow1.dll") || exists_in("svpflow2.dll");
    let rife = exists_in("vs_rife.dll")
        || exists_in("librife.dll")
        || exists_in("rife-ncnn.dll");
    DependencyStatus {
        vapoursynth,
        svpflow,
        rife,
        message: String::new(),
    }
}
