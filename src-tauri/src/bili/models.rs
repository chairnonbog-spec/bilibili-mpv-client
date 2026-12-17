use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserInfo {
    pub mid: i64,
    pub uname: String,
    pub face: String,
    #[serde(rename = "isLogin")]
    pub is_login: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VideoCard {
    pub bvid: String,
    pub aid: i64,
    #[serde(default)]
    pub cid: i64,
    pub title: String,
    pub pic: String,
    pub owner: String,
    pub mid: i64,
    pub duration: String,
    pub play: String,
    pub danmaku: String,
    pub pubdate: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoPage {
    pub cid: i64,
    pub page: i64,
    pub part: String,
    pub duration: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoDetail {
    pub bvid: String,
    pub aid: i64,
    pub cid: i64,
    pub title: String,
    pub pic: String,
    pub desc: String,
    pub owner: String,
    pub mid: i64,
    pub face: String,
    pub pubdate: String,
    pub duration: String,
    pub views: String,
    pub danmaku: String,
    pub like: String,
    pub coin: String,
    pub favorite: String,
    pub share: String,
    pub pages: Vec<VideoPage>,
    pub recommends: Vec<VideoCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Quality {
    pub qn: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashStream {
    #[serde(rename = "videoUrl")]
    pub video_url: String,
    #[serde(rename = "audioUrl")]
    pub audio_url: String,
    pub quality: i64,
    #[serde(rename = "qualityName")]
    pub quality_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayInfo {
    #[serde(rename = "acceptQualities")]
    pub accept_qualities: Vec<Quality>,
    #[serde(rename = "currentQuality")]
    pub current_quality: i64,
    pub streams: std::collections::HashMap<i64, DashStream>,
    pub duration: i64,
}

/// B 站 CC 字幕轨道
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtitleTrack {
    pub id: i64,
    /// 语言代码，如 zh-CN / en-US
    pub lan: String,
    /// 显示名，如 中文（自动生成）
    #[serde(rename = "lanDoc")]
    pub lan_doc: String,
    /// 字幕 JSON 地址（协议相对或 https）
    #[serde(rename = "subtitleUrl")]
    pub subtitle_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DanmakuElem {
    pub time: f64,
    #[serde(rename = "type")]
    pub mode: i32,
    pub size: i32,
    pub color: u32,
    pub text: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InterpMode {
    Off,
    Builtin,
    Svp,
    Rife,
}

impl Default for InterpMode {
    fn default() -> Self {
        InterpMode::Off
    }
}

/// 画质增强模式（mpv placebO GLSL shader）。
/// 纯 GPU，零 CPU 开销。shader 文件会在首次启用时自动下载到 data_dir/shaders/。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum QualityEnhancer {
    Off,
    /// 内置轻度锐化（placebO 参数，无外部 shader）
    Sharpen,
    /// Real-ESRGAN x4+（通用 AI 超分）
    RealEsrgan,
    /// FSRCNNX（快速轻量超分）
    Fsrcnnx,
    /// Anime4K（动漫线条增强）
    Anime4k,
}

impl Default for QualityEnhancer {
    fn default() -> Self {
        QualityEnhancer::Off
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    #[serde(rename = "defaultQuality")]
    pub default_quality: i64,
    #[serde(rename = "defaultVolume")]
    pub default_volume: i64,
    #[serde(rename = "defaultSpeed")]
    pub default_speed: f64,
    #[serde(rename = "interpMode")]
    pub interp_mode: InterpMode,
    #[serde(rename = "targetFps")]
    pub target_fps: i64,
    #[serde(rename = "danmakuEnabled")]
    pub danmaku_enabled: bool,
    #[serde(rename = "danmakuOpacity")]
    pub danmaku_opacity: f64,
    #[serde(rename = "danmakuScale")]
    pub danmaku_scale: f64,
    #[serde(rename = "danmakuDensity", default = "default_danmaku_density")]
    pub danmaku_density: i64,
    #[serde(rename = "danmakuBlockTypes", default)]
    pub danmaku_block_types: Vec<String>,
    #[serde(rename = "danmakuDisplayArea", default = "default_danmaku_display_area")]
    pub danmaku_display_area: i64,
    #[serde(rename = "qualityEnhancer", default)]
    pub quality_enhancer: QualityEnhancer,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            default_quality: 80,
            default_volume: 80,
            default_speed: 1.0,
            interp_mode: InterpMode::Off,
            target_fps: 60,
            danmaku_enabled: true,
            danmaku_opacity: 1.0,
            danmaku_scale: 1.0,
            danmaku_density: 100,
            danmaku_block_types: Vec::new(),
            danmaku_display_area: 100,
            quality_enhancer: QualityEnhancer::Off,
        }
    }
}

fn default_danmaku_density() -> i64 { 100 }
fn default_danmaku_display_area() -> i64 { 100 }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QrLoginState {
    pub status: String,
    #[serde(rename = "qrcodeUrl")]
    pub qrcode_url: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DependencyStatus {
    pub vapoursynth: bool,
    pub svpflow: bool,
    pub rife: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comment {
    pub mid: i64,
    pub name: String,
    pub avatar: String,
    pub content: String,
    pub like: String,
    pub ctime: String,
}

/// 本地持久化的登录凭据
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Credentials {
    pub sessdata: String,
    pub bili_jct: String,
    pub dede_user_id: String,
    pub uname: String,
    pub face: String,
    pub mid: i64,
}
