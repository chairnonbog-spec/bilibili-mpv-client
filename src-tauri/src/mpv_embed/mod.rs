// ==================================================================
// libmpv 内嵌版：LoadLibrary(mpv.exe) → GetProcAddress(mpv_create...)
//  mpv 渲染输出到我们 CreateWindowEx 创建的 child HWND（wid 属性）
//  事件循环 mpv_wait_event → emit 到前端
// ==================================================================

use crate::error::{AppError, AppResult};
use std::ffi::CString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

// ====================== Win32 extern ======================

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(lpLibFileName: *const u16) -> isize;
    fn GetProcAddress(hModule: isize, lpProcName: *const u8) -> isize;
    fn FreeLibrary(hModule: isize) -> i32;
    fn SetDllDirectoryW(lpPathName: *const u16) -> i32;
    fn GetModuleHandleExW(dwFlags: u32, lpModuleName: *const u16, phModule: *mut isize) -> i32;
    fn CreateWindowExW(
        dwExStyle: u32, lpClassName: *const u16, lpWindowName: *const u16,
        dwStyle: u32, X: i32, Y: i32, nWidth: i32, nHeight: i32,
        hWndParent: isize, hMenu: isize, hInstance: isize, lpParam: isize,
    ) -> isize;
    fn DestroyWindow(hWnd: isize) -> i32;
    fn SetParent(hWndChild: isize, hWndNewParent: isize) -> isize;
    fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
    fn RegisterClassExW(lpWndClassEx: *const WNDCLASSEXW) -> u16;
    fn FindWindowW(lpClass: *const u16, lpWindow: *const u16) -> isize;
    fn FindWindowExW(hWndParent: isize, hWndChildAfter: isize, lpszClass: *const u16, lpszWindow: *const u16) -> isize;
    fn GetWindowLongPtrW(hWnd: isize, nIndex: i32) -> isize;
    fn SetWindowLongPtrW(hWnd: isize, nIndex: i32, dwNewLong: isize) -> isize;
    fn CallWindowProcW(lpPrevWndFunc: isize, hWnd: isize, msg: u32, wParam: isize, lParam: isize) -> isize;
    fn MonitorFromWindow(hwnd: isize, dwFlags: u32) -> isize;
    fn GetMonitorInfoW(hMonitor: isize, lpmi: *mut MONITORINFO) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MONITORINFO {
    cb_size: u32,
    rc_monitor: RECT,
    rc_work: RECT,
    dw_flags: u32,
}

#[link(name = "user32")]
extern "system" {
    fn SetWindowPos(hWnd: isize, hWndInsertAfter: isize, X: i32, Y: i32, cx: i32, cy: i32, uFlags: u32) -> i32;
    fn DefWindowProcW(hwnd: isize, msg: u32, wparam: isize, lparam: isize) -> isize;
    fn GetDpiForWindow(hwnd: isize) -> u32;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct WNDCLASSEXW {
    cb_size: u32, style: u32, lpfn_wnd_proc: isize, cb_clk_extra: i32, cb_wnd_extra: i32,
    h_instance: isize, h_icon: isize, h_cursor: isize, hbr_background: isize,
    lpsz_menu_name: *const u16, lpsz_class_name: *const u16, h_icon_sm: isize,
}

const WS_CHILD: u32 = 0x4000_0000;
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
const SW_HIDE: i32 = 0;
const HWND_TOP: isize = 0;
const SWP_SHOWWINDOW: u32 = 0x0040;
const SWP_NOACTIVATE: u32 = 0x0010;
const GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS: u32 = 0x0000_0004;

// ====================== mpv 类型封装（解决 Send 问题）======================

type MpvCtx = *mut std::ffi::c_void;

/// 给裸指针加 Send wrapper（spawn std thread 用）
struct MpvCtxSend(Arc<Mutex<MpvCtx>>);
unsafe impl Send for MpvCtxSend {}
impl MpvCtxSend {
    fn new(inner: Arc<Mutex<MpvCtx>>) -> Self { Self(inner) }
    fn lock(&self) -> std::sync::MutexGuard<'_, MpvCtx> { self.0.lock().unwrap() }
}

/// 函数指针表（runtime GetProcAddress）
#[derive(Copy, Clone)]
struct MpvFns {
    create: isize, init: isize, destroy: isize,
    set_opt_str: isize, set_prop_str: isize,
    get_prop_str: isize,
    cmd_argv: isize,
    obs_prop: isize,
    wait_evt: isize, free: isize,
}
unsafe impl Send for MpvFns {}

// ====================== 控制器 ======================

pub struct MpvEmbedController {
    app: AppHandle,
    mpv_path: PathBuf,
    dll_module: Mutex<isize>,
    ctx: Arc<Mutex<MpvCtx>>,
    fns: Mutex<Option<MpvFns>>,
    child_hwnd: Arc<Mutex<Option<isize>>>,
    mpv_hwnd: Mutex<isize>,
    tauri_hwnd: Mutex<isize>,
    initialized: Mutex<bool>,
    init_lock: Mutex<()>,
    load_lock: tokio::sync::Mutex<()>,
    file_seq: Arc<tokio::sync::watch::Sender<u64>>,
    error_seq: Arc<tokio::sync::watch::Sender<(u64, i32)>>,
    mode: Mutex<String>, // "inline" | "pip" | "fullscreen"
    saved_rect: Mutex<(i32, i32, i32, i32)>,
    hidden: std::sync::atomic::AtomicBool,
    danmaku_visible: Mutex<bool>,
    danmaku_sid: Mutex<Option<i64>>,
    cc_sid: Mutex<Option<i64>>,
    interp_mode: Mutex<crate::bili::models::InterpMode>,
    quality_enhancer: Mutex<crate::bili::models::QualityEnhancer>,
    ass_path: Mutex<PathBuf>,
    vs_dir: PathBuf,
    shaders_dir: PathBuf,
    screenshots_dir: PathBuf,
}
unsafe impl Send for MpvEmbedController {}
unsafe impl Sync for MpvEmbedController {}

unsafe fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
unsafe fn nullterm(s: &str) -> Vec<u8> {
    let mut v = Vec::with_capacity(s.len() + 1);
    v.extend_from_slice(s.as_bytes()); v.push(0); v
}
unsafe fn get_hinstance() -> isize {
    let mut h: isize = 0;
    GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, std::ptr::null(), &mut h);
    h
}
unsafe fn find_tauri_hwnd() -> isize {
    let t = wide("哔哩哔哩 MPV 客户端");
    FindWindowW(std::ptr::null(), t.as_ptr())
}
unsafe fn get_proc(hmodule: isize, name: &[u8]) -> AppResult<isize> {
    let mut buf = Vec::with_capacity(name.len() + 1);
    buf.extend_from_slice(name); buf.push(0);
    let addr = GetProcAddress(hmodule, buf.as_ptr());
    if addr == 0 {
        let sym = String::from_utf8_lossy(name).to_string();
        return Err(AppError::player(format!("GetProcAddress 失败：{sym}")));
    }
    Ok(addr)
}

// 视频窗口消息：PiP/全屏时双击还原为内嵌
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_KEYDOWN: u32 = 0x0100;
const VK_ESCAPE: isize = 0x1B;
const GWL_WNDPROC: i32 = -4;
static VIDEO_CTL: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static MPV_PREV_WNDPROC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

