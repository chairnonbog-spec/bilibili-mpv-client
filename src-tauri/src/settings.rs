use crate::bili::models::{AppSettings, Credentials};
use crate::error::AppResult;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio::sync::RwLock;

/// 稍后再看条目
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WatchLaterItem {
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
    /// 上次观看位置（秒），-1 表示从开头播
    #[serde(default)]
    pub position: f64,
    /// 视频总时长（秒）
    #[serde(default)]
    pub duration: f64,
    pub added_at: i64,
}

/// 本地持久化的完整数据
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Persisted {
    #[serde(default)]
    credentials: Credentials,
    #[serde(default)]
    settings: AppSettings,
    #[serde(default)]
    progress: std::collections::HashMap<String, WatchProgress>,
    #[serde(default)]
    watch_later: Vec<WatchLaterItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchProgress {
    pub bvid: String,
    #[serde(default)]
    pub aid: i64,
    pub cid: i64,
    #[serde(default)]
    pub mid: i64,
    pub position: f64,
    pub duration: f64,
    pub updated_at: i64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub pic: String,
    #[serde(default)]
    pub owner: String,
}

/// 管理应用数据目录下的 JSON 持久化
pub struct Store {
    path: PathBuf,
    pub settings: RwLock<AppSettings>,
    pub credentials: RwLock<Credentials>,
    progress: RwLock<std::collections::HashMap<String, WatchProgress>>,
    watch_later: RwLock<Vec<WatchLaterItem>>,
}

impl Store {
    /// 应用数据目录（data.json 所在目录）
    pub fn data_dir(&self) -> Option<&std::path::Path> {
        self.path.parent()
    }

    pub fn load(app_data_dir: &std::path::Path) -> AppResult<Self> {
        std::fs::create_dir_all(app_data_dir)?;
        let path = app_data_dir.join("data.json");
        let persisted = if path.exists() {
            let txt = std::fs::read_to_string(&path)?;
            serde_json::from_str::<Persisted>(&txt).unwrap_or_default()
        } else {
            Persisted::default()
        };
        Ok(Self {
            path,
            settings: RwLock::new(persisted.settings),
            credentials: RwLock::new(persisted.credentials),
            progress: RwLock::new(persisted.progress),
            watch_later: RwLock::new(persisted.watch_later),
        })
    }

    fn flush_locked(
        &self,
        settings: &AppSettings,
        creds: &Credentials,
        progress: &std::collections::HashMap<String, WatchProgress>,
        watch_later: &[WatchLaterItem],
    ) -> AppResult<()> {
        let data = Persisted {
            credentials: creds.clone(),
            settings: settings.clone(),
            progress: progress.clone(),
            watch_later: watch_later.to_vec(),
        };
        let txt = serde_json::to_string_pretty(&data)?;
        std::fs::write(&self.path, txt)?;
        Ok(())
    }

    pub async fn save_settings(&self, settings: AppSettings) -> AppResult<()> {
        let creds = self.credentials.read().await.clone();
        let progress = self.progress.read().await.clone();
        let wl = self.watch_later.read().await.clone();
        self.flush_locked(&settings, &creds, &progress, &wl)?;
        *self.settings.write().await = settings;
        Ok(())
    }

    pub async fn save_credentials(&self, creds: Credentials) -> AppResult<()> {
        let settings = self.settings.read().await.clone();
        let progress = self.progress.read().await.clone();
        let wl = self.watch_later.read().await.clone();
        self.flush_locked(&settings, &creds, &progress, &wl)?;
        *self.credentials.write().await = creds;
        Ok(())
    }

    pub async fn get_progress(&self, bvid: &str, cid: i64) -> Option<WatchProgress> {
        self.progress.read().await.get(&progress_key(bvid, cid)).cloned()
    }

    pub async fn list_progress(&self) -> Vec<WatchProgress> {
        let mut list: Vec<_> = self.progress.read().await.values().cloned().collect();
        list.sort_by_key(|p| std::cmp::Reverse(p.updated_at));
        list.truncate(50);
        list
    }

    pub async fn remove_progress(&self, bvid: &str, cid: i64) -> AppResult<()> {
        let mut progress = self.progress.read().await.clone();
        progress.remove(&progress_key(bvid, cid));
        let settings = self.settings.read().await.clone();
        let creds = self.credentials.read().await.clone();
        let wl = self.watch_later.read().await.clone();
        self.flush_locked(&settings, &creds, &progress, &wl)?;
        *self.progress.write().await = progress;
        Ok(())
    }

    pub async fn save_progress(&self, p: WatchProgress) -> AppResult<()> {
        // 片头 5 秒内不记录；看到片尾前 5 秒视为已看完，清除续播点。
        if p.position < 5.0 {
            return Ok(());
        }
        let key = progress_key(&p.bvid, p.cid);
        let mut progress = self.progress.read().await.clone();
        let finished = p.duration > 0.0 && p.position >= p.duration - 5.0;
        if finished {
            progress.remove(&key);
        } else {
            progress.insert(key, p);
        }
        let settings = self.settings.read().await.clone();
        let creds = self.credentials.read().await.clone();
        let wl = self.watch_later.read().await.clone();
        self.flush_locked(&settings, &creds, &progress, &wl)?;
        *self.progress.write().await = progress;
        Ok(())
    }

    pub async fn clear_credentials(&self) -> AppResult<()> {
        self.save_credentials(Credentials::default()).await
    }

    // ---------- 稍后再看 ----------

    pub async fn add_watch_later(&self, item: WatchLaterItem) -> AppResult<()> {
        let mut wl = self.watch_later.read().await.clone();
        // 去重：同一个 bvid+cid 只保留最新一条
        wl.retain(|it| !(it.bvid == item.bvid && it.cid == item.cid));
        wl.insert(0, item);
        let settings = self.settings.read().await.clone();
        let creds = self.credentials.read().await.clone();
        let progress = self.progress.read().await.clone();
        self.flush_locked(&settings, &creds, &progress, &wl)?;
        *self.watch_later.write().await = wl;
        Ok(())
    }

    pub async fn remove_watch_later(&self, bvid: &str, cid: i64) -> AppResult<()> {
        let mut wl = self.watch_later.read().await.clone();
        wl.retain(|it| !(it.bvid == bvid && it.cid == cid));
        let settings = self.settings.read().await.clone();
        let creds = self.credentials.read().await.clone();
        let progress = self.progress.read().await.clone();
        self.flush_locked(&settings, &creds, &progress, &wl)?;
        *self.watch_later.write().await = wl;
        Ok(())
    }

    pub async fn list_watch_later(&self) -> Vec<WatchLaterItem> {
        self.watch_later.read().await.clone()
    }

    pub async fn is_in_watch_later(&self, bvid: &str, cid: i64) -> bool {
        self.watch_later
            .read()
            .await
            .iter()
            .any(|it| it.bvid == bvid && it.cid == cid)
    }
}

fn progress_key(bvid: &str, cid: i64) -> String {
    format!("{bvid}:{cid}")
}
