use crate::error::{AppError, AppResult};
use crate::storage::sqlite::SqliteStore;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, RwLock};
use tokio::sync::broadcast;
use uuid::Uuid;

const MAX_MESSAGE_BYTES: usize = 256 * 1024;

fn default_sender() -> String {
    "desktop".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageItem {
    pub id: String,
    pub content: String,
    pub created_at: i64,
    #[serde(default = "default_sender")]
    pub sender: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageStreamSnapshot {
    pub messages: Vec<MessageItem>,
}

pub struct MessageManager {
    messages: RwLock<Vec<MessageItem>>,
    store: Option<Arc<SqliteStore>>,
    updates_tx: broadcast::Sender<()>,
}

impl MessageManager {
    pub fn new(store: Option<Arc<SqliteStore>>) -> AppResult<Self> {
        let initial = match store {
            Some(ref s) => s.load_messages()?,
            None => Vec::new(),
        };
        let (updates_tx, _) = broadcast::channel(64);
        Ok(Self {
            messages: RwLock::new(initial),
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
        };

        if let Some(ref store) = self.store {
            store.insert_message(&item)?;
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

        let _ = self.updates_tx.send(());
        Ok(())
    }
}
