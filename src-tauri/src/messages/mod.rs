use crate::error::{AppError, AppResult};
use crate::storage::sqlite::SqliteStore;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tokio::sync::broadcast;
use uuid::Uuid;

const MAX_MESSAGE_BYTES: usize = 256 * 1024;
const MAX_BLOB_FILE_BYTES: usize = 200 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct IncomingBlob {
    pub name: String,
    pub mime: Option<String>,
    pub data: Vec<u8>,
}

pub fn decode_base64(input: &str) -> AppResult<Vec<u8>> {
    let mut cleaned = Vec::with_capacity(input.len());
    for b in input.bytes() {
        if !b.is_ascii_whitespace() {
            cleaned.push(b);
        }
    }
    if cleaned.is_empty() {
        return Ok(Vec::new());
    }
    if cleaned.len() % 4 != 0 {
        return Err(AppError::InvalidInput("无效的 Base64 文件数据".into()));
    }

    let val = |c: u8| -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    };

    let pad = if cleaned.ends_with(b"==") {
        2
    } else if cleaned.ends_with(b"=") {
        1
    } else {
        0
    };

    let mut out = Vec::with_capacity((cleaned.len() / 4) * 3 - pad);
    for (idx, chunk) in cleaned.chunks_exact(4).enumerate() {
        let is_last = (idx + 1) * 4 == cleaned.len();
        let a = val(chunk[0]).ok_or_else(|| AppError::InvalidInput("无效的 Base64 字符".into()))?;
        let b = val(chunk[1]).ok_or_else(|| AppError::InvalidInput("无效的 Base64 字符".into()))?;
        let c = if is_last && chunk[2] == b'=' {
            if chunk[3] != b'=' {
                return Err(AppError::InvalidInput("无效的 Base64 填充".into()));
            }
            0
        } else {
            val(chunk[2]).ok_or_else(|| AppError::InvalidInput("无效的 Base64 字符".into()))?
        };
        let d = if is_last && chunk[3] == b'=' {
            0
        } else {
            val(chunk[3]).ok_or_else(|| AppError::InvalidInput("无效的 Base64 字符".into()))?
        };

        out.push((a << 2) | (b >> 4));
        if !(is_last && chunk[2] == b'=') {
            out.push((b << 4) | (c >> 2));
        }
        if !(is_last && chunk[3] == b'=') {
            out.push((c << 6) | d);
        }
    }
    Ok(out)
}

fn extension_from_mime(mime: &str) -> &'static str {
    let base = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    match base.as_str() {
        "image/png" => "png",
        "image/jpeg" | "image/jpg" => "jpg",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        "image/svg+xml" => "svg",
        "image/avif" => "avif",
        "text/plain" => "txt",
        "application/pdf" => "pdf",
        "application/json" => "json",
        "application/zip" => "zip",
        _ => "bin",
    }
}

fn sanitize_blob_name(raw_name: &str, mime: Option<&str>) -> String {
    let base = raw_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim();
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('.').trim();
    if trimmed.is_empty() {
        let ext = mime.map(extension_from_mime).unwrap_or("bin");
        format!("pasted.{ext}")
    } else {
        trimmed.to_string()
    }
}

