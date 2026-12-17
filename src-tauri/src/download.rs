//! 离线缓存：下载 B 站 DASH 视频轨 + 音频轨到本地，维护索引

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::Emitter;
use tokio::sync::{Mutex, RwLock};

/// 下载状态
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    #[default]
    Pending,
    Downloading,
    Done,
    Error,
}

/// 离线缓存条目（索引存储）
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: String,
    pub bvid: String,
    #[serde(default)]
    pub cid: i64,
    #[serde(default)]
    pub aid: i64,
    #[serde(default)]
    pub mid: i64,
    pub title: String,
    #[serde(default)]
    pub pic: String,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub duration: f64,
    pub video_path: String,
    pub audio_path: String,
    #[serde(default)]
    pub video_size: u64,
    #[serde(default)]
    pub audio_size: u64,
    #[serde(default)]
    pub total_size: u64,
    pub status: DownloadStatus,
    #[serde(default)]
    pub video_downloaded: u64,
    #[serde(default)]
    pub audio_downloaded: u64,
    #[serde(default)]
    pub error: String,
    pub created_at: i64,
}

/// 下载进度事件 payload
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgress {
    pub id: String,
    pub status: DownloadStatus,
    pub video_progress: f64,
    pub audio_progress: f64,
    pub overall_progress: f64,
    pub video_downloaded: u64,
    pub audio_downloaded: u64,
    pub total_video: u64,
    pub total_audio: u64,
}

/// 下载管理器
pub struct DownloadManager {
    index_path: PathBuf,
    download_dir: PathBuf,
    items: RwLock<HashMap<String, DownloadItem>>,
    /// 正在运行的下载任务 cancel token
    tasks: Mutex<HashMap<String, tokio::task::JoinHandle<()>>>,
}

impl DownloadManager {
    pub fn new(app_data_dir: &Path) -> Self {
        let download_dir = app_data_dir.join("downloads");
        std::fs::create_dir_all(&download_dir).ok();
        let index_path = app_data_dir.join("download_index.json");
        // 损坏的索引会被备份为 download_index.json.corrupt-<ts>，不会静默清空
        let items =
            crate::store_util::read_json_or_backup::<HashMap<String, DownloadItem>>(&index_path)
                .unwrap_or_default();
        Self {
            index_path,
            download_dir,
            items: RwLock::new(items),
            tasks: Mutex::new(HashMap::new()),
        }
    }

    async fn flush_index(&self) {
        let items = self.items.read().await;
        // 原子替换，避免下载过程中被杀进程导致索引截断
        if let Err(e) = crate::store_util::atomic_write_json(&self.index_path, &*items) {
            eprintln!("[download] 索引写入失败: {e}");
        }
    }

    pub async fn list(&self) -> Vec<DownloadItem> {
        let mut list: Vec<_> = self.items.read().await.values().cloned().collect();
        list.sort_by_key(|i| std::cmp::Reverse(i.created_at));
        list
    }

    pub async fn get(&self, id: &str) -> Option<DownloadItem> {
        self.items.read().await.get(id).cloned()
    }

