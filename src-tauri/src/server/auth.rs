use crate::shares::{Share, ShareManager};
use axum::http::{header, HeaderMap};
use dashmap::DashMap;
use std::time::{Duration, Instant};

const MAX_PIN_ATTEMPTS: u32 = 5;
const LOCKOUT_DURATION: Duration = Duration::from_secs(60);
pub const MESSAGE_COOKIE_NAME: &str = "lds_msg_auth";
pub const MESSAGE_LOCK_KEY: &str = "__messages__";

struct AttemptRecord {
    failures: u32,
    locked_until: Option<Instant>,
}

pub struct PinAuthGuard {
    attempts: DashMap<(String, String), AttemptRecord>,
    server_secret: String,
}

impl PinAuthGuard {
    pub fn new() -> Self {
        Self {
            attempts: DashMap::new(),
            server_secret: uuid::Uuid::new_v4().to_string(),
        }
    }

    pub fn is_locked(&self, client_ip: &str, share_id: &str) -> bool {
        let key = (client_ip.to_string(), share_id.to_string());
        if let Some(mut entry) = self.attempts.get_mut(&key) {
            if let Some(until) = entry.locked_until {
                if Instant::now() < until {
                    return true;
                }
                entry.failures = 0;
                entry.locked_until = None;
            }
        }
        false
    }

    pub fn record_failure(&self, client_ip: &str, share_id: &str) {
        let key = (client_ip.to_string(), share_id.to_string());
        let mut entry = self.attempts.entry(key).or_insert(AttemptRecord {
            failures: 0,
            locked_until: None,
        });
        entry.failures += 1;
        if entry.failures >= MAX_PIN_ATTEMPTS {
            entry.locked_until = Some(Instant::now() + LOCKOUT_DURATION);
        }
    }

    pub fn record_success(&self, client_ip: &str, share_id: &str) {
        self.attempts
            .remove(&(client_ip.to_string(), share_id.to_string()));
    }

    pub fn expected_cookie_value(&self, share: &Share) -> String {
        let pin_hash = share.pin_hash.as_deref().unwrap_or("");
        ShareManager::hash_value(&format!("{}:{}:{}", self.server_secret, share.id, pin_hash))
    }

    pub fn cookie_name(share_id: &str) -> String {
        format!("lds_pin_{}", &share_id[..share_id.len().min(8)])
    }

    pub fn expected_message_cookie_value(&self, message_code: &str) -> String {
        ShareManager::hash_value(&format!("{}:msg:{}", self.server_secret, message_code))
    }

    pub fn is_message_authorized(&self, headers: &HeaderMap, message_code: &str) -> bool {
        let expected = self.expected_message_cookie_value(message_code);
        let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) else {
            return false;
        };
        for part in cookie_hdr.split(';') {
            if let Some((k, v)) = part.trim().split_once('=') {
                if k.trim() == MESSAGE_COOKIE_NAME && v.trim() == expected {
                    return true;
                }
            }
        }
        false
    }

    pub fn is_authorized(&self, headers: &HeaderMap, share: &Share) -> bool {
        if share.pin_hash.is_none() {
            return true;
        }
        let target_name = Self::cookie_name(&share.id);
        let expected = self.expected_cookie_value(share);

        let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) else {
            return false;
        };

        for part in cookie_hdr.split(';') {
            if let Some((k, v)) = part.trim().split_once('=') {
                if k.trim() == target_name && v.trim() == expected {
                    return true;
                }
            }
        }
        false
    }
}
