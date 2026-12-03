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
    store: Option<Arc<SqliteStore>>,
    updates_tx: broadcast::Sender<()>,
}

impl MessageManager {
    pub fn new(store: Option<Arc<SqliteStore>>) -> AppResult<Self> {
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

        let _ = self.updates_tx.send(());
        Ok(())
    }
}
