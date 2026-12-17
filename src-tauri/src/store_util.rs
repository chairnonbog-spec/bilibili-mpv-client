//! JSON 持久化的崩溃安全工具
//!
//! 两个核心保证：
//! 1. [`read_json_or_backup`]：文件存在但解析失败时，把坏文件改名备份为
//!    `<name>.corrupt-<unix_ts>` 再返回默认值——绝不让一次损坏在下次保存时
//!    被静默覆盖，给用户/调试留下恢复证据。
//! 2. [`atomic_write_json`]：先写同目录 `<name>.tmp`，flush 后 `rename`
//!    原子替换目标。断电/杀进程时目标文件要么是旧完整内容，要么是新完整内容，
//!    不会出现截断的半截 JSON。

use crate::error::AppResult;
use serde::{de::DeserializeOwned, Serialize};
use std::path::{Path, PathBuf};

/// 读取 JSON；文件不存在返回 `T::default()`。
///
/// 解析失败时隔离备份坏文件并返回默认值；只有真正的 IO 错误（权限等）才向上传播。
pub(crate) fn read_json_or_backup<T>(path: &Path) -> AppResult<T>
where
    T: DeserializeOwned + Default,
{
    if !path.exists() {
        return Ok(T::default());
    }
    let txt = std::fs::read_to_string(path)?;
    match serde_json::from_str::<T>(&txt) {
        Ok(value) => Ok(value),
        Err(e) => {
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let mut backup = path.as_os_str().to_owned();
            backup.push(format!(".corrupt-{ts}"));
            let backup = PathBuf::from(backup);
            match std::fs::rename(path, &backup) {
                Ok(()) => eprintln!(
                    "[store] {} 解析失败，坏文件已备份到 {}：{e}",
                    path.display(),
                    backup.display()
                ),
                Err(ioe) => eprintln!(
                    "[store] {} 解析失败且备份失败（{ioe}）：{e}",
                    path.display()
                ),
            }
            Ok(T::default())
        }
    }
}

/// 原子写入格式化 JSON：`<path>.tmp` → `rename` 覆盖。
///
/// Windows 上 `std::fs::rename` 内部使用 `MoveFileExW` +
/// `MOVEFILE_REPLACE_EXISTING`，可直接覆盖已存在的目标文件。
pub(crate) fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let txt = serde_json::to_string_pretty(value)?;

    let mut tmp_os = path.as_os_str().to_owned();
    tmp_os.push(".tmp");
    let tmp = PathBuf::from(tmp_os);

    std::fs::write(&tmp, txt)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        crate::error::AppError::other(format!(
            "原子替换文件失败 {} (tmp={}): {e}",
            path.display(),
            tmp.display()
        ))
    })?;
    Ok(())
}
