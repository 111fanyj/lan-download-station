use crate::error::{AppError, AppResult};
use crate::storage::sqlite::SqliteStore;
use chrono::Utc;
use dashmap::DashMap;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharePermission {
    ReadOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareStatus {
    Active,
    Paused,
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareRoot {
    pub source_path: PathBuf,
    pub virtual_name: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Share {
    pub id: String,
    pub token: String,
    pub token_hash: String,
    pub display_name: String,
    pub roots: Vec<ShareRoot>,
    pub permission: SharePermission,
    pub is_public_listed: bool,
    pub pin_hash: Option<String>,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub max_downloads: Option<u64>,
    pub download_count: u64,
    pub downloaded_bytes: u64,
    pub status: ShareStatus,
    pub total_files: Option<u64>,
    pub total_bytes: Option<u64>,
}

impl Share {
    pub fn is_accessible(&self) -> bool {
        if self.status != ShareStatus::Active {
            return false;
        }
        if let Some(exp) = self.expires_at {
            if Utc::now().timestamp() > exp {
                return false;
            }
        }
        if let Some(max) = self.max_downloads {
            if self.download_count >= max {
                return false;
            }
        }
        true
    }

    pub fn is_single_file(&self) -> bool {
        self.roots.len() == 1 && !self.roots[0].is_dir
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareSummaryDto {
    pub id: String,
    pub token: String,
    pub display_name: String,
    pub roots: Vec<ShareRoot>,
    pub is_public_listed: bool,
    pub has_pin: bool,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub max_downloads: Option<u64>,
    pub download_count: u64,
    pub downloaded_bytes: u64,
    pub status: ShareStatus,
    pub total_files: Option<u64>,
    pub total_bytes: Option<u64>,
    pub active_transfers: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferStatus {
    Active,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferSessionDto {
    pub id: String,
    pub share_id: String,
    pub remote_addr: String,
    pub file_name: String,
    pub bytes_total: u64,
    pub bytes_sent: u64,
    pub speed_bps: u64,
    pub started_at: i64,
    pub status: TransferStatus,
}

pub struct LiveTransfer {
    pub id: String,
    pub share_id: String,
    pub remote_addr: String,
    pub file_name: String,
    pub bytes_total: u64,
    pub bytes_sent: AtomicU64,
    pub prev_bytes_sent: AtomicU64,
    pub speed_bps: AtomicU64,
    pub started_at: i64,
    pub status: RwLock<TransferStatus>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateShareInput {
    pub paths: Vec<String>,
    pub display_name: Option<String>,
    pub is_public_listed: Option<bool>,
    pub pin: Option<String>,
    pub expires_in_seconds: Option<i64>,
    pub max_downloads: Option<u64>,
}

pub struct ShareManager {
    shares: RwLock<Vec<Share>>,
    token_index: DashMap<String, String>, // token_hash -> share_id
    transfers: DashMap<String, Arc<LiveTransfer>>,
    stats_cancellers: DashMap<String, Arc<AtomicBool>>,
    store: Option<Arc<SqliteStore>>,
}

impl ShareManager {
    pub fn new(store: Option<Arc<SqliteStore>>) -> AppResult<Self> {
        let initial_shares = if let Some(ref s) = store {
            s.load_shares()?
        } else {
            Vec::new()
        };

        let token_index = DashMap::new();
        for sh in &initial_shares {
            token_index.insert(sh.token_hash.clone(), sh.id.clone());
        }

        Ok(Self {
            shares: RwLock::new(initial_shares),
            token_index,
            transfers: DashMap::new(),
            stats_cancellers: DashMap::new(),
            store,
        })
    }

    pub fn hash_value(val: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(val.as_bytes());
        hex::encode(hasher.finalize())
    }

    fn generate_token(&self) -> String {
        const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
        let mut rng = rand::thread_rng();
        loop {
            let mut out = String::with_capacity(4);
            for _ in 0..4 {
                let idx = (rng.next_u32() as usize) % ALPHABET.len();
                out.push(ALPHABET[idx] as char);
            }
            let hash = Self::hash_value(&out);
            if !self.token_index.contains_key(&hash) {
                return out;
            }
        }
    }

    fn deduplicate_virtual_name(used: &mut HashSet<String>, raw_name: &str, is_dir: bool) -> String {
        let base = if raw_name.is_empty() {
            "item".to_string()
        } else {
            raw_name.to_string()
        };
        if used.insert(base.clone()) {
            return base;
        }
        let (stem, ext) = if !is_dir {
            match base.rsplit_once('.') {
                Some((s, e)) if !s.is_empty() => (s.to_string(), Some(e.to_string())),
                _ => (base.clone(), None),
            }
        } else {
            (base.clone(), None)
        };
        let mut idx = 1usize;
        loop {
            let candidate = match &ext {
                Some(e) => format!("{stem} ({idx}).{e}"),
                None => format!("{stem} ({idx})"),
            };
            if used.insert(candidate.clone()) {
                return candidate;
            }
            idx += 1;
        }
    }

    pub fn create_share(self: &Arc<Self>, input: CreateShareInput) -> AppResult<ShareSummaryDto> {
        if input.paths.is_empty() {
            return Err(AppError::InvalidInput("至少选择一个文件或文件夹".into()));
        }

        if let Some(ref pin) = input.pin {
            let trimmed = pin.trim();
            if !trimmed.is_empty() && (trimmed.len() < 4 || trimmed.len() > 8) {
                return Err(AppError::InvalidInput("PIN 码长度需为 4–8 位".into()));
            }
        }

        let mut used_names = HashSet::new();
        let mut roots = Vec::with_capacity(input.paths.len());

        for p in &input.paths {
            let path = PathBuf::from(p);
            let meta = std::fs::symlink_metadata(&path).map_err(|_| {
                AppError::NotFound(format!("路径不存在或无法访问: {}", path.display()))
            })?;
            if meta.file_type().is_symlink() {
                return Err(AppError::PathSecurity("不允许直接分享符号链接".into()));
            }
            let canonical = std::fs::canonicalize(&path)?;
            let is_dir = meta.is_dir();
            let raw_name = canonical
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "shared".to_string());
            let virtual_name = Self::deduplicate_virtual_name(&mut used_names, &raw_name, is_dir);
            roots.push(ShareRoot {
                source_path: canonical,
                virtual_name,
                is_dir,
            });
        }

        let display_name = input
            .display_name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if roots.len() == 1 {
                    roots[0].virtual_name.clone()
                } else {
                    format!("{} 等 {} 项", roots[0].virtual_name, roots.len())
                }
            });

        let token = self.generate_token();
        let token_hash = Self::hash_value(&token);
        let pin_hash = input
            .pin
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(Self::hash_value);

        let now = Utc::now().timestamp();
        let expires_at = input
            .expires_in_seconds
            .filter(|&s| s > 0)
            .map(|s| now + s);

        let share = Share {
            id: Uuid::new_v4().to_string(),
            token,
            token_hash: token_hash.clone(),
            display_name,
            roots: roots.clone(),
            permission: SharePermission::ReadOnly,
            is_public_listed: input.is_public_listed.unwrap_or(false),
            pin_hash,
            created_at: now,
            expires_at,
            max_downloads: input.max_downloads.filter(|&v| v > 0),
            download_count: 0,
            downloaded_bytes: 0,
            status: ShareStatus::Active,
            total_files: None,
            total_bytes: None,
        };

        if let Some(ref store) = self.store {
            store.upsert_share(&share)?;
        }

        self.token_index.insert(token_hash, share.id.clone());
        let share_id = share.id.clone();

        {
            let mut guard = self.shares.write().expect("shares lock poisoned");
            guard.insert(0, share.clone());
        }

        // Compute file count and total size asynchronously so UI stays instant.
        self.spawn_stats_worker(share_id, roots);

        Ok(self.to_summary(&share))
    }

    fn spawn_stats_worker(self: &Arc<Self>, share_id: String, roots: Vec<ShareRoot>) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.stats_cancellers.insert(share_id.clone(), cancel.clone());
        let mgr = Arc::clone(self);

        tokio::task::spawn_blocking(move || {
            let mut files: u64 = 0;
            let mut bytes: u64 = 0;
            let mut stack: Vec<PathBuf> = roots.into_iter().map(|r| r.source_path).collect();

            while let Some(path) = stack.pop() {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if meta.file_type().is_symlink() {
                    continue;
                }
                if meta.is_file() {
                    files += 1;
                    bytes += meta.len();
                } else if meta.is_dir() {
                    if let Ok(entries) = std::fs::read_dir(&path) {
                        for entry in entries.flatten() {
                            stack.push(entry.path());
                        }
                    }
                }
            }

            if cancel.load(Ordering::Relaxed) {
                return;
            }

            let mut updated = None;
            {
                let mut guard = mgr.shares.write().expect("shares lock poisoned");
                if let Some(sh) = guard.iter_mut().find(|s| s.id == share_id) {
                    sh.total_files = Some(files);
                    sh.total_bytes = Some(bytes);
                    updated = Some(sh.clone());
                }
            }
            if let (Some(sh), Some(ref store)) = (updated, &mgr.store) {
                let _ = store.upsert_share(&sh);
            }
            mgr.stats_cancellers.remove(&share_id);
        });
    }

    pub fn list_shares(&self) -> Vec<ShareSummaryDto> {
        let guard = self.shares.read().expect("shares lock poisoned");
        guard.iter().map(|s| self.to_summary(s)).collect()
    }

    pub fn list_public_shares(&self) -> Vec<Share> {
        let guard = self.shares.read().expect("shares lock poisoned");
        guard
            .iter()
            .filter(|s| s.is_public_listed && s.is_accessible())
            .cloned()
            .collect()
    }

    pub fn get_by_token(&self, token: &str) -> Option<Share> {
        let hash = Self::hash_value(token);
        let share_id = self.token_index.get(&hash)?.clone();
        let guard = self.shares.read().expect("shares lock poisoned");
        guard.iter().find(|s| s.id == share_id).cloned()
    }

    pub fn set_share_status(&self, id: &str, status: ShareStatus) -> AppResult<ShareSummaryDto> {
        if status == ShareStatus::Stopped {
            if let Some((_, cancel)) = self.stats_cancellers.remove(id) {
                cancel.store(true, Ordering::Relaxed);
            }
        }
        let mut updated = None;
        {
            let mut guard = self.shares.write().expect("shares lock poisoned");
            if let Some(sh) = guard.iter_mut().find(|s| s.id == id) {
                sh.status = status;
                updated = Some(sh.clone());
            }
        }
        let sh = updated.ok_or_else(|| AppError::NotFound("分享不存在".into()))?;
        if let Some(ref store) = self.store {
            store.upsert_share(&sh)?;
        }
        Ok(self.to_summary(&sh))
    }

    pub fn delete_share(&self, id: &str) -> AppResult<()> {
        if let Some((_, cancel)) = self.stats_cancellers.remove(id) {
            cancel.store(true, Ordering::Relaxed);
        }
        let removed = {
            let mut guard = self.shares.write().expect("shares lock poisoned");
            if let Some(pos) = guard.iter().position(|s| s.id == id) {
                Some(guard.remove(pos))
            } else {
                None
            }
        };
        if let Some(sh) = removed {
            self.token_index.remove(&sh.token_hash);
            if let Some(ref store) = self.store {
                store.delete_share(id)?;
            }
            Ok(())
        } else {
            Err(AppError::NotFound("分享不存在".into()))
        }
    }

    pub fn record_download_completed(&self, share_id: &str, bytes: u64, increment_count: bool) {
        let mut updated = None;
        {
            let mut guard = self.shares.write().expect("shares lock poisoned");
            if let Some(sh) = guard.iter_mut().find(|s| s.id == share_id) {
                if increment_count {
                    sh.download_count = sh.download_count.saturating_add(1);
                }
                sh.downloaded_bytes = sh.downloaded_bytes.saturating_add(bytes);
                updated = Some(sh.clone());
            }
        }
        if let (Some(sh), Some(ref store)) = (updated, &self.store) {
            let _ = store.upsert_share(&sh);
        }
    }

    pub fn start_transfer(
        &self,
        share_id: &str,
        remote_addr: String,
        file_name: String,
        bytes_total: u64,
    ) -> Arc<LiveTransfer> {
        let transfer = Arc::new(LiveTransfer {
            id: Uuid::new_v4().to_string(),
            share_id: share_id.to_string(),
            remote_addr,
            file_name,
            bytes_total,
            bytes_sent: AtomicU64::new(0),
            prev_bytes_sent: AtomicU64::new(0),
            speed_bps: AtomicU64::new(0),
            started_at: Utc::now().timestamp(),
            status: RwLock::new(TransferStatus::Active),
        });
        self.transfers.insert(transfer.id.clone(), transfer.clone());
        transfer
    }

    pub fn finish_transfer(&self, id: &str, status: TransferStatus) {
        if let Some(t) = self.transfers.get(id) {
            *t.status.write().expect("transfer status lock poisoned") = status;
            t.speed_bps.store(0, Ordering::Relaxed);
        }
    }

    pub fn has_active_transfers(&self) -> bool {
        self.transfers.iter().any(|entry| {
            *entry.status.read().expect("transfer status lock poisoned") == TransferStatus::Active
        })
    }

    /// Tick speed calculation (called periodically every ~500ms) and return snapshot.
    pub fn snapshot_transfers(&self, interval_ms: u64) -> (Vec<TransferSessionDto>, u64) {
        let mut list = Vec::new();
        let mut total_speed: u64 = 0;
        let factor = if interval_ms > 0 { 1000.0 / interval_ms as f64 } else { 2.0 };

        for entry in self.transfers.iter() {
            let t = entry.value();
            let status = *t.status.read().expect("transfer status lock poisoned");
            let sent = t.bytes_sent.load(Ordering::Relaxed);
            let prev = t.prev_bytes_sent.swap(sent, Ordering::Relaxed);
            let speed = if status == TransferStatus::Active {
                let delta = sent.saturating_sub(prev);
                let bps = (delta as f64 * factor) as u64;
                t.speed_bps.store(bps, Ordering::Relaxed);
                total_speed = total_speed.saturating_add(bps);
                bps
            } else {
                0
            };

            list.push(TransferSessionDto {
                id: t.id.clone(),
                share_id: t.share_id.clone(),
                remote_addr: t.remote_addr.clone(),
                file_name: t.file_name.clone(),
                bytes_total: t.bytes_total,
                bytes_sent: sent,
                speed_bps: speed,
                started_at: t.started_at,
                status,
            });
        }

        list.sort_by(|a, b| b.started_at.cmp(&a.started_at));
        if list.len() > 100 {
            list.truncate(100);
        }
        (list, total_speed)
    }

    pub fn clear_finished_transfers(&self) {
        self.transfers.retain(|_, t| {
            *t.status.read().expect("transfer status lock poisoned") == TransferStatus::Active
        });
    }

    fn to_summary(&self, sh: &Share) -> ShareSummaryDto {
        let active_transfers = self
            .transfers
            .iter()
            .filter(|e| {
                e.share_id == sh.id
                    && *e.status.read().expect("transfer status lock poisoned")
                        == TransferStatus::Active
            })
            .count();

        ShareSummaryDto {
            id: sh.id.clone(),
            token: sh.token.clone(),
            display_name: sh.display_name.clone(),
            roots: sh.roots.clone(),
            is_public_listed: sh.is_public_listed,
            has_pin: sh.pin_hash.is_some(),
            created_at: sh.created_at,
            expires_at: sh.expires_at,
            max_downloads: sh.max_downloads,
            download_count: sh.download_count,
            downloaded_bytes: sh.downloaded_bytes,
            status: sh.status,
            total_files: sh.total_files,
            total_bytes: sh.total_bytes,
            active_transfers,
        }
    }

    /// Validate a relative virtual path and resolve it to a real filesystem path inside one of the share roots.
    pub fn resolve_virtual_path(share: &Share, raw_rel: &str) -> AppResult<(PathBuf, String)> {
        let rel = sanitize_relative_path(raw_rel)?;
        if rel.is_empty() {
            return Err(AppError::InvalidInput("空路径无法解析为单个文件".into()));
        }

        // Single root optimization: if share has 1 directory root, allow direct relative paths or prefixed virtual_name
        let mut parts = rel.splitn(2, '/');
        let first = parts.next().unwrap_or("");
        let rest = parts.next().unwrap_or("");

        let root = if share.roots.len() == 1 && share.roots[0].is_dir {
            if share.roots[0].virtual_name != first {
                // Allow /f/<subpath> directly inside single dir root
                let candidate = resolve_under_root(&share.roots[0].source_path, &rel)?;
                return Ok((candidate, rel));
            }
            // Disambiguate when a child inside single-dir root has the same name as root.virtual_name
            if rest.is_empty() {
                if let Ok(candidate) = resolve_under_root(&share.roots[0].source_path, &rel) {
                    return Ok((candidate, rel));
                }
            }
            &share.roots[0]
        } else {
            share
                .roots
                .iter()
                .find(|r| r.virtual_name == first)
                .ok_or_else(|| AppError::NotFound("分享条目不存在".into()))?
        };

        if rest.is_empty() {
            // Pointing directly at the root itself
            verify_no_symlink_escape(&root.source_path, &root.source_path)?;
            return Ok((root.source_path.clone(), root.virtual_name.clone()));
        }

        if !root.is_dir {
            return Err(AppError::NotFound("文件不存在".into()));
        }

        let resolved = resolve_under_root(&root.source_path, rest)?;
        Ok((resolved, rel))
    }
}

/// Sanitize and validate a URL path segment sequence.
/// Rejects `\0`, `\`, `..`, `.`, Windows drive prefixes (`C:`), UNC paths, and NTFS ADS (`:`).
pub fn sanitize_relative_path(raw: &str) -> AppResult<String> {
    let decoded = percent_encoding::percent_decode_str(raw)
        .decode_utf8()
        .map_err(|_| AppError::PathSecurity("非法 UTF-8 路径编码".into()))?;

    if decoded.contains('\0') || decoded.contains('\\') {
        return Err(AppError::PathSecurity("路径包含非法字符".into()));
    }

    let trimmed = decoded.trim_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }

    let mut clean_segments = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(AppError::PathSecurity("禁止路径穿越或空段".into()));
        }
        // Reject Windows drive letter (e.g. C:) or NTFS Alternate Data Streams (file.txt:stream)
        if seg.contains(':') {
            return Err(AppError::PathSecurity("禁止包含驱动器或流冒号".into()));
        }
        clean_segments.push(seg);
    }

    Ok(clean_segments.join("/"))
}

fn resolve_under_root(root: &Path, rel: &str) -> AppResult<PathBuf> {
    let mut current = root.to_path_buf();
    for seg in rel.split('/') {
        let candidate = current.join(seg);
        let meta = std::fs::symlink_metadata(&candidate)
            .map_err(|_| AppError::NotFound("文件或目录不存在".into()))?;
        if meta.file_type().is_symlink() {
            return Err(AppError::PathSecurity("默认禁止跟随符号链接".into()));
        }
        current = candidate;
    }
    verify_no_symlink_escape(root, &current)?;
    Ok(current)
}

fn verify_no_symlink_escape(root: &Path, target: &Path) -> AppResult<()> {
    let canon_root = std::fs::canonicalize(root)?;
    let canon_target = std::fs::canonicalize(target)?;
    if !canon_target.starts_with(&canon_root) {
        return Err(AppError::PathSecurity("路径逃逸出分享根目录".into()));
    }
    // Double check no Normal/../RootDir oddities
    for comp in target.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(AppError::PathSecurity("禁止父目录引用".into()));
        }
    }
    Ok(())
}

pub fn is_system_junk_file(name: &str) -> bool {
    matches!(
        name,
        ".DS_Store" | "Thumbs.db" | "desktop.ini" | ".Spotlight-V100" | ".Trashes" | "__MACOSX"
    ) || name.starts_with("._")
}