fn default_sender() -> String {
    "desktop".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageFileDto {
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub previewable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageFileRecord {
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub previewable: bool,
    pub source_path: String,
}

impl From<&MessageFileRecord> for MessageFileDto {
    fn from(r: &MessageFileRecord) -> Self {
        Self {
            id: r.id.clone(),
            name: r.name.clone(),
            size: r.size,
            previewable: r.previewable,
        }
    }
}

fn is_previewable_mime(mime: &str) -> bool {
    (mime.starts_with("image/") && !mime.contains("svg"))
        || mime.starts_with("video/")
        || mime.starts_with("audio/")
        || mime == "application/pdf"
        || mime == "text/plain"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageItem {
    pub id: String,
    pub content: String,
    pub created_at: i64,
    #[serde(default = "default_sender")]
    pub sender: String,
    #[serde(default)]
    pub attachments: Vec<MessageFileDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageStreamSnapshot {
    pub messages: Vec<MessageItem>,
}

pub struct MessageManager {
    messages: RwLock<Vec<MessageItem>>,
    file_paths: RwLock<HashMap<(String, String), PathBuf>>,
    attachments_dir: PathBuf,
    store: Option<Arc<SqliteStore>>,
    updates_tx: broadcast::Sender<()>,
}

impl MessageManager {
    pub fn new(store: Option<Arc<SqliteStore>>) -> AppResult<Self> {
        let default_dir = std::env::temp_dir().join("lan_download_station_msg_attachments");
        Self::with_attachments_dir(store, default_dir)
    }

    pub fn with_attachments_dir(
        store: Option<Arc<SqliteStore>>,
        attachments_dir: PathBuf,
    ) -> AppResult<Self> {
        let mut initial = Vec::new();
        let mut path_map = HashMap::new();
        if let Some(ref s) = store {
            for (item, records) in s.load_messages_with_files()? {
                for rec in records {
                    path_map.insert(
                        (item.id.clone(), rec.id),
                        PathBuf::from(rec.source_path),
                    );
                }
                initial.push(item);
            }
        }
        let (updates_tx, _) = broadcast::channel(64);
        Ok(Self {
            messages: RwLock::new(initial),
            file_paths: RwLock::new(path_map),
            attachments_dir,
            store,
            updates_tx,
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<()> {
        self.updates_tx.subscribe()
    }

    pub fn list_messages(&self) -> Vec<MessageItem> {
        self.messages.read().expect("messages lock poisoned").clone()
    }

    pub fn resolve_file(&self, msg_id: &str, file_id: &str) -> Option<PathBuf> {
        self.file_paths
            .read()
            .expect("file_paths lock poisoned")
            .get(&(msg_id.to_string(), file_id.to_string()))
            .cloned()
    }

    pub fn push_message(&self, content: String) -> AppResult<MessageItem> {
        self.push_message_from(content, "desktop".to_string())
    }

    pub fn push_message_from(&self, content: String, sender: String) -> AppResult<MessageItem> {
        if content.trim().is_empty() {
            return Err(AppError::InvalidInput("消息内容不能为空".into()));
        }
        if content.len() > MAX_MESSAGE_BYTES {
            return Err(AppError::InvalidInput("单条消息内容不能超过 256 KB".into()));
        }

        let item = MessageItem {
            id: Uuid::new_v4().to_string(),
            content,
            created_at: Utc::now().timestamp_millis(),
            sender,
            attachments: Vec::new(),
        };

        if let Some(ref store) = self.store {
            store.insert_message(&item, &[])?;
        }

        {
            let mut guard = self.messages.write().expect("messages lock poisoned");
            guard.insert(0, item.clone());
        }

        let _ = self.updates_tx.send(());
        Ok(item)
    }

    pub fn push_files(&self, content: Option<String>, paths: Vec<String>) -> AppResult<MessageItem> {
        if paths.is_empty() {
            return Err(AppError::InvalidInput("请至少选择一个文件".into()));
        }

        let msg_id = Uuid::new_v4().to_string();
        let mut records = Vec::with_capacity(paths.len());

        for raw in paths {
            let pb = PathBuf::from(&raw);
            let meta = std::fs::symlink_metadata(&pb).map_err(|_| {
                AppError::InvalidInput(format!("无法读取文件：{raw}"))
            })?;
            if meta.file_type().is_symlink() {
                return Err(AppError::InvalidInput("不支持下发符号链接文件".into()));
            }
            if meta.is_dir() {
                return Err(AppError::InvalidInput(
                    "消息流暂不支持直接下发文件夹，请使用文件分享".into(),
                ));
            }
            let name = pb
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "file".to_string());
            let mime = mime_guess::from_path(&pb)
                .first_or_octet_stream()
                .to_string();
            records.push(MessageFileRecord {
                id: Uuid::new_v4().to_string(),
                name,
                size: meta.len(),
                previewable: is_previewable_mime(&mime),
                source_path: pb.to_string_lossy().to_string(),
            });
        }

        let text = content
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .unwrap_or_default();

        let item = MessageItem {
            id: msg_id.clone(),
            content: text,
            created_at: Utc::now().timestamp_millis(),
            sender: "desktop".to_string(),
            attachments: records.iter().map(MessageFileDto::from).collect(),
        };

        if let Some(ref store) = self.store {
            store.insert_message(&item, &records)?;
        }

        {
            let mut fp = self.file_paths.write().expect("file_paths lock poisoned");
            for rec in records {
                fp.insert((msg_id.clone(), rec.id), PathBuf::from(rec.source_path));
            }
        }
        {
            let mut guard = self.messages.write().expect("messages lock poisoned");
            guard.insert(0, item.clone());
        }

        let _ = self.updates_tx.send(());
        Ok(item)
    }

    pub fn push_blobs_from(
        &self,
        content: Option<String>,
        blobs: Vec<IncomingBlob>,
        sender: String,
    ) -> AppResult<MessageItem> {
        if blobs.is_empty() {
            return Err(AppError::InvalidInput("请至少粘贴或选择一个文件".into()));
        }

        let text = content
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .unwrap_or_default();
        if text.len() > MAX_MESSAGE_BYTES {
            return Err(AppError::InvalidInput("单条消息内容不能超过 256 KB".into()));
        }

        let msg_id = Uuid::new_v4().to_string();
        let msg_dir = self.attachments_dir.join(&msg_id);
        std::fs::create_dir_all(&msg_dir)?;

        let mut records = Vec::with_capacity(blobs.len());
        for blob in blobs {
            if blob.data.len() > MAX_BLOB_FILE_BYTES {
                let _ = std::fs::remove_dir_all(&msg_dir);
                return Err(AppError::InvalidInput(format!(
                    "单个粘贴文件不能超过 {} MB",
                    MAX_BLOB_FILE_BYTES / (1024 * 1024)
                )));
            }
            let file_id = Uuid::new_v4().to_string();
            let safe_name = sanitize_blob_name(&blob.name, blob.mime.as_deref());
            let disk_path = msg_dir.join(format!("{}_{}", file_id, safe_name));
            if let Err(e) = std::fs::write(&disk_path, &blob.data) {
                let _ = std::fs::remove_dir_all(&msg_dir);
                return Err(e.into());
            }

            let guessed_mime = mime_guess::from_path(&safe_name)
                .first()
                .map(|m| m.to_string());
            let effective_mime = blob
                .mime
                .as_deref()
                .filter(|m| !m.trim().is_empty() && *m != "application/octet-stream")
                .map(|m| m.to_string())
                .or(guessed_mime)
                .unwrap_or_else(|| "application/octet-stream".to_string());

            records.push(MessageFileRecord {
                id: file_id,
                name: safe_name,
                size: blob.data.len() as u64,
                previewable: is_previewable_mime(&effective_mime),
                source_path: disk_path.to_string_lossy().to_string(),
            });
        }

        let item = MessageItem {
            id: msg_id.clone(),
            content: text,
            created_at: Utc::now().timestamp_millis(),
            sender,
            attachments: records.iter().map(MessageFileDto::from).collect(),
        };

        if let Some(ref store) = self.store {
            if let Err(e) = store.insert_message(&item, &records) {
                let _ = std::fs::remove_dir_all(&msg_dir);
                return Err(e);
            }
        }

        {
            let mut fp = self.file_paths.write().expect("file_paths lock poisoned");
            for rec in records {
                fp.insert((msg_id.clone(), rec.id), PathBuf::from(rec.source_path));
            }
        }
        {
            let mut guard = self.messages.write().expect("messages lock poisoned");
            guard.insert(0, item.clone());
        }

        let _ = self.updates_tx.send(());
        Ok(item)
    }

    pub fn delete_message(&self, id: &str) -> AppResult<()> {
        if let Some(ref store) = self.store {
            store.delete_message(id)?;
        }

        {
            let mut guard = self.messages.write().expect("messages lock poisoned");
            guard.retain(|m| m.id != id);
        }
        {
            let mut fp = self.file_paths.write().expect("file_paths lock poisoned");
            fp.retain(|(mid, _), _| mid != id);
        }
        let msg_dir = self.attachments_dir.join(id);
        if msg_dir.exists() {
            let _ = std::fs::remove_dir_all(&msg_dir);
        }

        let _ = self.updates_tx.send(());
        Ok(())
    }

    pub fn clear_messages(&self) -> AppResult<()> {
        if let Some(ref store) = self.store {
            store.clear_messages()?;
        }

        {
            let mut guard = self.messages.write().expect("messages lock poisoned");
            guard.clear();
        }
        {
            let mut fp = self.file_paths.write().expect("file_paths lock poisoned");
            fp.clear();
        }
        if self.attachments_dir.exists() {
            let _ = std::fs::remove_dir_all(&self.attachments_dir);
        }

        let _ = self.updates_tx.send(());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_base64_and_sanitize() {
        let decoded = decode_base64("SGVsbG8sIHdvcmxkIQ==").unwrap();
        assert_eq!(decoded, b"Hello, world!");
        assert_eq!(decode_base64("").unwrap(), Vec::<u8>::new());
        assert!(decode_base64("abc").is_err());

        assert_eq!(sanitize_blob_name("../a/b/test.png", None), "test.png");
        assert_eq!(sanitize_blob_name("", Some("image/png")), "pasted.png");
        assert_eq!(sanitize_blob_name("...", Some("image/jpeg")), "pasted.jpg");
    }

    #[test]
    fn test_push_blobs_and_cleanup() {
        let tmp = tempfile::tempdir().unwrap();
        let mgr = MessageManager::with_attachments_dir(None, tmp.path().to_path_buf()).unwrap();
        let item = mgr
            .push_blobs_from(
                Some("截图".into()),
                vec![IncomingBlob {
                    name: "screenshot.png".into(),
                    mime: Some("image/png".into()),
                    data: vec![1, 2, 3, 4],
                }],
                "desktop".into(),
            )
            .unwrap();

        assert_eq!(item.attachments.len(), 1);
        assert!(item.attachments[0].previewable);
        let path = mgr
            .resolve_file(&item.id, &item.attachments[0].id)
            .unwrap();
        assert!(path.exists());
        assert_eq!(std::fs::read(&path).unwrap(), vec![1, 2, 3, 4]);

        mgr.delete_message(&item.id).unwrap();
        assert!(!path.exists());
        assert!(!tmp.path().join(&item.id).exists());
    }
}