    pub async fn remove(&self, id: &str) {
        let mut tasks = self.tasks.lock().await;
        if let Some(handle) = tasks.remove(id) {
            handle.abort();
        }
        drop(tasks);
        if let Some(item) = self.items.read().await.get(id).cloned() {
            let _ = std::fs::remove_file(&item.video_path);
            let _ = std::fs::remove_file(&item.audio_path);
            if let Some(dir) = Path::new(&item.video_path).parent() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
        self.items.write().await.remove(id);
        self.flush_index().await;
    }

    pub async fn is_downloaded(&self, bvid: &str, cid: i64) -> bool {
        let id = format!("{bvid}_{cid}");
        self.items
            .read()
            .await
            .get(&id)
            .map(|i| i.status == DownloadStatus::Done)
            .unwrap_or(false)
    }

    pub fn download_dir(&self) -> &Path {
        &self.download_dir
    }
}

/// 触发异步下载（传入已解析好的 video_url + audio_url）
pub async fn spawn_download(
    mgr: Arc<DownloadManager>,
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
    http_client: reqwest::Client,
) {
    let id = format!("{bvid}_{cid}");

    // 已完成或正在下载则跳过
    if let Some(existing) = mgr.items.read().await.get(&id).cloned() {
        if matches!(
            existing.status,
            DownloadStatus::Done | DownloadStatus::Downloading
        ) {
            return;
        }
    }

    // 准备下载目录
    let subdir = mgr.download_dir.join(&id);
    if let Err(e) = std::fs::create_dir_all(&subdir) {
        eprintln!("[download] 创建目录失败: {e}");
        return;
    }
    let video_path = subdir.join("video.m4s");
    let audio_path = subdir.join("audio.m4s");

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;

    // 创建 Pending 条目
    {
        let mut items = mgr.items.write().await;
        items.insert(
            id.clone(),
            DownloadItem {
                id: id.clone(),
                bvid: bvid.clone(),
                cid,
                aid,
                mid,
                title: title.clone(),
                pic: pic.clone(),
                owner: owner.clone(),
                duration,
                video_path: video_path.to_string_lossy().into_owned(),
                audio_path: audio_path.to_string_lossy().into_owned(),
                created_at: now,
                ..Default::default()
            },
        );
    }
    mgr.flush_index().await;

    let app_clone = app.clone();
    let id_clone = id.clone();
    let mgr_clone = mgr.clone();
    let task = tokio::spawn(async move {
        emit_progress(&app_clone, &id_clone, &mgr_clone).await;
        let _ = do_download(
            &http_client,
            &video_url,
            &audio_url,
            &video_path,
            &audio_path,
            &id_clone,
            &mgr_clone,
            &app_clone,
        )
        .await;
    });

    mgr.tasks.lock().await.insert(id, task);
}

async fn do_download(
    client: &reqwest::Client,
    video_url: &str,
    audio_url: &str,
    video_path: &Path,
    audio_path: &Path,
    id: &str,
    mgr: &DownloadManager,
    app: &tauri::AppHandle,
) -> Result<(), String> {
    {
        let mut items = mgr.items.write().await;
        if let Some(it) = items.get_mut(id) {
            it.status = DownloadStatus::Downloading;
        }
    }
    mgr.flush_index().await;

    let (v_result, a_result) = tokio::join!(
        download_stream(
            client,
            video_url,
            video_path,
            id,
            StreamKind::Video,
            mgr,
            app
        ),
        download_stream(
            client,
            audio_url,
            audio_path,
            id,
            StreamKind::Audio,
            mgr,
            app
        ),
    );

    match (v_result, a_result) {
        (Ok(v_size), Ok(a_size)) => {
            {
                let mut items = mgr.items.write().await;
                if let Some(it) = items.get_mut(id) {
                    it.status = DownloadStatus::Done;
                    it.video_size = v_size;
                    it.audio_size = a_size;
                    it.total_size = v_size + a_size;
                    it.video_downloaded = v_size;
                    it.audio_downloaded = a_size;
                }
            }
            mgr.flush_index().await;
            emit_progress(app, id, mgr).await;
            Ok(())
        }
        (Err(e), _) | (_, Err(e)) => {
            {
                let mut items = mgr.items.write().await;
                if let Some(it) = items.get_mut(id) {
                    it.status = DownloadStatus::Error;
                    it.error = e.clone();
                }
            }
            mgr.flush_index().await;
            emit_progress(app, id, mgr).await;
            Err(e)
        }
    }
}

#[derive(Clone, Copy)]
enum StreamKind {
    Video,
    Audio,
}

/// 流式下载单条 DASH 流：
/// - 用 `resp.chunk()` 分块读取并经 BufWriter 写盘，不再 `resp.bytes()` 整条入内存（避免大视频 OOM）；
/// - 下载前写入 content-length 作为进度分母，下载中按 ~200ms 节流更新已下载字节并推送
///   `download://progress` 事件（修复进度条恒为 0）。
async fn download_stream(
    client: &reqwest::Client,
    url: &str,
    path: &Path,
    id: &str,
    kind: StreamKind,
    mgr: &DownloadManager,
    app: &tauri::AppHandle,
) -> Result<u64, String> {
    use tokio::io::AsyncWriteExt;

    let resp = client
        .get(url)
        .header("Referer", "https://www.bilibili.com/")
        .send()
        .await
        .map_err(|e| format!("请求失败: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {} for {}", resp.status(), url));
    }

