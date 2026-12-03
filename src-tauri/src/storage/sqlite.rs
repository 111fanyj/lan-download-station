use crate::error::AppResult;
use crate::messages::{MessageFileDto, MessageFileRecord, MessageItem};
use crate::shares::{Share, SharePermission, ShareRoot, ShareStatus};
use rand::Rng;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

pub fn generate_message_code() -> String {
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    (0..4)
        .map(|_| {
            let idx = rng.gen_range(0..CHARSET.len());
            CHARSET[idx] as char
        })
        .collect()
}

pub fn is_valid_message_code(code: &str) -> bool {
    code.len() == 4
        && code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub preferred_port: u16,
    pub read_buffer_kb: usize,
    pub hide_system_files: bool,
    pub keep_awake_on_transfer: bool,
    pub selected_ip: Option<String>,
    pub theme: String,
    #[serde(default = "generate_message_code")]
    pub message_code: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            preferred_port: 41000,
            read_buffer_kb: 1024, // 1 MB default per stream
            hide_system_files: true,
            keep_awake_on_transfer: true,
            selected_ip: None,
            theme: "system".to_string(),
            message_code: generate_message_code(),
        }
    }
}

pub struct SqliteStore {
    conn: Mutex<Connection>,
}

impl SqliteStore {
    pub fn open(db_path: &Path) -> AppResult<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS shares (
                id TEXT PRIMARY KEY,
                token TEXT NOT NULL,
                token_hash TEXT NOT NULL UNIQUE,
                display_name TEXT NOT NULL,
                roots_json TEXT NOT NULL,
                permission TEXT NOT NULL,
                is_public_listed INTEGER NOT NULL DEFAULT 0,
                pin_hash TEXT,
                created_at INTEGER NOT NULL,
                expires_at INTEGER,
                max_downloads INTEGER,
                download_count INTEGER NOT NULL DEFAULT 0,
                downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL,
                total_files INTEGER,
                total_bytes INTEGER
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                content TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                sender TEXT NOT NULL DEFAULT 'desktop',
                attachments_json TEXT NOT NULL DEFAULT '[]'
            );
            ",
        )?;
        let _ = conn.execute(
            "ALTER TABLE messages ADD COLUMN sender TEXT NOT NULL DEFAULT 'desktop'",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE messages ADD COLUMN attachments_json TEXT NOT NULL DEFAULT '[]'",
            [],
        );
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn load_settings(&self) -> AppResult<AppSettings> {
        let mut loaded = {
            let conn = self.conn.lock().expect("sqlite lock poisoned");
            let mut stmt = conn.prepare("SELECT value FROM settings WHERE key = 'app_settings'")?;
            let mut rows = stmt.query([])?;
            if let Some(row) = rows.next()? {
                let json: String = row.get(0)?;
                serde_json::from_str::<AppSettings>(&json).ok()
            } else {
                None
            }
        };

        if let Some(ref mut parsed) = loaded {
            let normalized = parsed.message_code.trim().to_ascii_lowercase();
            if is_valid_message_code(&normalized) {
                parsed.message_code = normalized;
                return Ok(parsed.clone());
            }
            parsed.message_code = generate_message_code();
            let _ = self.save_settings(parsed);
            return Ok(parsed.clone());
        }

        let def = AppSettings::default();
        let _ = self.save_settings(&def);
        Ok(def)
    }

    pub fn save_settings(&self, settings: &AppSettings) -> AppResult<()> {
        let conn = self.conn.lock().expect("sqlite lock poisoned");
        let json = serde_json::to_string(settings)
            .map_err(|e| crate::error::AppError::Internal(e.to_string()))?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('app_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    pub fn upsert_share(&self, share: &Share) -> AppResult<()> {
        let conn = self.conn.lock().expect("sqlite lock poisoned");
        let roots_json = serde_json::to_string(&share.roots)
            .map_err(|e| crate::error::AppError::Internal(e.to_string()))?;
        let perm = match share.permission {
            SharePermission::ReadOnly => "read_only",
        };
        let status = match share.status {
            ShareStatus::Active => "active",
            ShareStatus::Paused => "paused",
            ShareStatus::Stopped => "stopped",
        };
        conn.execute(
            "INSERT INTO shares (
                id, token, token_hash, display_name, roots_json, permission,
                is_public_listed, pin_hash, created_at, expires_at, max_downloads,
                download_count, downloaded_bytes, status, total_files, total_bytes
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
            ON CONFLICT(id) DO UPDATE SET
                display_name = excluded.display_name,
                roots_json = excluded.roots_json,
                is_public_listed = excluded.is_public_listed,
                pin_hash = excluded.pin_hash,
                expires_at = excluded.expires_at,
                max_downloads = excluded.max_downloads,
                download_count = excluded.download_count,
                downloaded_bytes = excluded.downloaded_bytes,
                status = excluded.status,
                total_files = excluded.total_files,
                total_bytes = excluded.total_bytes",
            params![
                share.id,
                share.token,
                share.token_hash,
                share.display_name,
                roots_json,
                perm,
                share.is_public_listed as i64,
                share.pin_hash,
                share.created_at,
                share.expires_at,
                share.max_downloads.map(|v| v as i64),
                share.download_count as i64,
                share.downloaded_bytes as i64,
                status,
                share.total_files.map(|v| v as i64),
                share.total_bytes.map(|v| v as i64),
            ],
        )?;
        Ok(())
    }

    pub fn load_shares(&self) -> AppResult<Vec<Share>> {
        let conn = self.conn.lock().expect("sqlite lock poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, token, token_hash, display_name, roots_json, permission,
                    is_public_listed, pin_hash, created_at, expires_at, max_downloads,
                    download_count, downloaded_bytes, status, total_files, total_bytes
             FROM shares
             ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let roots_json: String = row.get(4)?;
            let roots: Vec<ShareRoot> = serde_json::from_str(&roots_json).unwrap_or_default();
            let perm_str: String = row.get(5)?;
            let status_str: String = row.get(13)?;
            Ok(Share {
                id: row.get(0)?,
                token: row.get(1)?,
                token_hash: row.get(2)?,
                display_name: row.get(3)?,
                roots,
                permission: match perm_str.as_str() {
                    _ => SharePermission::ReadOnly,
                },
                is_public_listed: row.get::<_, i64>(6)? != 0,
                pin_hash: row.get(7)?,
                created_at: row.get(8)?,
                expires_at: row.get(9)?,
                max_downloads: row.get::<_, Option<i64>>(10)?.map(|v| v as u64),
                download_count: row.get::<_, i64>(11)? as u64,
                downloaded_bytes: row.get::<_, i64>(12)? as u64,
                status: match status_str.as_str() {
                    "active" => ShareStatus::Active,
                    "paused" => ShareStatus::Paused,
                    _ => ShareStatus::Stopped,
                },
                total_files: row.get::<_, Option<i64>>(14)?.map(|v| v as u64),
                total_bytes: row.get::<_, Option<i64>>(15)?.map(|v| v as u64),
            })
        })?;

        let mut list = Vec::new();
        for item in rows {
            list.push(item?);
        }
        Ok(list)
    }

    pub fn delete_share(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("sqlite lock poisoned");
        conn.execute("DELETE FROM shares WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn insert_message(
        &self,
        msg: &MessageItem,
        records: &[MessageFileRecord],
    ) -> AppResult<()> {
        let conn = self.conn.lock().expect("sqlite lock poisoned");
        let attachments_json = serde_json::to_string(records)
            .map_err(|e| crate::error::AppError::Internal(e.to_string()))?;
        conn.execute(
            "INSERT INTO messages (id, content, created_at, sender, attachments_json) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![msg.id, msg.content, msg.created_at, msg.sender, attachments_json],
        )?;
        Ok(())
    }

    pub fn load_messages_with_files(&self) -> AppResult<Vec<(MessageItem, Vec<MessageFileRecord>)>> {
        let conn = self.conn.lock().expect("sqlite lock poisoned");
        let mut stmt = conn.prepare(
            "SELECT id, content, created_at, sender, attachments_json FROM messages ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let att_json: String = row.get(4)?;
            let records: Vec<MessageFileRecord> =
                serde_json::from_str(&att_json).unwrap_or_default();
            let attachments = records.iter().map(MessageFileDto::from).collect();
            Ok((
                MessageItem {
                    id: row.get(0)?,
                    content: row.get(1)?,
                    created_at: row.get(2)?,
                    sender: row.get(3)?,
                    attachments,
                },
                records,
            ))
        })?;
        let mut list = Vec::new();
        for item in rows {
            list.push(item?);
        }
        Ok(list)
    }

    pub fn delete_message(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().expect("sqlite lock poisoned");
        conn.execute("DELETE FROM messages WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_messages(&self) -> AppResult<()> {
        let conn = self.conn.lock().expect("sqlite lock poisoned");
        conn.execute("DELETE FROM messages", [])?;
        Ok(())
    }
}