unsafe extern "system" fn render_wnd_proc(hwnd: isize, msg: u32, wp: isize, lp: isize) -> isize {
    if msg == WM_LBUTTONDBLCLK || (msg == WM_KEYDOWN && wp == VK_ESCAPE) {
        let ptr = VIDEO_CTL.load(std::sync::atomic::Ordering::SeqCst);
        if ptr != 0 {
            let ctl = &*(ptr as *const MpvEmbedController);
            if msg == WM_LBUTTONDBLCLK {
                let mode = ctl.mode.lock().unwrap().clone();
                if mode == "fullscreen" || mode == "pip" {
                    ctl.request_mode("inline");
                } else {
                    ctl.request_mode("fullscreen");
                }
                return 0;
            }
            let mode = ctl.mode.lock().unwrap().clone();
            if mode == "pip" || mode == "fullscreen" {
                ctl.request_mode("inline");
                return 0;
            }
        }
    }
    let prev = MPV_PREV_WNDPROC.load(std::sync::atomic::Ordering::SeqCst);
    if prev != 0 {
        CallWindowProcW(prev, hwnd, msg, wp, lp)
    } else {
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

impl MpvEmbedController {
    pub fn new(app: AppHandle, data_dir: PathBuf, mpv_path: PathBuf) -> Self {
        let tauri_hwnd = unsafe { find_tauri_hwnd() };
        let (file_seq, _) = tokio::sync::watch::channel(0u64);
        let (error_seq, _) = tokio::sync::watch::channel((0u64, 0i32));
        Self {
            app, mpv_path,
            dll_module: Mutex::new(0),
            ctx: Arc::new(Mutex::new(std::ptr::null_mut())),
            fns: Mutex::new(None),
            child_hwnd: Arc::new(Mutex::new(None)),
            mpv_hwnd: Mutex::new(0),
            tauri_hwnd: Mutex::new(tauri_hwnd),
            initialized: Mutex::new(false),
            init_lock: Mutex::new(()),
            load_lock: tokio::sync::Mutex::new(()),
            file_seq: Arc::new(file_seq),
            error_seq: Arc::new(error_seq),
            mode: Mutex::new("inline".to_string()),
            saved_rect: Mutex::new((0, 0, 0, 0)),
            hidden: std::sync::atomic::AtomicBool::new(false),
            danmaku_visible: Mutex::new(true),
            danmaku_sid: Mutex::new(None),
            cc_sid: Mutex::new(None),
            interp_mode: Mutex::new(Default::default()), // off
            quality_enhancer: Mutex::new(Default::default()), // off
            ass_path: Mutex::new(data_dir.join("danmaku.ass")),
            vs_dir: data_dir.join("vs"),
            shaders_dir: data_dir.join("shaders"),
            screenshots_dir: data_dir.join("screenshots"),
        }
    }

    /// 完整初始化
    pub async fn init(&self) -> AppResult<()> {
        if *self.initialized.lock().unwrap() { return Ok(()); }
        // 串行化并发初始化（后台预热 + player_load 可能同时到达）
        let _guard = self.init_lock.lock().unwrap();
        if *self.initialized.lock().unwrap() { return Ok(()); }

        // 0) 先把 DLL 所在目录设进搜索路径（libmpv-2.dll 依赖 avcodec 等）
        if let Some(parent) = self.mpv_path.parent() {
            let dir_w = unsafe { wide(parent.to_string_lossy().as_ref()) };
            unsafe { SetDllDirectoryW(dir_w.as_ptr()); }
            println!("[mpv_embed] DLL 搜索目录 = {}", parent.display());
        }

        // 1) LoadLibrary libmpv-2.dll
        let path_w = unsafe { wide(self.mpv_path.to_string_lossy().as_ref()) };
        let hmod = unsafe { LoadLibraryW(path_w.as_ptr()) };
        if hmod == 0 {
            return Err(AppError::player(format!(
                "LoadLibrary 失败：{}（请确认 libmpv-2.dll 及其依赖已就位）", self.mpv_path.display()
            )));
        }
        println!("[mpv_embed] ✅ LoadLibrary → 0x{:X}", hmod);
        *self.dll_module.lock().unwrap() = hmod;

        // 2) GetProcAddress
        let fns = MpvFns {
            create:      unsafe { get_proc(hmod, b"mpv_create")? },
            init:        unsafe { get_proc(hmod, b"mpv_initialize")? },
            destroy:     unsafe { get_proc(hmod, b"mpv_destroy")? },
            set_opt_str: unsafe { get_proc(hmod, b"mpv_set_option_string")? },
            set_prop_str:unsafe { get_proc(hmod, b"mpv_set_property_string")? },
            get_prop_str:unsafe { get_proc(hmod, b"mpv_get_property_string")? },
            cmd_argv:    unsafe { get_proc(hmod, b"mpv_command")? },
            obs_prop:    unsafe { get_proc(hmod, b"mpv_observe_property")? },
            wait_evt:    unsafe { get_proc(hmod, b"mpv_wait_event")? },
            free:        unsafe { get_proc(hmod, b"mpv_free")? },
        };
        println!("[mpv_embed] ✅ {} 个 mpv API 全部解析成功", 7);

        // 3) 渲染子窗口（setup 主线程已预创建；此处直接复用）
        let child = self.create_render_child()?;
        println!("[mpv_embed] ✅ 渲染目标 child HWND=0x{:X}", child);

        // 4) mpv_create + 选项 + mpv_initialize
        println!("[mpv_embed] fns.create = 0x{:X}", fns.create);
        println!("[mpv_embed] → mpv_create...");
        let ctx: MpvCtx = unsafe {
            let create: unsafe extern "system" fn() -> isize = std::mem::transmute(fns.create);
            create() as MpvCtx
        };
        println!("[mpv_embed] → mpv_create = 0x{:X}", ctx as isize);
        if ctx.is_null() { return Err(AppError::player("mpv_create 返回 NULL")); }

        // wid = Tauri 主窗口 HWND，mpv 直接渲染到主窗口里
        let wid_str = child.to_string();
        println!("[mpv_embed] → set_opt wid={}", wid_str);
        self.set_opt(ctx, fns.set_opt_str, "wid", &wid_str);
        // Windows 标准 VO = gpu + d3d11 context；direct3d11 不是有效 vo 名
        self.set_opt(ctx, fns.set_opt_str, "vo", "gpu");
        self.set_opt(ctx, fns.set_opt_str, "gpu-context", "d3d11");
        self.set_opt(ctx, fns.set_opt_str, "hwdec", "auto-safe");
        self.set_opt(ctx, fns.set_opt_str, "keep-open", "yes");
        self.set_opt(ctx, fns.set_opt_str, "referrer", "https://www.bilibili.com/");
        self.set_opt(ctx, fns.set_opt_str, "http-header-fields",
            "User-Agent: Mozilla/5.0,Referer: https://www.bilibili.com/");
        // 调试日志写文件，定位 vo 初始化
        let log_path = self.ass_path.lock().unwrap().parent()
            .unwrap_or(std::path::Path::new(".")).join("mpv-embed.log");
        self.set_opt(ctx, fns.set_opt_str, "log-file", &log_path.to_string_lossy());
        self.set_opt(ctx, fns.set_opt_str, "msg-level", "all=v");

        println!("[mpv_embed] → mpv_initialize...");
        unsafe {
            let f: unsafe extern "system" fn(MpvCtx) -> i32 = std::mem::transmute(fns.init);
            let r = f(ctx);
            println!("[mpv_embed] → mpv_initialize returned {}", r);
            if r < 0 { return Err(AppError::player(format!("mpv_initialize 失败：{}", r))); }
        }
        println!("[mpv_embed] ✅ mpv_initialize OK");

        *self.ctx.lock().unwrap() = ctx;
        *self.fns.lock().unwrap() = Some(fns);
        *self.initialized.lock().unwrap() = true;

        // 5) 观察属性 + 事件循环
        unsafe {
            let obs: unsafe extern "system" fn(MpvCtx, u64, *const u8, i32) -> i32 =
                std::mem::transmute(fns.obs_prop);
            for (name, fmt) in [
                ("time-pos", 5), ("pause", 3), ("duration", 5),
                ("eof-reached", 3), ("paused-for-cache", 3),
            ] {
                let n = nullterm(name);
                let _ = obs(ctx, 0, n.as_ptr(), fmt); // DOUBLE=5, FLAG=3
            }
        }
        let ctx_c = MpvCtxSend::new(Arc::clone(&self.ctx));
        let app_c = self.app.clone();
        let wait_addr = fns.wait_evt;
        let file_seq_c = Arc::clone(&self.file_seq);
        let error_seq_c = Arc::clone(&self.error_seq);
        std::thread::Builder::new()
            .name("mpv-event-loop".to_string())
            .spawn(move || unsafe {
                // mpv_event: event_id(i32), error(i32), reply_userdata(u64), data(*mut c_void)
                #[repr(C)]
                struct MpvEvent { event_id: i32, error: i32, reply: u64, data: *const std::ffi::c_void }
                // mpv_event_property: name(*const c_char), format(i32), data(*mut c_void)
                #[repr(C)]
                struct MpvEventProperty { name: *const u8, format: i32, data: *const std::ffi::c_void }
                let wait_fn: unsafe extern "system" fn(MpvCtx, f64) -> *const MpvEvent =
                    std::mem::transmute(wait_addr);
                loop {
                    let ctx = *ctx_c.lock();
                    if ctx.is_null() { break; }
                    let ev_ptr = wait_fn(ctx, 0.5);
                    if ev_ptr.is_null() { continue; }
                    let ev = &*ev_ptr;
                    let app = app_c.clone();
                    match ev.event_id {
                        1 => { let _ = app.emit("mpv://shutdown", ()); break; }
                        6 => { let _ = app.emit("mpv://start-file", ()); }
                        8 => {
                            // MPV_EVENT_FILE_LOADED：主文件加载完成，此时才能安全挂音轨
                            let seq = *file_seq_c.borrow() + 1;
                            file_seq_c.send_replace(seq);
                            let _ = app.emit("mpv://file-loaded", ());
                            // 此时 VO 已建窗；通过 AppHandle 在主线程挂接输入过程。
                            let app_for_input = app.clone();
                            let _ = app_for_input.run_on_main_thread(move || {
                                let ptr = VIDEO_CTL.load(std::sync::atomic::Ordering::SeqCst);
                                if ptr != 0 {
                                    let ctl = &*(ptr as *const MpvEmbedController);
                                    ctl.attach_input_wndproc();
                                }
                            });
                        }
                        7 => {
                            // mpv_event_end_file { reason, error, ... }；只读取前两个 i32
                            #[repr(C)]
                            #[derive(Clone, Copy)]
                            struct EndFileEvent { reason: i32, error: i32 }
                            let end = if ev.data.is_null() {
                                EndFileEvent { reason: -1, error: 0 }
                            } else {
                                *(ev.data as *const EndFileEvent)
                            };
                            if end.reason == 4 {
                                let seq = error_seq_c.borrow().0 + 1;
                                error_seq_c.send_replace((seq, end.error));
                            }
                            let _ = app.emit("mpv://end-file", serde_json::json!({
                                "reason": end.reason,
                                "error": end.error,
                            }));
                        }
                        17 => { let _ = app.emit("mpv://video-reconfig", ()); }
                        22 => {
                            // MPV_EVENT_PROPERTY_CHANGE
                            let p = &*(ev.data as *const MpvEventProperty);
                            if p.name.is_null() { continue; }
                            let name = std::ffi::CStr::from_ptr(p.name as *const i8).to_string_lossy().to_string();
                            // 属性被禁用/不可用时 data 为 NULL、format=NONE
                            if p.data.is_null() { continue; }
                            if name == "time-pos" && p.format == 5 {
                                let v = *(p.data as *const f64);
                                let _ = app.emit("player://time-pos", v);
                            } else if name == "pause" && p.format == 3 {
                                let v = *(p.data as *const i32) != 0;
                                let _ = app.emit("player://pause", v);
                            } else if name == "duration" && p.format == 5 {
                                let v = *(p.data as *const f64);
                                let _ = app.emit("player://duration", v);
                            } else if name == "eof-reached" && p.format == 3 {
                                let v = *(p.data as *const i32) != 0;
                                let _ = app.emit("player://eof", v);
                            } else if name == "paused-for-cache" && p.format == 3 {
                                let v = *(p.data as *const i32) != 0;
                                let _ = app.emit("player://buffering", v);
                            }
                        }
                        _ => {}
                    }
                }
                println!("[mpv_embed] 事件线程退出");
            })
            .ok();

        Ok(())
    }

    // ===== helpers =====

    /// 在主线程（setup）预创建渲染窗口。必须在 mpv_initialize 之前、主线程执行，
    /// 否则从 tokio 线程 CreateWindowEx 会与 mpv 的消息处理死锁。
    pub fn precreate_child(&self) -> AppResult<isize> {
        VIDEO_CTL.store(self as *const Self as isize, std::sync::atomic::Ordering::SeqCst);
        if let Some(h) = *self.child_hwnd.lock().unwrap() {
            if h != 0 { return Ok(h); }
        }
        let parent = {
            let mut guard = self.tauri_hwnd.lock().unwrap();
            if *guard == 0 {
                *guard = unsafe { find_tauri_hwnd() };
            }
            *guard
        };
        if parent == 0 {
            return Err(AppError::player("找不到 Tauri 主窗口 HWND"));
        }
        let class = unsafe { wide("BiliMpvRenderHost") };
        let title = unsafe { wide("BiliMpvRenderChild") };
        let hinstance = unsafe { get_hinstance() };
        unsafe {
            let wc = WNDCLASSEXW {
                cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0x0008, // CS_DBLCLKS
                lpfn_wnd_proc: render_wnd_proc as *const () as isize,
                h_instance: hinstance,
                hbr_background: 0,
                lpsz_class_name: class.as_ptr(),
                ..Default::default()
            };
            RegisterClassExW(&wc);
        }
        let hwnd = unsafe {
            CreateWindowExW(
                0, class.as_ptr(), title.as_ptr(),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0, 0, 16, 16, parent, 0, hinstance, 0,
            )
        };
        if hwnd == 0 {
            return Err(AppError::player("CreateWindowExW 失败"));
        }
        *self.child_hwnd.lock().unwrap() = Some(hwnd);
        println!("[mpv_embed] ✅ 预创建渲染子窗口 HWND=0x{:X} (parent=0x{:X})", hwnd, parent);
        Ok(hwnd)
    }

    fn create_render_child(&self) -> AppResult<isize> {
        self.precreate_child()
    }

    /// mpv 在 wid 模式下会在外层 host 内再创建类名为 "mpv" 的实际渲染窗口。
    /// 双击/ESC 必须挂到这个窗口，外层 host 收不到键盘与鼠标消息。
    fn attach_input_wndproc(&self) {
        let host = match *self.child_hwnd.lock().unwrap() {
            Some(h) if h != 0 => h,
            _ => return,
        };
        let class = unsafe { wide("mpv") };
        // mpv_initialize 会等待 VO 建窗；找不到时短暂重试，避免时序竞争。
        let mut render = 0;
        for _ in 0..20 {
            render = unsafe { FindWindowExW(host, 0, class.as_ptr(), std::ptr::null()) };
            if render != 0 { break; }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if render == 0 {
            println!("[mpv_embed] ⚠️ 未找到 mpv 实际渲染窗口，ESC/双击还原不可用");
            return;
        }
        // 关键防护：mpv 在 keep-open=yes 下可能复用同一个 render HWND。
        // 如果 GWL_WNDPROC 已经是 render_wnd_proc，说明之前 hide 没把它还原，
        // 再 SetWindowLongPtrW 一次会把 prev 读成我们自己的 proc，
        // 导致 CallWindowProcW 无限递归 → 栈溢出 (0xc000041d)。
        let hooked = unsafe {
            GetWindowLongPtrW(render, GWL_WNDPROC) == render_wnd_proc as *const () as isize
        };
        if hooked {
            // 已 hook 过，不需要重复 hook（之前 hide 已还原 WNDPROC 但 mpv_hwnd 没清空）
            // 直接确认 mpv_hwnd 指向正确的 render 就行
            let mut m = self.mpv_hwnd.lock().unwrap();
            if *m == 0 || *m != render { *m = render; }
            return;
        }
        // WNDPROC 不是我们的 → 要么是原始 mpv proc，要么是 hide_child 还原的 prev
        // 不管哪种情况都需要重新 hook
        let prev = unsafe {
            SetWindowLongPtrW(render, GWL_WNDPROC, render_wnd_proc as *const () as isize)
        };
        if prev != 0 {
            MPV_PREV_WNDPROC.store(prev, std::sync::atomic::Ordering::SeqCst);
            *self.mpv_hwnd.lock().unwrap() = render;
            println!("[mpv_embed] ✅ 已挂接渲染窗口输入 HWND=0x{render:X}");
        } else {
            println!("[mpv_embed] ⚠️ 渲染窗口子类化失败 HWND=0x{render:X}");
        }
    }

    /// 原生窗口过程在 mpv 的 UI 线程中执行，不能在那里直接 SetParent。
    /// 把切换投递到 Tauri 主线程执行。
    fn request_mode(&self, mode: &'static str) {
        let app = self.app.clone();
        let schedule = app.run_on_main_thread(move || {
            // 全局指针在应用退出前有效；此处只处理仍存在的控制器。
            let ptr = VIDEO_CTL.load(std::sync::atomic::Ordering::SeqCst);
            if ptr != 0 {
                let ctl = unsafe { &*(ptr as *const MpvEmbedController) };
                match mode {
                    "fullscreen" => ctl.enter_fullscreen(),
                    _ => ctl.exit_to_inline(),
                }
            }
        });
        if let Err(e) = schedule {
            println!("[mpv_embed] ⚠️ 主线程切换投递失败：{e}");
        }
    }

    fn set_opt(&self, ctx: MpvCtx, fn_ptr: isize, name: &str, val: &str) {
        unsafe {
            let f: unsafe extern "system" fn(MpvCtx, *const u8, *const u8) -> i32 =
                std::mem::transmute(fn_ptr);
            let n = nullterm(name); let v = nullterm(val);
            let r = f(ctx, n.as_ptr(), v.as_ptr());
            if r < 0 { println!("[mpv_embed] ⚠️ opt({name}) fail={r}"); }
        }
    }

    // ===== 对外 API =====

    pub async fn load(&self, video_url: &str, audio_url: &str, ass_text: &str) -> AppResult<()> {
        self.init().await?;
        // 串行化 load：避免快速切集/切清晰度时多个等待者错位
        let _load_guard = self.load_lock.lock().await;
        println!("[mpv_embed] 🎬 load: video={}... audio={}... ass={}字符",
            &video_url.chars().take(80).collect::<String>(),
            &audio_url.chars().take(80).collect::<String>(),
            ass_text.len());
        let ass_path = self.ass_path.lock().unwrap().clone();
        if !ass_text.is_empty() { tokio::fs::write(&ass_path, ass_text).await.ok(); }
        // 记录本次 loadfile 前的序号，用于等待对应的 FILE_LOADED
        let mut rx = self.file_seq.subscribe();
        let before = *rx.borrow();
        let mut err_rx = self.error_seq.subscribe();
        let err_before = err_rx.borrow().0;
        self.cmd(&["loadfile", video_url, "replace"])?;
        // replace 后旧轨道 ID 全部失效；CC 由前端在 load 返回后按当前选择重新加载。
        *self.danmaku_sid.lock().unwrap() = None;
        *self.cc_sid.lock().unwrap() = None;
        println!("[mpv_embed] ✅ loadfile 命令已发送，等待 FILE_LOADED...");

        // 等主视频加载完成（最多 15s），再挂音轨/字幕。
        // 立即 audio-add 会被随后的 replace 加载清掉（之前无声的根因）。
        let wait = async {
            loop {
                if *rx.borrow() > before { return Ok(true); }
                let (seq, code) = *err_rx.borrow();
                if seq > err_before { return Err(code); }
                tokio::select! {
                    changed = rx.changed() => {
                        if changed.is_err() { return Ok(false); }
                    }
                    changed = err_rx.changed() => {
                        if changed.is_err() { return Ok(false); }
                    }
                }
            }
        };
        let loaded = match tokio::time::timeout(std::time::Duration::from_secs(15), wait).await {
            Ok(Ok(v)) => v,
            Ok(Err(code)) => {
                return Err(AppError::player(format!(
                    "mpv 打开视频失败（错误码 {code}），可能是链接过期或需要登录"
                )));
            }
            Err(_) => false,
        };
        println!("[mpv_embed] FILE_LOADED={loaded}");

        // 强制清 pending pause：hide_child 会 set_pause(true)，如果事件循环有排队，
        // 它可能在 loadfile replace 之后才被处理，把新视频又暂停。
        // 这里 FILE_LOADED 后立刻 set_pause(false) 兜底。
        self.set_pause(false);

        if !audio_url.is_empty() {
            match self.cmd(&["audio-add", audio_url, "select"]) {
                Ok(_) => println!("[mpv_embed] 🔊 audio-add 已发送"),
                Err(e) => println!("[mpv_embed] ⚠️ audio-add 失败：{e}"),
            }
        }
        if !ass_text.is_empty() && ass_path.exists() {
            match self.add_subtitle_track(&ass_path.to_string_lossy(), "BiliDanmaku") {
                Ok(sid) => {
                    *self.danmaku_sid.lock().unwrap() = Some(sid);
                    let _ = self.set_prop("sid", &sid.to_string());
                    let visible = *self.danmaku_visible.lock().unwrap();
                    let _ = self.set_prop("sub-visibility", if visible { "yes" } else { "no" });
                    println!("[mpv_embed] 💬 弹幕轨 sid={sid}");
                }
                Err(e) => println!("[mpv_embed] ⚠️ 弹幕轨加载失败：{e}"),
            }
        }
        self.dump_status_after(5);
        Ok(())
    }

    /// 播放状态诊断（独立方法，避免 load 里堆日志）
    pub fn dump_status_after(&self, secs: u64) {
        let ctx = *self.ctx.lock().unwrap();
        let fns = *self.fns.lock().unwrap();
        if let Some(fns) = fns {
            let ctx = ctx as isize;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(secs));
                let ctx = ctx as MpvCtx;
                unsafe {
                    let get: unsafe extern "system" fn(MpvCtx, *const u8) -> *const std::ffi::c_void =
                        std::mem::transmute(fns.get_prop_str);
                    let free: unsafe extern "system" fn(*mut std::ffi::c_void) =
                        std::mem::transmute(fns.free);
                    for name in ["pause", "duration", "time-pos", "aid", "audio", "ao"] {
                        let n = nullterm(name);
                        let v = get(ctx, n.as_ptr());
                        if !v.is_null() {
                            let s = std::ffi::CStr::from_ptr(v as *const i8).to_string_lossy();
                            println!("[mpv_embed] 📊 {name} = {s}");
                            free(v as *mut std::ffi::c_void);
                        } else {
                            println!("[mpv_embed] 📊 {name} = (null)");
                        }
                    }
                }
            });
        }
    }

    pub fn cmd(&self, args: &[&str]) -> AppResult<()> {
        let ctx = *self.ctx.lock().unwrap();
        let fns = self.fns.lock().unwrap();
        let fns = fns.ok_or_else(|| AppError::player("mpv 未初始化"))?;
        if ctx.is_null() { return Err(AppError::player("mpv ctx null")); }
        let joined = args.join(" ");
        let cargs: Vec<CString> = args
            .iter()
            .map(|a| CString::new(a.as_bytes()).map_err(|_| {
                AppError::player(format!("命令参数包含 NUL：{a}"))
            }))
            .collect::<AppResult<Vec<_>>>()?;
        let mut argv: Vec<*const i8> = cargs.iter().map(|s| s.as_ptr()).collect();
        argv.push(std::ptr::null());
        unsafe {
            let f: unsafe extern "system" fn(MpvCtx, *const *const i8) -> i32 =
                std::mem::transmute(fns.cmd_argv);
            let r = f(ctx, argv.as_ptr());
            if r < 0 {
                return Err(AppError::player(format!(
                    "mpv_command 失败 code={r} args={joined}"
                )));
            }
        }
        Ok(())
    }

    /// 读取字符串属性；属性不存在/无值时返回 None。
    pub fn get_prop_string(&self, name: &str) -> AppResult<Option<String>> {
        let ctx = *self.ctx.lock().unwrap();
        let fns = self.fns.lock().unwrap();
        let fns = fns.ok_or_else(|| AppError::player("mpv 未初始化"))?;
        if ctx.is_null() { return Ok(None); }
        unsafe {
            let get: unsafe extern "system" fn(MpvCtx, *const u8) -> *const std::ffi::c_void =
                std::mem::transmute(fns.get_prop_str);
            let free: unsafe extern "system" fn(*mut std::ffi::c_void) =
                std::mem::transmute(fns.free);
            let n = nullterm(name);
            let value = get(ctx, n.as_ptr());
            if value.is_null() { return Ok(None); }
            let text = std::ffi::CStr::from_ptr(value as *const i8)
                .to_string_lossy()
                .to_string();
            free(value as *mut std::ffi::c_void);
            Ok(Some(text))
        }
    }

    pub fn set_prop(&self, name: &str, value: &str) -> AppResult<()> {
        let ctx = *self.ctx.lock().unwrap();
        let fns = self.fns.lock().unwrap();
        let fns = fns.ok_or_else(|| AppError::player("mpv 未初始化"))?;
        if ctx.is_null() { return Err(AppError::player("mpv ctx null")); }
        unsafe {
            let f: unsafe extern "system" fn(MpvCtx, *const u8, *const u8) -> i32 =
                std::mem::transmute(fns.set_prop_str);
            let n = nullterm(name); let v = nullterm(value);
            let r = f(ctx, n.as_ptr(), v.as_ptr());
            if r < 0 { return Err(AppError::player(format!("set_property({name}={value}) 失败：{r}"))); }
        }
        Ok(())
    }

    pub fn set_pause(&self, pause: bool) { let _ = self.set_prop("pause", if pause { "yes" } else { "no" }); }
    pub fn seek(&self, secs: f64) { let _ = self.cmd(&["seek", &secs.to_string(), "absolute"]); }
    pub fn set_danmaku(&self, visible: bool) {
        *self.danmaku_visible.lock().unwrap() = visible;
        let _ = self.set_prop("sub-visibility", if visible { "yes" } else { "no" });
    }

    /// 仅替换弹幕轨，不重载视频/音轨，播放进度保持不变。
    pub fn set_danmaku_path(&self, path: String) {
        *self.ass_path.lock().unwrap() = PathBuf::from(path);
    }

    pub fn reload_danmaku(&self) -> AppResult<()> {
        let path = self.ass_path.lock().unwrap().clone();
        if !path.exists() { return Ok(()); }
        if let Some(old_sid) = self.danmaku_sid.lock().unwrap().take() {
            let _ = self.cmd(&["sub-remove", &old_sid.to_string()]);
        }
        let sid = self.add_subtitle_track(&path.to_string_lossy(), "BiliDanmaku")?;
        *self.danmaku_sid.lock().unwrap() = Some(sid);
        self.set_prop("sid", &sid.to_string())?;
        let visible = *self.danmaku_visible.lock().unwrap();
        self.set_prop("sub-visibility", if visible { "yes" } else { "no" })?;
        Ok(())
    }
    pub fn is_initialized(&self) -> bool { *self.initialized.lock().unwrap() }
    pub fn set_volume(&self, v: i64) { let _ = self.set_prop("volume", &v.to_string()); }
    pub fn set_speed(&self, s: f64) { let _ = self.set_prop("speed", &s.to_string()); }
    pub fn set_fullscreen(&self, on: bool) {
        if on { self.enter_fullscreen(); } else { self.exit_to_inline(); }
    }

    const GWL_STYLE: i32 = -16;
    const WS_POPUP_STYLE: isize = 0x8000_0000;
    const WS_CHILD_STYLE: isize = 0x4000_0000;
    const WS_VISIBLE_STYLE: isize = 0x1000_0000;
    const WS_CLIP_STYLE: isize = 0x0200_0000 | 0x0400_0000;

    /// 把视频 HWND 从主窗口 child 改为独立顶层窗口（保留 mpv wid，无需重建 ctx）
    fn detach_topmost(&self, x: i32, y: i32, w: i32, h: i32, topmost: bool) {
        let hwnd = match *self.child_hwnd.lock().unwrap() { Some(h) if h != 0 => h, _ => return };
        let render = *self.mpv_hwnd.lock().unwrap();
        unsafe {
            // 1) host → 顶层 POPUP
            let style = GetWindowLongPtrW(hwnd, Self::GWL_STYLE);
            let new_style = (style & !(Self::WS_CHILD_STYLE | Self::WS_POPUP_STYLE))
                | Self::WS_POPUP_STYLE | Self::WS_VISIBLE_STYLE | Self::WS_CLIP_STYLE;
            SetWindowLongPtrW(hwnd, Self::GWL_STYLE, new_style);
            SetParent(hwnd, 0);
            let after = if topmost { -1isize } else { 0isize }; // HWND_TOPMOST / HWND_TOP
            SetWindowPos(hwnd, after, x, y, w, h, SWP_SHOWWINDOW);
            // 2) render → 保持 WS_CHILD 相对于 host（POPUP 父窗口也可以有 WS_CHILD 子窗口），
            //    铺满整个 host。
            if render != 0 {
                let rs = GetWindowLongPtrW(render, Self::GWL_STYLE);
                let fixed_rs = (rs & !Self::WS_POPUP_STYLE)
                    | Self::WS_CHILD_STYLE | Self::WS_VISIBLE_STYLE;
                SetWindowLongPtrW(render, Self::GWL_STYLE, fixed_rs);
                SetParent(render, hwnd); // 确保 reparent
                SetWindowPos(render, 0, 0, 0, w, h, SWP_SHOWWINDOW | SWP_NOACTIVATE);
            }
        }
    }

    fn attach_child(&self) {
        let hwnd = match *self.child_hwnd.lock().unwrap() { Some(h) if h != 0 => h, _ => return };
        let parent = *self.tauri_hwnd.lock().unwrap();
        let render = *self.mpv_hwnd.lock().unwrap();
        unsafe {
            // 1) host → 回到 Tauri 的 WS_CHILD
            let style = GetWindowLongPtrW(hwnd, Self::GWL_STYLE);
            let new_style = (style & !(Self::WS_CHILD_STYLE | Self::WS_POPUP_STYLE))
                | Self::WS_CHILD_STYLE | Self::WS_VISIBLE_STYLE | Self::WS_CLIP_STYLE;
            SetWindowLongPtrW(hwnd, Self::GWL_STYLE, new_style);
            SetParent(hwnd, parent);
            // 2) render → 确保也是 host 的 WS_CHILD 子窗口 + SHOW，
            //    否则 PiP 切回后 render 可能处于 hidden / orphan 状态 → 画面卡死。
            if render != 0 {
                let rs = GetWindowLongPtrW(render, Self::GWL_STYLE);
                let fixed_rs = (rs & !Self::WS_POPUP_STYLE)
                    | Self::WS_CHILD_STYLE | Self::WS_VISIBLE_STYLE;
                SetWindowLongPtrW(render, Self::GWL_STYLE, fixed_rs);
                SetParent(render, hwnd);
                ShowWindow(render, SW_HIDE); // 先 hide，等 set_child_rect 再按正确尺寸 SHOW + 铺满
            }
            // host 的 SHOW 也交给 set_child_rect（避免 hide_child 刚 hide 完又被拉出来）。
            SetWindowPos(hwnd, 0, 0, 0, 16, 16,
                0x0001 /*SWP_NOSIZE*/ | 0x0002 /*SWP_NOMOVE*/ | SWP_NOACTIVATE);
        }
    }

    fn emit_mode(&self, mode: &str) {
        let _ = self.app.emit("player://window-mode", mode);
    }

    pub fn enter_fullscreen(&self) {
        let hwnd = match *self.child_hwnd.lock().unwrap() { Some(h) if h != 0 => h, _ => return };
        let mi = unsafe {
            let mut mi: MONITORINFO = Default::default();
            mi.cb_size = std::mem::size_of::<MONITORINFO>() as u32;
            let mon = MonitorFromWindow(hwnd, 2 /*MONITOR_DEFAULTTONEAREST*/);
            GetMonitorInfoW(mon, &mut mi);
            mi.rc_monitor
        };
        *self.mode.lock().unwrap() = "fullscreen".into();
        self.detach_topmost(mi.left, mi.top, mi.right - mi.left, mi.bottom - mi.top, true);
        self.emit_mode("fullscreen");
        println!("[mpv_embed] 全屏 {}x{}@({},{})", mi.right-mi.left, mi.bottom-mi.top, mi.left, mi.top);
    }

    pub fn exit_to_inline(&self) {
        let was = self.mode.lock().unwrap().clone();
        *self.mode.lock().unwrap() = "inline".into();
        self.attach_child();
        // 立即按保存的前端矩形复位（前端也会在 fullscreen 状态变化后重发）
        let (x, y, w, h) = *self.saved_rect.lock().unwrap();
        if w >= 4 && h >= 4 { self.set_child_rect(x, y, w, h); }
        if was != "inline" { self.emit_mode("inline"); }
    }

    /// PiP 开关：独立置顶小窗 / 还原内嵌
    pub fn toggle_pip(&self) {
        let mode = self.mode.lock().unwrap().clone();
        if mode == "pip" {
            self.exit_to_inline();
        } else {
            self.enter_pip();
        }
    }

    pub fn enter_pip(&self) {
        if *self.mode.lock().unwrap() == "pip" { return; }
        *self.mode.lock().unwrap() = "pip".into();
        let (w, h) = (320, 180);
        // 取主窗口所在显示器工作区右下角
        let parent = *self.tauri_hwnd.lock().unwrap();
        let mi = unsafe {
            let mut mi: MONITORINFO = Default::default();
            mi.cb_size = std::mem::size_of::<MONITORINFO>() as u32;
            let mon = MonitorFromWindow(parent, 2);
            GetMonitorInfoW(mon, &mut mi);
            mi.rc_work
        };
        let x = mi.right - w - 24;
        let y = mi.bottom - h - 24;
        self.detach_topmost(x, y, w, h, true);
        self.emit_mode("pip");
        println!("[mpv_embed] PiP @({x},{y}) {w}x{h}");
    }

    /// 读取当前字幕轨 ID（mpv 轨道列表里 sid 是整数；no 时为 None）
    fn track_count(&self) -> Option<i64> {
        self.get_prop_string("track-list/count")
            .ok()
            .flatten()
            .and_then(|v| v.parse::<i64>().ok())
    }

    fn track_prop(&self, index: i64, field: &str) -> Option<String> {
        self.get_prop_string(&format!("track-list/{index}/{field}"))
            .ok()
            .flatten()
    }

    fn find_subtitle_track(&self, path: &str, title: &str) -> Option<i64> {
        let count = self.track_count().unwrap_or(0);
        let target = std::path::Path::new(path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string());
        for i in 0..count {
            if self.track_prop(i, "type").as_deref() != Some("sub") { continue; }
            let Some(id) = self.track_prop(i, "id").and_then(|v| v.parse::<i64>().ok()) else {
                continue;
            };
            let track_title = self.track_prop(i, "title").unwrap_or_default();
            let filename = self.track_prop(i, "filename").unwrap_or_default();
            if track_title == title || filename == path || filename.ends_with(&target) {
                return Some(id);
            }
        }
        None
    }

    /// 添加字幕轨并返回 mpv 分配的轨道 ID。
    /// 使用 auto + 固定 title，避免新轨顶替弹幕主轨，也便于精确定位。
    fn add_subtitle_track(&self, path: &str, title: &str) -> AppResult<i64> {
        self.cmd(&["sub-add", path, "auto", title])?;
        // 命令同步执行，正常情况下返回时轨道已加入；最多等待 2s 完成探测。
        for _ in 0..40 {
            if let Some(id) = self.find_subtitle_track(path, title) {
                return Ok(id);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        Err(AppError::player("字幕轨已添加，但无法获取轨道 ID"))
    }

    /// 加载/切换 CC 字幕。path 为已下载的本地 SRT；空字符串表示关闭并移除。
    pub fn set_cc_subtitle(&self, path: &str, visible: bool) -> AppResult<()> {
        if path.is_empty() {
            if let Some(sid) = self.cc_sid.lock().unwrap().take() {
                let _ = self.cmd(&["sub-remove", &sid.to_string()]);
            }
            let _ = self.set_prop("secondary-sid", "no");
            return Ok(());
        }
        if let Some(old_sid) = self.cc_sid.lock().unwrap().take() {
            let _ = self.cmd(&["sub-remove", &old_sid.to_string()]);
        }
        let sid = self.add_subtitle_track(path, "BiliCC")?;
        *self.cc_sid.lock().unwrap() = Some(sid);
        self.set_prop("secondary-sid", &sid.to_string())?;
        self.set_prop("secondary-sub-pos", "100")?;
        self.set_prop("secondary-sub-visibility", if visible { "yes" } else { "no" })?;
        println!("[mpv_embed] 📝 CC 已挂到次轨 sid={sid}");
        Ok(())
    }

    pub fn set_cc_visible(&self, visible: bool) -> AppResult<()> {
        self.set_prop("secondary-sub-visibility", if visible { "yes" } else { "no" })
    }

    /// 兼容旧命令：直接作为 CC 字幕加载到次轨。
    pub fn load_subtitle(&self, path: &str) -> AppResult<()> {
        self.set_cc_subtitle(path, true)
    }

    /// 补帧模式。
    /// builtin 使用 mpv placebO GPU 内置 interpolation（零 CPU 开销，显卡直接算）；
    /// SVP/RIFE 使用 VapourSynth（需要用户自行安装环境和脚本）。
    pub fn set_interp(&self, mode: crate::bili::models::InterpMode, target_fps: i64) -> AppResult<()> {
        use crate::bili::models::InterpMode;
        *self.interp_mode.lock().unwrap() = mode;
        // 先清掉任何 vf 滤镜链（之前 minterpolate 留下的）
        let _ = self.cmd(&["vf", "remove", "@bili_interp"]);
        // 默认 video-sync=audio 是"音频主时钟"，开启补帧后改用 display-resample：
        // 让 mpv 按显示器刷新率自动插值，既对齐 VSYNC 又补帧。
        let _ = self.set_prop("video-sync", "audio");
        match mode {
            InterpMode::Off => {
                let _ = self.set_prop("interpolation", "no");
                let _ = self.set_prop("video-sync", "audio");
                println!("[mpv_embed] 补帧已关闭");
                Ok(())
            }
            InterpMode::Builtin => {
                let fps = if target_fps > 0 { target_fps } else { 0 }; // 0 = 跟随显示器
                // 关键：interpolation 是 mpv placebO（GPU shader）做的帧间插值，
                // 完全在 GPU 上跑，对 RTX 4050 零 CPU 开销。
                // mpv 0.38+ 属性名：interpolation + interpolation-method
                // mpv 0.37- 旧属性名：gpu-interpolation-method
                self.set_prop("interpolation", "yes")?;
                // 先尝试新名，不行就旧名（兼容不同 mpv 版本）
                let method = self.set_prop("interpolation-method", "spline")
                    .or_else(|_| self.set_prop("gpu-interpolation-method", "spline"));
                if let Err(e) = method {
                    println!("[mpv_embed] ⚠️ interpolation-method 设置失败（可能 VO 不支持）: {e}");
                }
                self.set_prop("video-sync", "display-resample")?;
                let _ = self.set_prop("frame-drop", "vo");
                if fps > 0 {
                    println!("[mpv_embed] ✅ GPU 补帧已开启（目标 {fps}fps）");
                } else {
                    println!("[mpv_embed] ✅ GPU 补帧已开启（跟随显示器 VSYNC）");
                }
                Ok(())
            }
            InterpMode::Svp | InterpMode::Rife => {
                let script = self.vs_dir.join(if mode == InterpMode::Svp {
                    "svp.vpy"
                } else {
                    "rife.vpy"
                });
                if !script.exists() {
                    return Err(AppError::player(format!(
                        "补帧脚本不存在：{}，请先在设置中安装依赖", script.display()
                    )));
                }
                let filter = format!(
                    "@bili_interp:vapoursynth={}",
                    script.to_string_lossy()
                );
                self.cmd(&["vf", "add", &filter])
            }
        }
    }

    /// 画质增强模式。全部走 mpv placebO glsl-shaders（GPU 原生，零 CPU 开销）。
    /// 内置锐化不需要文件；AI 超分 shader 文件会在首次启用时自动下载。
    pub async fn set_quality_enhancer(
        &self,
        mode: crate::bili::models::QualityEnhancer,
    ) -> AppResult<()> {
        use crate::bili::models::QualityEnhancer;
        *self.quality_enhancer.lock().unwrap() = mode;

        // 先清掉所有 glsl-shaders
        let _ = self.set_prop("glsl-shaders", "");

        match mode {
            QualityEnhancer::Off => {
                // 关闭超分辨率
                let _ = self.set_prop("scale", "bilinear");
                let _ = self.set_prop("scale-antiring", "no");
                println!("[mpv_embed] 画质增强已关闭");
            }
            QualityEnhancer::Sharpen => {
                // placebO 内置锐化参数，无外部文件
                self.set_prop("scale", "spline36")?;
                self.set_prop("scale-antiring", "yes")?;
                self.set_prop("unsharp", "0:0:0.3:0.3:0.7:0.5")?;
                println!("[mpv_embed] ✅ 内置锐化已开启");
            }
            shader_mode @ (QualityEnhancer::RealEsrgan | QualityEnhancer::Fsrcnnx | QualityEnhancer::Anime4k) => {
                let shader_name = match shader_mode {
                    QualityEnhancer::RealEsrgan => "realesrgan-x4plus-anime.glsl",
                    QualityEnhancer::Fsrcnnx => "FSRCNNX_x2_8-LR.glsl",
                    QualityEnhancer::Anime4k => "Anime4K_3.0.glsl",
                    _ => unreachable!(),
                };
                let shader_path = self.shaders_dir.join(shader_name);
                if !shader_path.exists() {
                    // 异步下载 shader
                    println!("[mpv_embed] ⏳ shader 不存在，正在下载 {shader_name}...");
                    if let Err(e) = self.download_shader(shader_name).await {
                        println!("[mpv_embed] ⚠️ shader 下载失败：{e}");
                        return Err(AppError::player(format!(
                            "shader 下载失败：{e}（请检查网络，或手动放到 {}）",
                            shader_path.display()
                        )));
                    }
                }
                // 设置 shader + 2× 超分辨率（匹配 Real-ESRGAN x4 / FSRCNNX x2）
                let shader_str = shader_path.to_string_lossy().to_string();
                self.set_prop("glsl-shaders", &shader_str)?;
                self.set_prop("scale", "bilinear")?;
                println!("[mpv_embed] ✅ 画质增强已开启：{shader_name}");
            }
        }
        Ok(())
    }

    /// 从 mpv shader pack GitHub 下载 shader 文件到 shaders_dir。
    /// 来源：https://github.com/Artifex-oss/mpv-shaders （社区维护的 Real-ESRGAN / FSRCNNX / Anime4K）
    async fn download_shader(&self, name: &str) -> AppResult<()> {
        use tokio::io::AsyncWriteExt;
        let map: &[(&str, &str)] = &[
            ("realesrgan-x4plus-anime.glsl", "https://raw.githubusercontent.com/Artifex-oss/mpv-shaders/master/shaders/realesrgan-x4plus-anime.glsl"),
            ("FSRCNNX_x2_8-LR.glsl",        "https://raw.githubusercontent.com/Artifex-oss/mpv-shaders/master/shaders/FSRCNNX_x2_8-LR.glsl"),
            ("Anime4K_3.0.glsl",             "https://raw.githubusercontent.com/Artifex-oss/mpv-shaders/master/shaders/Anime4K_3.0.glsl"),
        ];
        let url = map.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, u)| *u)
            .ok_or_else(|| AppError::player(format!("未知 shader: {name}")))?;

        std::fs::create_dir_all(&self.shaders_dir).ok();
        let dest = self.shaders_dir.join(name);

        // 用 reqwest 下载（tauri 已自带，见 Cargo.toml）
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .user_agent("bilibili-mpv-client-shader-downloader")
            .build()
            .map_err(|e| AppError::player(format!("HTTP client init: {e}")))?;
        let resp = client.get(url).send().await
            .map_err(|e| AppError::player(format!("下载失败: {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::player(format!(
                "下载失败 HTTP {}: {}", resp.status(), url
            )));
        }
        let bytes = resp.bytes().await
            .map_err(|e| AppError::player(format!("读取响应失败: {e}")))?;
        let mut f = tokio::fs::File::create(&dest).await
            .map_err(|e| AppError::player(format!("创建文件失败: {e}")))?;
        f.write_all(&bytes).await
            .map_err(|e| AppError::player(format!("写入文件失败: {e}")))?;
        println!("[mpv_embed] ✅ shader 下载完成（{} bytes）→ {}", bytes.len(), dest.display());
        Ok(())
    }

    /// 前端 ResizeObserver 驱动 child HWND 位置（入参为 WebView CSS 像素）
    pub fn set_child_rect(&self, x: i32, y: i32, w: i32, h: i32) {
        // 前端用远离屏幕的坐标表示隐藏；不要覆盖最后一次有效内嵌矩形。
        if x <= -30000 || y <= -30000 {
            self.hide_child();
            return;
        }
        if w < 4 || h < 4 { return; }
        // 收到有效坐标 → 说明进入了播放器页面，解除 hidden gate
        self.hidden.store(false, std::sync::atomic::Ordering::SeqCst);
        *self.saved_rect.lock().unwrap() = (x, y, w, h);
        // PiP/全屏时忽略前端的内嵌矩形更新，避免把窗口拉回页面
        if *self.mode.lock().unwrap() != "inline" { return; }
        if let Some(hwnd) = *self.child_hwnd.lock().unwrap() {
            unsafe {
                // CSS 像素 → 物理像素（高 DPI 屏 125%/150% 必须换算）
                let dpi = GetDpiForWindow(hwnd);
                let scale = if dpi >= 72 { dpi as f64 / 96.0 } else { 1.0 };
                let px = (x as f64 * scale).round() as i32;
                let py = (y as f64 * scale).round() as i32;
                let pw = (w as f64 * scale).round() as i32;
                let ph = (h as f64 * scale).round() as i32;
                SetWindowPos(hwnd, HWND_TOP, px, py, pw, ph,
                    SWP_SHOWWINDOW | SWP_NOACTIVATE);
                let _ = ShowWindow(hwnd, 5 /*SW_SHOW*/);
                // mpv 自己的渲染窗口通常由 parent hook 自动铺满；
                // 显式同步一次可避免快速滚动/还原后留下旧尺寸。
                if let Some(render) = Some(*self.mpv_hwnd.lock().unwrap()).filter(|h| *h != 0) {
                    SetWindowPos(render, 0, 0, 0, pw, ph,
                        SWP_SHOWWINDOW | SWP_NOACTIVATE);
                }
            }
        }
    }

    /// 隐藏视频窗口（离开播放器页面时）。
    /// 路由离开会先 setWindowMode("idle") → exit_to_inline() 把 host+render
    /// SHOW 出来（但此时 render_wnd_proc 还没还原！），中间窗口期用户一
    /// 碰 render 就会误触发全屏/PiP。所以 hide_child 必须**一口气做完**：
    ///   1) 最先还原 render GWL_WNDPROC（先收输入钩子，防止后续 SHOW 时被误操作）
    ///   2) 如果当前是 PiP/fullscreen，强制退回 inline（不调 exit_to_inline，
    ///      它会 SET_CHILD_RECT 带 SW_SHOW 把 host 再拉出来）；直接改 mode + attach_child
    ///   3) pause mpv（音频立刻停）
    ///   4) ShowWindow(SW_HIDE) host + render
    ///
    /// 幂等保护：hidden.swap(true) 后重复调用直接返回。
    pub fn hide_child(&self) {
        if self.hidden.swap(true, std::sync::atomic::Ordering::SeqCst) { return; }

        // === 1) 还原 render WNDPROC（防误触），但不清空 mpv_hwnd ===
        // 清空会导致 attach_child 无法重新挂回 render 窗口（黑屏）
        let prev = MPV_PREV_WNDPROC.swap(0, std::sync::atomic::Ordering::SeqCst);
        let mut render_hwnd: isize = 0;
        if prev != 0 {
            let mut m = self.mpv_hwnd.lock().unwrap();
            if *m != 0 {
                render_hwnd = *m;
                unsafe { SetWindowLongPtrW(render_hwnd, GWL_WNDPROC, prev); }
            }
            // 不清空 *m —— 留着给 attach_child 重新挂回 render
        }

        // === 2) 退出顶层模式（pip/fullscreen → inline），不带 SHOW ===
        let mode_now = self.mode.lock().unwrap().clone();
        if mode_now != "inline" {
            *self.mode.lock().unwrap() = "inline".into();
            self.attach_child(); // SetParent + 改 style，不带 SW_SHOW（已保证）
            println!("[mpv_embed] ↩️ hide 触发顶层→inline ({mode_now})");
        }

        // === 3) pause mpv ===
        self.set_pause(true);

        // === 4) 统一 hide host + render ===
        let mut host_hidden = false;
        if let Some(hwnd) = *self.child_hwnd.lock().unwrap() {
            unsafe { host_hidden = ShowWindow(hwnd, SW_HIDE) != 0; }
        }
        let mut render_hidden = false;
        if render_hwnd != 0 {
            unsafe { render_hidden = ShowWindow(render_hwnd, SW_HIDE) != 0; }
        }
        println!("[mpv_embed] 👻 hide_child (host={}, render={})", host_hidden, render_hidden);
    }

    pub fn destroy(&self) {
        // 先把 ctx 置空，让事件循环的 wait 线程自行退出，再销毁
        let ctx = {
            let mut g = self.ctx.lock().unwrap();
            let c = *g;
            *g = std::ptr::null_mut();
            c
        };
        if !ctx.is_null() {
            if let Some(fns) = *self.fns.lock().unwrap() {
                unsafe {
                    let f: unsafe extern "system" fn(MpvCtx) = std::mem::transmute(fns.destroy);
                    f(ctx);
                }
            }
        }
        if let Some(child) = self.child_hwnd.lock().unwrap().take() {
            if child != 0 { unsafe { DestroyWindow(child); } }
        }
        let hmod = {
            let mut g = self.dll_module.lock().unwrap();
            std::mem::replace(&mut *g, 0)
        };
        if hmod != 0 {
            unsafe { FreeLibrary(hmod); }
        }
    }

    pub async fn take_screenshot(&self) -> AppResult<String> {
        tokio::fs::create_dir_all(&self.screenshots_dir).await?;
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let path = self.screenshots_dir.join(format!("bili-{ts}.png"));
        let path_s = path.to_string_lossy().to_string();
        // subtitles：连同当前可见的弹幕/CC 一起截图，符合“所见即所得”。
        self.cmd(&["screenshot-to-file", &path_s, "subtitles"])?;
        // screenshot-to-file 异步落盘；等待文件出现且大小稳定，避免前端误报成功。
        for _ in 0..40 {
            if let Ok(meta) = tokio::fs::metadata(&path).await {
                if meta.is_file() && meta.len() > 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
                    return Ok(path_s);
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        Err(AppError::player("截图超时：文件未生成（请确认视频已开始渲染）"))
    }
}