    let total = resp.content_length().unwrap_or(0);

    // 先把总大小写入条目，前端进度条立刻有分母
    {
        let mut items = mgr.items.write().await;
        if let Some(it) = items.get_mut(id) {
            match kind {
                StreamKind::Video => {
                    it.video_size = total;
                    it.video_downloaded = 0;
                }
                StreamKind::Audio => {
                    it.audio_size = total;
                    it.audio_downloaded = 0;
                }
            }
            it.total_size = it.video_size + it.audio_size;
        }
    }
    emit_progress(app, id, mgr).await;

    let mut file = tokio::io::BufWriter::new(
        tokio::fs::File::create(path)
            .await
            .map_err(|e| format!("创建文件失败: {e}"))?,
    );

    let mut downloaded: u64 = 0;
    let mut last_emit = std::time::Instant::now();
    let emit_interval = std::time::Duration::from_millis(200);
    let mut resp = resp;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("读取响应流失败: {e}"))?
    {
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("写文件失败: {e}"))?;
        downloaded += chunk.len() as u64;

        // 节流：约每 200ms 更新一次内存条目并向前端推事件，避免每 chunk 加锁/emit
        if last_emit.elapsed() >= emit_interval {
            last_emit = std::time::Instant::now();
            {
                let mut items = mgr.items.write().await;
                if let Some(it) = items.get_mut(id) {
                    match kind {
                        StreamKind::Video => it.video_downloaded = downloaded,
                        StreamKind::Audio => it.audio_downloaded = downloaded,
                    }
                }
            }
            emit_progress(app, id, mgr).await;
        }
    }

    file.flush()
        .await
        .map_err(|e| format!("flush 文件失败: {e}"))?;

    // 以实际写盘字节为准（content-length 可能缺失）
    {
        let mut items = mgr.items.write().await;
        if let Some(it) = items.get_mut(id) {
            match kind {
                StreamKind::Video => {
                    it.video_downloaded = downloaded;
                    if it.video_size == 0 {
                        it.video_size = downloaded;
                    }
                }
                StreamKind::Audio => {
                    it.audio_downloaded = downloaded;
                    if it.audio_size == 0 {
                        it.audio_size = downloaded;
                    }
                }
            }
            it.total_size = it.video_size + it.audio_size;
        }
    }
    emit_progress(app, id, mgr).await;

    Ok(downloaded)
}

async fn emit_progress(app: &tauri::AppHandle, id: &str, mgr: &DownloadManager) {
    let items = mgr.items.read().await;
    if let Some(it) = items.get(id) {
        let v_pct = if it.video_size > 0 {
            (it.video_downloaded as f64 / it.video_size as f64) * 100.0
        } else if matches!(it.status, DownloadStatus::Done) {
            100.0
        } else {
            0.0
        };
        let a_pct = if it.audio_size > 0 {
            (it.audio_downloaded as f64 / it.audio_size as f64) * 100.0
        } else if matches!(it.status, DownloadStatus::Done) {
            100.0
        } else {
            0.0
        };
        let overall = (v_pct + a_pct) / 2.0;

        let payload = DownloadProgress {
            id: id.to_string(),
            status: it.status,
            video_progress: v_pct,
            audio_progress: a_pct,
            overall_progress: overall,
            video_downloaded: it.video_downloaded,
            audio_downloaded: it.audio_downloaded,
            total_video: it.video_size,
            total_audio: it.audio_size,
        };
        let _ = app.emit("download://progress", payload);
    }
}
