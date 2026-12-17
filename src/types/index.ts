// 与 Rust 端 serde 结构对齐的前端类型定义

export interface UserInfo {
  mid: number;
  uname: string;
  face: string;
  isLogin: boolean;
}

export interface VideoCard {
  bvid: string;
  aid: number;
  cid?: number;
  title: string;
  pic: string;
  owner: string;
  mid: number;
  duration: string;
  play: string;
  danmaku: string;
  pubdate: string;
  reason?: string;
}

export interface VideoPage {
  cid: number;
  page: number;
  part: string;
  duration: string;
}

export interface VideoDetail {
  bvid: string;
  aid: number;
  cid: number;
  title: string;
  pic: string;
  desc: string;
  owner: string;
  mid: number;
  face: string;
  pubdate: string;
  duration: string;
  views: string;
  danmaku: string;
  like: string;
  coin: string;
  favorite: string;
  share: string;
  pages: VideoPage[];
  recommends: VideoCard[];
}

export interface Quality {
  qn: number;
  name: string;
}

export interface DashStream {
  videoUrl: string;
  audioUrl: string;
  quality: number;
  qualityName: string;
}

export interface PlayInfo {
  acceptQualities: Quality[];
  currentQuality: number;
  streams: Record<number, DashStream>;
  duration: number;
}

export interface WatchProgress {
  bvid: string;
  aid: number;
  cid: number;
  mid: number;
  position: number;
  duration: number;
  updatedAt: number;
  title: string;
  pic: string;
  owner: string;
}

export interface WatchLaterItem {
  bvid: string;
  cid: number;
  aid: number;
  mid: number;
  title: string;
  pic: string;
  owner: string;
  position: number;
  duration: number;
  addedAt: number;
}

export type DownloadStatus = "pending" | "downloading" | "done" | "error";

export interface DownloadItem {
  id: string;
  bvid: string;
  cid: number;
  aid: number;
  mid: number;
  title: string;
  pic: string;
  owner: string;
  duration: number;
  videoPath: string;
  audioPath: string;
  videoSize: number;
  audioSize: number;
  totalSize: number;
  status: DownloadStatus;
  videoDownloaded: number;
  audioDownloaded: number;
  error: string;
  createdAt: number;
}

export interface DownloadProgress {
  id: string;
  status: DownloadStatus;
  videoProgress: number;
  audioProgress: number;
  overallProgress: number;
  videoDownloaded: number;
  audioDownloaded: number;
  totalVideo: number;
  totalAudio: number;
}

export interface SubtitleTrack {
  id: number;
  lan: string;
  lanDoc: string;
  subtitleUrl: string;
}

export interface DanmakuItem {
  time: number; // 秒
  type: number; // 1滚动 4底部 5顶部
  size: number;
  color: number;
  text: string;
}

export type InterpMode = "off" | "builtin" | "svp" | "rife";
export type QualityEnhancer = "off" | "sharpen" | "realesrgan" | "fsrcnnx" | "anime4k";

export interface AppSettings {
  defaultQuality: number;
  defaultVolume: number;
  defaultSpeed: number;
  interpMode: InterpMode;
  targetFps: number;
  danmakuEnabled: boolean;
  danmakuOpacity: number;
  danmakuScale: number;
  danmakuDensity: number;
  danmakuBlockTypes: string[];
  danmakuDisplayArea: number;
  qualityEnhancer: QualityEnhancer;
}

export interface QrLoginState {
  status: "waiting" | "scanned" | "expired" | "success" | "error";
  qrcodeUrl: string;
  message: string;
}

export interface DependencyStatus {
  vapoursynth: boolean;
  svpflow: boolean;
  rife: boolean;
  message: string;
}

export interface Comment {
  mid: number;
  name: string;
  avatar: string;
  content: string;
  like: string;
  ctime: string;
}

export interface UserSpaceInfo {
  mid: number;
  uname: string;
  face: string;
  sign: string;
  banner: string;
  follower: string;
  followingCount: string;
  likes: string;
  videoCount: string;
  level: number;
  official: string;
}

export interface DynamicItem {
  desc: string;
  like: string;
  reply: string;
  dynamicId: string;
  videos: VideoCard[];
  pubdateStr: string;
  bvid: string;
  title: string;
  pic: string;
  duration: string;
}
