import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings,
  DependencyStatus,
  InterpMode,
  PlayInfo,
  QrLoginState,
  UserInfo,
  VideoCard,
  VideoDetail,
} from "@/types";

// 统一封装对 Rust Tauri command 的调用，集中管理命令名，便于重构与排查
export const api = {
  // ---- 账号 ----
  getLoginUser: () => invoke<UserInfo | null>("get_login_user"),
  getLoginQrcode: () => invoke<QrLoginState>("get_login_qrcode"),
  pollLoginQrcode: () => invoke<QrLoginState>("poll_login_qrcode"),
  logout: () => invoke<void>("logout"),

  // ---- 内容 ----
  getRecommend: (refreshIndex = 0) =>
    invoke<VideoCard[]>("get_recommend", { refreshIndex }),
  searchVideos: (keyword: string, page = 1) =>
    invoke<VideoCard[]>("search_videos", { keyword, page }),
  getVideoDetail: (bvid: string) =>
    invoke<VideoDetail>("get_video_detail", { bvid }),

  // ---- 播放 ----
  getPlayInfo: (bvid: string, cid: number) =>
    invoke<PlayInfo>("get_play_info", { bvid, cid }),
  getDanmakuAss: (cid: number, durationSec: number) =>
    invoke<string>("get_danmaku_ass", { cid, durationSec }),
  getSubtitles: (bvid: string, cid: number) =>
    invoke<import("@/types").SubtitleTrack[]>("get_subtitles", { bvid, cid }),
  loadSubtitleTrack: (url: string) =>
    invoke<string>("player_load_subtitle_track", { url }),
  setSubVisible: (visible: boolean) =>
    invoke<void>("player_set_sub_visible", { visible }),

  // ---- 互动 ----
  getComments: (aid: number) =>
    invoke<import("@/types").Comment[]>("get_comments", { aid }),
  videoLike: (aid: number, on: boolean) =>
    invoke<void>("video_like", { aid, on }),
  videoCoin: (aid: number) => invoke<void>("video_coin", { aid }),
  videoFavorite: (aid: number, on: boolean) =>
    invoke<void>("video_favorite", { aid, on }),
  reportHistory: (aid: number, cid: number, progress: number) =>
    invoke<void>("report_history", { aid, cid, progress }),
  getWatchProgress: (bvid: string, cid: number) =>
    invoke<import("@/types").WatchProgress | null>("get_watch_progress", { bvid, cid }),
  saveWatchProgress: (
    bvid: string,
    cid: number,
    position: number,
    duration: number,
    meta?: { title?: string; pic?: string; owner?: string; aid?: number; mid?: number },
  ) => invoke<void>("save_watch_progress", { bvid, cid, position, duration, ...meta }),
  listWatchProgress: () =>
    invoke<import("@/types").WatchProgress[]>("list_watch_progress"),
  removeWatchProgress: (bvid: string, cid: number) =>
    invoke<void>("remove_watch_progress", { bvid, cid }),

  // ---- 稍后再看 ----
  addWatchLater: (p: {
    bvid: string;
    cid: number;
    aid?: number;
    mid?: number;
    title: string;
    pic?: string;
    owner?: string;
    position?: number;
    duration?: number;
  }) => invoke<void>("add_watch_later", {
    bvid: p.bvid,
    cid: p.cid,
    aid: p.aid ?? 0,
    mid: p.mid ?? 0,
    title: p.title,
    pic: p.pic ?? "",
    owner: p.owner ?? "",
    position: p.position ?? 0,
    duration: p.duration ?? 0,
  }),
  removeWatchLater: (bvid: string, cid: number) =>
    invoke<void>("remove_watch_later", { bvid, cid }),
  listWatchLater: () =>
    invoke<import("@/types").WatchLaterItem[]>("list_watch_later"),
  isInWatchLater: (bvid: string, cid: number) =>
    invoke<boolean>("is_in_watch_later", { bvid, cid }),

  // ---- 离线缓存 ----
  startDownload: (p: {
    bvid: string;
    cid: number;
    aid?: number;
    mid?: number;
    title: string;
    pic?: string;
    owner?: string;
    duration?: number;
    videoUrl: string;
    audioUrl: string;
  }) => invoke<void>("start_download", {
    bvid: p.bvid,
    cid: p.cid,
    aid: p.aid ?? 0,
    mid: p.mid ?? 0,
    title: p.title,
    pic: p.pic ?? "",
    owner: p.owner ?? "",
    duration: p.duration ?? 0,
    videoUrl: p.videoUrl,
    audioUrl: p.audioUrl,
  }),
  listDownloads: () =>
    invoke<import("@/types").DownloadItem[]>("list_downloads"),
  removeDownload: (id: string) =>
    invoke<void>("remove_download", { id }),
  isDownloaded: (bvid: string, cid: number) =>
    invoke<boolean>("is_downloaded", { bvid, cid }),

  // ---- 设置 ----
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) =>
    invoke<void>("save_settings", { settings }),

  // ---- 补帧依赖检测 ----
  checkInterpDeps: () => invoke<DependencyStatus>("check_interp_deps"),
  openInterpDownload: (mode: string) => invoke<void>("open_interp_download", { mode }),

  // ---- 图片代理（B 站 CDN 带 Referer 才能加载）----
  proxyImage: (url: string) => invoke<string>("proxy_image", { url }),

  // ---- UP主空间 ----
  getSpaceInfo: (mid: number) =>
    invoke<import("@/types").UserSpaceInfo>("get_space_info", { mid }),
  getSpaceVideos: (mid: number, pn = 1) =>
    invoke<VideoCard[]>("get_space_videos", { mid, pn }),
  getSpaceDynamics: (mid: number) =>
    invoke<import("@/types").DynamicItem[]>("get_space_dynamics", { mid }),
};

// 播放器相关命令（由 mpv 插件/自有 command 提供）独立分组
export const playerApi = {
  load: (videoUrl: string, audioUrl: string, assText: string) =>
    invoke<void>("player_load", { videoUrl, audioUrl, assText }),
  play: () => invoke<void>("player_play"),
  pause: () => invoke<void>("player_pause"),
  seek: (seconds: number) => invoke<void>("player_seek", { seconds }),
  setVolume: (volume: number) => invoke<void>("player_set_volume", { volume }),
  setSpeed: (speed: number) => invoke<void>("player_set_speed", { speed }),
  setFullscreen: (full: boolean) =>
    invoke<void>("player_set_fullscreen", { full }),
  toggleDanmaku: (visible: boolean) =>
    invoke<void>("player_toggle_danmaku", { visible }),
  reloadDanmaku: () => invoke<void>("player_reload_danmaku"),
  setInterp: (mode: InterpMode) => invoke<void>("player_set_interp", { mode }),
  setQualityEnhancer: (mode: import("@/types").QualityEnhancer) => invoke<void>("player_set_quality_enhancer", { mode }),
  prewarm: () => invoke<void>("player_prewarm"),
  screenshot: () => invoke<string>("player_screenshot"),
  togglePip: () => invoke<void>("player_toggle_pip"),
  loadSubtitle: (url: string) => invoke<void>("player_load_subtitle", { url }),
  // mpv 窗口三态："idle"(右下角小窗口) / "playing"(居中放大) / "pip"(右下角置顶)
  setWindowMode: (mode: "idle" | "playing" | "pip" | "fullscreen") =>
    invoke<void>("player_set_window_mode", { mode }),
  setWindowRect: (x: number, y: number, w: number, h: number) =>
    invoke<void>("player_set_window_rect", { x, y, w, h }),
  setTopmost: (topmost: boolean) =>
    invoke<void>("player_set_topmost", { topmost }),
};
