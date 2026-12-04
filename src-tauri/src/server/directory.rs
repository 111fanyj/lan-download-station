use crate::error::AppResult;
use crate::messages::MessageItem;
use crate::shares::manager::{is_system_junk_file, sanitize_relative_path};
use crate::shares::{Share, ShareManager};
use chrono::{Local, TimeZone};
use percent_encoding::{utf8_percent_encode, AsciiSet, CONTROLS};
use serde::Serialize;
use std::time::UNIX_EPOCH;

const PATH_ENCODE_SET: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'`')
    .add(b'{')
    .add(b'}')
    .add(b'&')
    .add(b'+');

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryEntryDto {
    pub name: String,
    pub rel_path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified_at: i64,
    pub mime: String,
    pub previewable: bool,
}

fn is_previewable(mime: &str) -> bool {
    (mime.starts_with("image/") && !mime.contains("svg"))
        || mime.starts_with("video/")
        || mime.starts_with("audio/")
        || mime == "application/pdf"
        || mime == "text/plain"
}

pub fn list_directory_entries(
    share: &Share,
    raw_rel: &str,
    hide_system_files: bool,
) -> AppResult<(String, Vec<DirectoryEntryDto>)> {
    let rel = sanitize_relative_path(raw_rel)?;
    let mut items = Vec::new();

    if rel.is_empty() && share.roots.len() > 1 {
        for root in &share.roots {
            let Ok(meta) = std::fs::symlink_metadata(&root.source_path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            let modified_at = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let mime = if root.is_dir {
                "inode/directory".to_string()
            } else {
                mime_guess::from_path(&root.source_path)
                    .first_or_octet_stream()
                    .to_string()
            };
            items.push(DirectoryEntryDto {
                name: root.virtual_name.clone(),
                rel_path: root.virtual_name.clone(),
                is_dir: root.is_dir,
                size: if root.is_dir { 0 } else { meta.len() },
                modified_at,
                previewable: !root.is_dir && is_previewable(&mime),
                mime,
            });
        }
        sort_entries(&mut items);
        return Ok((rel, items));
    }

    let target_dir = if rel.is_empty() {
        share.roots[0].source_path.clone()
    } else {
        let (resolved, _) = ShareManager::resolve_virtual_path(share, &rel)?;
        resolved
    };

    if !target_dir.is_dir() {
        return Ok((rel, items));
    }

    let rd = std::fs::read_dir(&target_dir)?;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if hide_system_files && is_system_junk_file(&name) {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let is_dir = meta.is_dir();
        let child_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let modified_at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let mime = if is_dir {
            "inode/directory".to_string()
        } else {
            mime_guess::from_path(entry.path())
                .first_or_octet_stream()
                .to_string()
        };
        items.push(DirectoryEntryDto {
            name,
            rel_path: child_rel,
            is_dir,
            size: if is_dir { 0 } else { meta.len() },
            modified_at,
            previewable: !is_dir && is_previewable(&mime),
            mime,
        });
    }

    sort_entries(&mut items);
    Ok((rel, items))
}

fn sort_entries(items: &mut [DirectoryEntryDto]) {
    items.sort_by(|a, b| {
        b.modified_at
            .cmp(&a.modified_at)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn encode_url_path(rel: &str) -> String {
    rel.split('/')
        .map(|seg| utf8_percent_encode(seg, PATH_ENCODE_SET).to_string())
        .collect::<Vec<_>>()
        .join("/")
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes as f64;
    let mut idx = 0usize;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}

fn format_time(ts: i64) -> String {
    if ts <= 0 {
        return "-".to_string();
    }
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "-".to_string())
}

fn file_ext_label(is_dir: bool, name: &str) -> String {
    if is_dir {
        return String::new();
    }
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

const COMMON_CSS: &str = r#"
:root { color-scheme: light dark; --bg: #f4f6fa; --card: #ffffff; --sub: #f8fafc; --text: #111827; --muted: #6b7280; --border: #e5e7eb; --accent: #2563eb; --accent-fg: #ffffff; }
@media (prefers-color-scheme: dark) {
  :root { --bg: #0b1120; --card: #111827; --sub: #1e293b; --text: #f3f4f6; --muted: #9ca3af; --border: #1f2937; --accent: #3b82f6; --accent-fg: #ffffff; }
}
* { box-sizing: border-box; }
body { margin: 0; font-family: system-ui, -apple-system, "PingFang SC", "Microsoft YaHei", sans-serif; background: var(--bg); color: var(--text); line-height: 1.4; }
.wrap { width: 100%; margin: 0; padding: 12px 16px 36px; }
.card { background: var(--card); border: 1px solid var(--border); border-radius: 12px; padding: 14px; }
.header { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 10px; margin-bottom: 10px; }
.title { font-size: 16px; font-weight: 700; margin: 0; word-break: break-all; }
.muted { color: var(--muted); font-size: 12px; }
.btn { display: inline-flex; align-items: center; justify-content: center; gap: 4px; padding: 6px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--card); color: var(--text); text-decoration: none; font-size: 12px; font-weight: 500; cursor: pointer; }
.btn:hover { background: var(--sub); }
.btn-primary { background: var(--accent); color: var(--accent-fg); border-color: var(--accent); }
.btn-primary:hover { opacity: .92; background: var(--accent); }
.btn-active { background: var(--sub); border-color: var(--accent); color: var(--accent); }
.toolbar { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 10px; align-items: center; }
.search { flex: 1; min-width: 140px; padding: 6px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg); color: var(--text); font-size: 13px; }
.select { padding: 6px 8px; border-radius: 8px; border: 1px solid var(--border); background: var(--bg); color: var(--text); font-size: 12px; }
.crumbs { display: flex; flex-wrap: wrap; gap: 6px; font-size: 12px; margin-bottom: 8px; color: var(--muted); }
.crumbs a { color: var(--accent); text-decoration: none; }

/* Compact icon-free Grid view (default) */
.items { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 8px; }
.item { position: relative; display: flex; flex-direction: column; justify-content: space-between; gap: 6px; padding: 10px 12px; border: 1px solid var(--border); border-radius: 10px; background: var(--sub); min-width: 0; }
.item:hover { border-color: var(--accent); }
.item-top { display: flex; align-items: flex-start; gap: 6px; min-width: 0; }
.item-check { width: 15px; height: 15px; accent-color: var(--accent); flex-shrink: 0; margin-top: 2px; cursor: pointer; }
.item-link { flex: 1; min-width: 0; color: var(--text); text-decoration: none; font-size: 13px; font-weight: 500; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 3; -webkit-box-orient: vertical; word-break: break-word; line-height: 1.35; }
.item-link:hover { color: var(--accent); }
.dir-tag { color: var(--accent); font-weight: 600; margin-right: 4px; font-size: 11px; }
.item-bottom { display: flex; align-items: center; justify-content: space-between; gap: 6px; }
.item-meta { color: var(--muted); font-size: 11px; white-space: nowrap; font-variant-numeric: tabular-nums; overflow: hidden; text-overflow: ellipsis; }
.item-time { display: none; }
.item-actions { display: flex; gap: 4px; flex-shrink: 0; }
.mini-btn { padding: 2px 7px; border-radius: 6px; border: 1px solid var(--border); background: var(--card); color: var(--text); text-decoration: none; font-size: 11px; }
.mini-btn:hover { border-color: var(--accent); color: var(--accent); }

/* Compact List view mode - responsive multi-column full-width */
.items.is-list { display: grid; grid-template-columns: repeat(auto-fill, minmax(480px, 1fr)); gap: 0 20px; border-top: 1px solid var(--border); }
.items.is-list .item { flex-direction: row; align-items: center; border: none; border-bottom: 1px solid var(--border); border-radius: 0; background: transparent; padding: 8px 6px; gap: 8px; }
.items.is-list .item:hover { background: rgba(127,127,127,.06); }
.items.is-list .item-top { flex: 1; align-items: center; }
.items.is-list .item-check { margin-top: 0; }
.items.is-list .item-link { -webkit-line-clamp: 2; }
.items.is-list .item-bottom { gap: 8px; flex-shrink: 0; }
.items.is-list .item-time { display: inline; width: 102px; text-align: right; }
.items.is-list .item-size { width: 56px; text-align: right; }

/* Portal list */
.list { display: flex; flex-direction: column; border-top: 1px solid var(--border); }
.row { display: flex; align-items: center; gap: 10px; padding: 9px 4px; border-bottom: 1px solid var(--border); }
.name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); text-decoration: none; font-weight: 500; }

@media (max-width: 560px) {
  .wrap { padding: 10px 10px 32px; }
  .items { grid-template-columns: repeat(auto-fill, minmax(156px, 1fr)); gap: 6px; }
  .items.is-list { grid-template-columns: 1fr; }
  .item { padding: 8px; }
  .items.is-list .item-time { display: none; }
  .items.is-list .item-size { width: auto; }
}

.page-shell { width: 100%; }
.page-shell.is-split { display: grid; grid-template-columns: minmax(0, 2fr) minmax(0, 1fr); gap: 12px; align-items: stretch; height: 100vh; padding: 12px 16px; }
.page-shell.is-split .wrap { max-width: none !important; margin: 0 !important; padding: 0 !important; min-width: 0; min-height: 0; overflow-y: auto; }
.split-msg-pane { display: none; flex-direction: column; min-width: 0; min-height: 0; padding: 0; overflow: hidden; }
.page-shell.is-split .split-msg-pane { display: flex; }
.split-msg-pane iframe { width: 100%; height: 100%; border: 0; flex: 1; background: var(--bg); }
@media (max-width: 768px) {
  .page-shell.is-split { grid-template-columns: 1fr; height: auto; padding: 10px; }
  .page-shell.is-split .split-msg-pane { height: 60vh; }
}
"#;

const SPLIT_MSG_CHECKBOX: &str = r#"<label class="btn js-split-label" style="gap:5px;"><input type="checkbox" class="js-msg-split" style="margin:0;"> 消息流 (2:1)</label>"#;

const SPLIT_MSG_PANE_AND_SCRIPT: &str = r#"<div class="card split-msg-pane"><iframe id="msg-split-frame" title="消息流"></iframe></div></div>
<script>
(function(){
  var shell = document.getElementById('page-shell');
  var frame = document.getElementById('msg-split-frame');
  var box = document.querySelector('.js-msg-split');
  var lbl = document.querySelector('.js-split-label');
  if (window.self !== window.top) {
    if (lbl) lbl.style.display = 'none';
    return;
  }
  function applyMsgSplit(on) {
    if (!shell) return;
    if (on) {
      shell.classList.add('is-split');
      if (frame && !frame.getAttribute('src')) {
        frame.setAttribute('src', '/messages?embed=1');
      }
    } else {
      shell.classList.remove('is-split');
    }
    if (box) box.checked = !!on;
    try { localStorage.setItem('lds_file_msg_split', on ? '1' : '0'); } catch(e) {}
  }
  try {
    if (localStorage.getItem('lds_file_msg_split') === '1') applyMsgSplit(true);
  } catch(e) {}
  if (box) {
    box.addEventListener('change', function(){ applyMsgSplit(box.checked); });
  }
})();
</script>"#;

pub fn render_portal_html(public_shares: &[Share]) -> String {
    let mut rows = String::new();
    if public_shares.is_empty() {
        rows.push_str("<p class=\"muted\">当前没有公开列出的分享，请使用完整分享链接或扫码访问。</p>");
    } else {
        for sh in public_shares {
            let name = html_escape(&sh.display_name);
            let url = format!("/{}", html_escape(&sh.token));
            let lock = if sh.pin_hash.is_some() { " · PIN" } else { "" };
            rows.push_str(&format!(
                "<div class=\"row\"><a class=\"name\" href=\"{url}\">{name}</a><span class=\"muted\">{lock}</span><a class=\"btn btn-primary\" href=\"{url}\">打开</a></div>"
            ));
        }
    }

    format!(
        "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>LAN Download Station</title><style>{COMMON_CSS}</style></head><body><div class=\"page-shell\" id=\"page-shell\"><div class=\"wrap\"><div class=\"card\"><div class=\"header\"><div><h1 class=\"title\">LAN Download Station</h1><span class=\"muted\">局域网高速文件分发</span></div><div style=\"display:flex;gap:8px;flex-wrap:wrap;align-items:center;\">{SPLIT_MSG_CHECKBOX}<a class=\"btn btn-primary\" href=\"/messages\">消息流</a></div></div><div class=\"list\">{rows}</div></div></div>{SPLIT_MSG_PANE_AND_SCRIPT}</body></html>"
    )
}

pub fn render_messages_auth_html() -> String {
    format!(
        r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>消息流验证 - LAN Download Station</title><style>{COMMON_CSS}</style></head><body>
<div class="wrap" style="max-width:380px;margin-top:36px;">
  <div class="card">
    <h1 class="title" style="margin-bottom:6px;">消息流访问验证</h1>
    <p class="muted" style="margin-top:0;">请输入 4 位小写字母或数字访问码</p>
    <form id="auth-form" style="display:flex;flex-direction:column;gap:10px;">
      <input class="search" id="code-input" type="text" maxlength="4" minlength="4" pattern="[a-z0-9]{{4}}" autocomplete="off" autocapitalize="none" spellcheck="false" placeholder="输入 4 位访问码" required autofocus style="letter-spacing:2px;font-family:ui-monospace,monospace;">
      <button class="btn btn-primary" type="submit" id="auth-submit">验证并打开</button>
    </form>
    <p id="auth-err" style="color:#ef4444;font-size:13px;margin:8px 0 0;display:none;"></p>
    <div id="back-wrap" style="margin-top:12px;"><a class="btn" href="/">返回文件分享</a></div>
  </div>
</div>
<script>
(function() {{
  if (window.self !== window.top) {{
    var bw = document.getElementById('back-wrap');
    if (bw) bw.style.display = 'none';
  }}
  var input = document.getElementById('code-input');
  var form = document.getElementById('auth-form');
  var errEl = document.getElementById('auth-err');
  if (input) {{
    input.addEventListener('input', function() {{
      input.value = input.value.toLowerCase().replace(/[^a-z0-9]/g, '').slice(0, 4);
    }});
  }}
  if (form) {{
    form.addEventListener('submit', function(e) {{
      e.preventDefault();
      var code = input ? input.value.trim().toLowerCase() : '';
      if (errEl) errEl.style.display = 'none';
      fetch('/messages/auth', {{
        method: 'POST',
        headers: {{ 'Content-Type': 'application/json' }},
        body: JSON.stringify({{ code: code }})
      }})
      .then(function(r) {{
        if (r.ok) {{
          window.location.reload();
          return null;
        }}
        return r.json().catch(function() {{ return {{ error: '验证失败' }}; }});
      }})
      .then(function(data) {{
        if (data && data.error && errEl) {{
          errEl.textContent = data.error;
          errEl.style.display = 'block';
        }}
      }})
      .catch(function() {{
        if (errEl) {{
          errEl.textContent = '网络请求失败';
          errEl.style.display = 'block';
        }}
      }});
    }});
  }}
}})();
</script></body></html>"#
    )
}

pub fn render_messages_html(initial_messages: &[MessageItem]) -> String {
    let raw_json = serde_json::to_string(initial_messages).unwrap_or_else(|_| "[]".to_string());
    let safe_json = raw_json
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026");

    format!(
        r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>消息流 - LAN Download Station</title><style>{COMMON_CSS}
.msg-wrap {{ max-width: 820px; margin: 0 auto; }}
.msg-wrap.is-split {{ max-width: none; width: 100%; display: grid; grid-template-columns: minmax(0, 2fr) minmax(0, 1fr); gap: 12px; align-items: stretch; height: 100vh; padding: 12px 16px; }}
.split-files {{ display: none; flex-direction: column; min-width: 0; min-height: 0; padding: 0; overflow: hidden; }}
.msg-wrap.is-split .split-files {{ display: flex; }}
.split-files iframe {{ width: 100%; height: 100%; border: 0; flex: 1; background: var(--bg); }}
.msg-wrap.is-split .msg-pane {{ display: flex; flex-direction: column; min-width: 0; min-height: 0; overflow: hidden; }}
.msg-wrap.is-split .msg-list {{ flex: 1; overflow-y: auto; padding-right: 2px; }}
.msg-wrap.is-split .link-files {{ display: none; }}
@media (max-width: 768px) {{
  .msg-wrap.is-split {{ grid-template-columns: 1fr; height: auto; padding: 10px; }}
  .msg-wrap.is-split .split-files {{ height: 60vh; }}
  .msg-wrap.is-split .msg-pane {{ overflow: visible; }}
  .msg-wrap.is-split .msg-list {{ overflow-y: visible; }}
}}
.msg-status {{ display: inline-flex; align-items: center; gap: 6px; padding: 4px 10px; border-radius: 999px; border: 1px solid var(--border); font-size: 12px; color: var(--muted); }}
.msg-dot {{ width: 8px; height: 8px; border-radius: 50%; background: #9ca3af; }}
.msg-dot.live {{ background: #10b981; }}
.msg-dot.warn {{ background: #f59e0b; }}
.msg-list {{ display: flex; flex-direction: column; gap: 10px; margin-top: 12px; }}
.msg-card {{ border: 1px solid var(--border); border-radius: 10px; background: var(--sub); padding: 12px; display: flex; flex-direction: column; gap: 8px; }}
.msg-head {{ display: flex; align-items: center; justify-content: space-between; gap: 8px; }}
.msg-time {{ font-size: 12px; color: var(--muted); font-variant-numeric: tabular-nums; }}
.msg-body {{ margin: 0; font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace; font-size: 13px; line-height: 1.5; white-space: pre-wrap; word-break: break-word; color: var(--text); background: var(--card); border: 1px solid var(--border); border-radius: 8px; padding: 10px; }}
.msg-empty {{ padding: 28px 12px; text-align: center; color: var(--muted); font-size: 13px; border: 1px dashed var(--border); border-radius: 10px; }}
.msg-compose {{ display: flex; flex-direction: column; gap: 8px; margin-top: 8px; padding: 10px; border: 1px solid var(--border); border-radius: 10px; background: var(--sub); }}
.msg-compose.is-dragover {{ outline: 2px dashed var(--accent); outline-offset: 2px; }}
.msg-compose textarea {{ width: 100%; resize: vertical; min-height: 54px; padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--card); color: var(--text); font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace; font-size: 13px; line-height: 1.45; }}
.msg-compose-foot {{ display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap; }}
.msg-pending-list {{ display: none; flex-wrap: wrap; gap: 8px; }}
.msg-pending-list.has-items {{ display: flex; }}
.msg-pending-item {{ display: flex; align-items: center; gap: 8px; padding: 6px 8px; border-radius: 8px; border: 1px solid var(--border); background: var(--card); max-width: 240px; }}
.msg-pending-thumb {{ width: 36px; height: 36px; object-fit: cover; border-radius: 6px; flex-shrink: 0; }}
.msg-pending-meta {{ min-width: 0; flex: 1; }}
.msg-pending-name {{ font-size: 12px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}
.msg-pending-size {{ font-size: 11px; color: var(--muted); }}
.msg-pending-rm {{ border: 0; background: transparent; color: var(--muted); cursor: pointer; font-size: 15px; line-height: 1; padding: 2px 4px; }}
.msg-img-thumb {{ max-width: 220px; max-height: 160px; border-radius: 8px; border: 1px solid var(--border); display: block; object-fit: contain; background: var(--sub); margin-top: 6px; }}
.msg-tag {{ display: inline-block; padding: 1px 6px; border-radius: 999px; font-size: 11px; border: 1px solid var(--border); color: var(--muted); margin-right: 6px; }}
.msg-tag.web {{ border-color: var(--accent); color: var(--accent); }}
.msg-files {{ display: flex; flex-direction: column; gap: 6px; }}
.msg-file-row {{ display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--card); }}
.msg-file-meta {{ min-width: 0; flex: 1; }}
.msg-file-name {{ font-size: 13px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}
.msg-file-size {{ font-size: 11px; color: var(--muted); }}
</style></head><body>
<div class="wrap msg-wrap" id="msg-wrap">
  <div class="card split-files" id="split-files">
    <iframe id="files-frame" title="文件分享"></iframe>
  </div>
  <div class="card msg-pane">
    <div class="header">
      <div>
        <h1 class="title">消息流</h1>
        <div class="muted">桌面端与网页端双向实时同步，支持一键复制</div>
      </div>
      <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;">
        <span class="msg-status"><span class="msg-dot" id="sync-dot"></span><span id="sync-text">连接中...</span></span>
        <label class="btn" style="gap:5px;">
          <input type="checkbox" id="toggle-split" style="margin:0;">
          同屏显示 (2:1)
        </label>
        <button class="btn btn-primary" id="btn-copy-latest" type="button" style="display:none;">复制最新</button>
        <a class="btn link-files" href="/">文件分享</a>
      </div>
    </div>
    <div class="msg-compose" id="msg-compose">
      <textarea id="msg-input" rows="2" placeholder="输入或粘贴文本、图片、文件发回桌面端（Ctrl/Cmd + Enter 发送）..."></textarea>
      <div class="msg-pending-list" id="msg-pending"></div>
      <div class="msg-compose-foot">
        <span id="send-err" style="color:#ef4444;font-size:12px;"></span>
        <div style="display:flex;gap:8px;align-items:center;">
          <input type="file" id="msg-file-input" multiple hidden>
          <button class="btn" id="btn-pick-file" type="button">选择文件</button>
          <button class="btn btn-primary" id="btn-send-msg" type="button">发送到桌面端</button>
        </div>
      </div>
    </div>
    <div class="msg-list" id="msg-list"></div>
  </div>
</div>
<script>
(function() {{
  var messages = {safe_json};
  var wrapEl = document.getElementById('msg-wrap');
  var splitToggle = document.getElementById('toggle-split');
  var filesFrame = document.getElementById('files-frame');
  var listEl = document.getElementById('msg-list');
  var dotEl = document.getElementById('sync-dot');
  var statusEl = document.getElementById('sync-text');
  var copyLatestBtn = document.getElementById('btn-copy-latest');
  var composeEl = document.getElementById('msg-compose');
  var msgInput = document.getElementById('msg-input');
  var pendingEl = document.getElementById('msg-pending');
  var fileInput = document.getElementById('msg-file-input');
  var pickFileBtn = document.getElementById('btn-pick-file');
  var sendBtn = document.getElementById('btn-send-msg');
  var sendErrEl = document.getElementById('send-err');
  var pendingFiles = [];

  if (window.self !== window.top) {{
    if (splitToggle && splitToggle.parentElement) splitToggle.parentElement.style.display = 'none';
    var lf = document.querySelector('.link-files');
    if (lf) lf.style.display = 'none';
  }}

  function applySplit(enabled) {{
    if (!wrapEl) return;
    if (enabled) {{
      wrapEl.classList.add('is-split');
      if (filesFrame && !filesFrame.getAttribute('src')) {{
        filesFrame.setAttribute('src', '/');
      }}
    }} else {{
      wrapEl.classList.remove('is-split');
    }}
    if (splitToggle) splitToggle.checked = !!enabled;
    try {{ localStorage.setItem('lds_msg_split', enabled ? '1' : '0'); }} catch (e) {{}}
  }}
  try {{
    if (localStorage.getItem('lds_msg_split') === '1') applySplit(true);
  }} catch (e) {{}}
  if (splitToggle) {{
    splitToggle.addEventListener('change', function() {{
      applySplit(splitToggle.checked);
    }});
  }}

  function setStatus(state, text) {{
    if (dotEl) {{
      dotEl.className = 'msg-dot' + (state ? ' ' + state : '');
    }}
    if (statusEl) statusEl.textContent = text;
  }}

  function formatTs(ms) {{
    if (!ms) return '-';
    var d = new Date(ms);
    var p = function(n) {{ return n < 10 ? '0' + n : '' + n; }};
    return d.getFullYear() + '-' + p(d.getMonth() + 1) + '-' + p(d.getDate()) + ' ' + p(d.getHours()) + ':' + p(d.getMinutes()) + ':' + p(d.getSeconds());
  }}

  function fmtBytes(bytes) {{
    if (!bytes) return '0 B';
    var u = ['B', 'KB', 'MB', 'GB', 'TB'];
    var v = bytes, i = 0;
    while (v >= 1024 && i < u.length - 1) {{ v /= 1024; i++; }}
    return i === 0 ? bytes + ' B' : v.toFixed(1) + ' ' + u[i];
  }}

  function fallbackCopy(text, onOk) {{
    var ta = document.createElement('textarea');
    ta.value = text;
    ta.setAttribute('readonly', '');
    ta.style.position = 'fixed';
    ta.style.left = '-9999px';
    ta.style.top = '0';
    document.body.appendChild(ta);
    ta.focus();
    ta.select();
    try {{
      if (document.execCommand('copy')) onOk();
    }} catch (e) {{}}
    document.body.removeChild(ta);
  }}

  function copyText(text, btn) {{
    var onOk = function() {{
      if (!btn) return;
      var orig = btn.getAttribute('data-orig') || btn.textContent;
      btn.setAttribute('data-orig', orig);
      btn.textContent = '已复制';
      btn.classList.add('btn-primary');
      setTimeout(function() {{
        btn.textContent = orig;
        if (btn !== copyLatestBtn) btn.classList.remove('btn-primary');
      }}, 1500);
    }};
    if (navigator.clipboard && window.isSecureContext) {{
      navigator.clipboard.writeText(text).then(onOk).catch(function() {{
        fallbackCopy(text, onOk);
      }});
    }} else {{
      fallbackCopy(text, onOk);
    }}
  }}

  function render() {{
    if (!listEl) return;
    listEl.innerHTML = '';
    var hasLatestText = messages.some(function(m) {{ return m.content && m.content.length > 0; }});
    if (copyLatestBtn) {{
      copyLatestBtn.style.display = hasLatestText ? '' : 'none';
    }}
    if (!messages.length) {{
      var empty = document.createElement('div');
      empty.className = 'msg-empty';
      empty.textContent = '暂无消息，请在桌面客户端粘贴文本或下发文件。';
      listEl.appendChild(empty);
      return;
    }}
    messages.forEach(function(item, idx) {{
      var card = document.createElement('div');
      card.className = 'msg-card';

      var head = document.createElement('div');
      head.className = 'msg-head';

      var timeSpan = document.createElement('span');
      timeSpan.className = 'msg-time';
      var isWeb = item.sender && item.sender !== 'desktop';
      var tag = document.createElement('span');
      tag.className = 'msg-tag' + (isWeb ? ' web' : '');
      tag.textContent = isWeb ? '网页端' : '桌面端';
      timeSpan.appendChild(tag);
      timeSpan.appendChild(document.createTextNode((idx === 0 ? '最新 · ' : '') + formatTs(item.createdAt)));

      head.appendChild(timeSpan);
      if (item.content) {{
        var btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'btn';
        btn.textContent = '一键复制';
        btn.addEventListener('click', function() {{
          copyText(item.content, btn);
        }});
        head.appendChild(btn);
      }}

      card.appendChild(head);
      if (item.content) {{
        var body = document.createElement('pre');
        body.className = 'msg-body';
        body.textContent = item.content;
        card.appendChild(body);
      }}
      if (Array.isArray(item.attachments) && item.attachments.length > 0) {{
        var filesBox = document.createElement('div');
        filesBox.className = 'msg-files';
        item.attachments.forEach(function(f) {{
          var row = document.createElement('div');
          row.className = 'msg-file-row';

          var meta = document.createElement('div');
          meta.className = 'msg-file-meta';
          var nm = document.createElement('div');
          nm.className = 'msg-file-name';
          nm.textContent = f.name;
          var sz = document.createElement('div');
          sz.className = 'msg-file-size';
          sz.textContent = fmtBytes(f.size);
          meta.appendChild(nm);
          meta.appendChild(sz);

          var acts = document.createElement('div');
          acts.style.display = 'flex';
          acts.style.gap = '6px';
          acts.style.flexShrink = '0';
          var baseFileUrl = '/messages/f/' + encodeURIComponent(item.id) + '/' + encodeURIComponent(f.id);
          if (f.previewable && /\.(png|jpe?g|gif|webp|bmp|avif)$/i.test(f.name || '')) {{
            var imgLink = document.createElement('a');
            imgLink.href = baseFileUrl;
            imgLink.target = '_blank';
            var thumb = document.createElement('img');
            thumb.className = 'msg-img-thumb';
            thumb.src = baseFileUrl;
            thumb.alt = f.name;
            thumb.loading = 'lazy';
            imgLink.appendChild(thumb);
            meta.appendChild(imgLink);
          }}
          if (f.previewable) {{
            var prev = document.createElement('a');
            prev.className = 'mini-btn';
            prev.href = baseFileUrl;
            prev.target = '_blank';
            prev.textContent = '预览';
            acts.appendChild(prev);
          }}
          var dl = document.createElement('a');
          dl.className = 'mini-btn';
          dl.href = baseFileUrl + '?download=1';
          dl.textContent = '下载';
          acts.appendChild(dl);

          row.appendChild(meta);
          row.appendChild(acts);
          filesBox.appendChild(row);
        }});
        card.appendChild(filesBox);
      }}
      listEl.appendChild(card);
    }});
  }}

  if (copyLatestBtn) {{
    copyLatestBtn.addEventListener('click', function() {{
      var found = messages.find(function(m) {{ return m.content && m.content.length > 0; }});
      if (found) {{
        copyText(found.content, copyLatestBtn);
      }}
    }});
  }}

  function renderPendingFiles() {{
    if (!pendingEl) return;
    pendingEl.innerHTML = '';
    if (!pendingFiles.length) {{
      pendingEl.classList.remove('has-items');
      return;
    }}
    pendingEl.classList.add('has-items');
    pendingFiles.forEach(function(pf, idx) {{
      var item = document.createElement('div');
      item.className = 'msg-pending-item';
      if (pf.previewUrl) {{
        var img = document.createElement('img');
        img.className = 'msg-pending-thumb';
        img.src = pf.previewUrl;
        img.alt = pf.file.name || '粘贴图片';
        item.appendChild(img);
      }}
      var meta = document.createElement('div');
      meta.className = 'msg-pending-meta';
      var nm = document.createElement('div');
      nm.className = 'msg-pending-name';
      nm.textContent = pf.file.name || '粘贴的文件';
      var sz = document.createElement('div');
      sz.className = 'msg-pending-size';
      sz.textContent = fmtBytes(pf.file.size);
      meta.appendChild(nm);
      meta.appendChild(sz);
      item.appendChild(meta);
      var rm = document.createElement('button');
      rm.type = 'button';
      rm.className = 'msg-pending-rm';
      rm.textContent = '×';
      rm.setAttribute('aria-label', '移除附件');
      rm.addEventListener('click', function() {{
        var removed = pendingFiles.splice(idx, 1)[0];
        if (removed && removed.previewUrl) URL.revokeObjectURL(removed.previewUrl);
        renderPendingFiles();
      }});
      item.appendChild(rm);
      pendingEl.appendChild(item);
    }});
  }}

  function appendPendingFiles(fileList) {{
    if (!fileList || !fileList.length) return;
    for (var i = 0; i < fileList.length; i++) {{
      var f = fileList[i];
      var previewUrl = (f.type && f.type.indexOf('image/') === 0) ? URL.createObjectURL(f) : null;
      pendingFiles.push({{ file: f, previewUrl: previewUrl }});
    }}
    renderPendingFiles();
  }}

  function clearPendingFiles() {{
    pendingFiles.forEach(function(pf) {{
      if (pf.previewUrl) URL.revokeObjectURL(pf.previewUrl);
    }});
    pendingFiles = [];
    renderPendingFiles();
  }}

  function extractClipboardFiles(dt) {{
    if (!dt) return [];
    if (dt.files && dt.files.length > 0) {{
      return Array.prototype.slice.call(dt.files);
    }}
    var out = [];
    if (dt.items) {{
      for (var i = 0; i < dt.items.length; i++) {{
        if (dt.items[i].kind === 'file') {{
          var f = dt.items[i].getAsFile();
          if (f) out.push(f);
        }}
      }}
    }}
    return out;
  }}

  function readFileBase64(file) {{
    return new Promise(function(resolve, reject) {{
      var reader = new FileReader();
      reader.onload = function() {{
        var res = typeof reader.result === 'string' ? reader.result : '';
        var idx = res.indexOf(',');
        resolve(idx >= 0 ? res.slice(idx + 1) : res);
      }};
      reader.onerror = function() {{ reject(new Error('读取文件失败')); }};
      reader.readAsDataURL(file);
    }});
  }}

  function sendMessage() {{
    if (!msgInput || !sendBtn) return;
    var text = msgInput.value;
    if (!text.trim() && pendingFiles.length === 0) return;
    if (sendErrEl) sendErrEl.textContent = '';
    sendBtn.disabled = true;

    var reqPromise;
    if (pendingFiles.length > 0) {{
      reqPromise = Promise.all(pendingFiles.map(function(pf, idx) {{
        return readFileBase64(pf.file).then(function(b64) {{
          return {{
            name: pf.file.name || ('pasted-' + (idx + 1)),
            mime: pf.file.type || null,
            dataBase64: b64
          }};
        }});
      }})).then(function(filesPayload) {{
        return fetch('/messages/api/send-files', {{
          method: 'POST',
          headers: {{ 'Content-Type': 'application/json' }},
          body: JSON.stringify({{ content: text.trim() || null, files: filesPayload }})
        }});
      }});
    }} else {{
      reqPromise = fetch('/messages/api/send', {{
        method: 'POST',
        headers: {{ 'Content-Type': 'application/json' }},
        body: JSON.stringify({{ content: text }})
      }});
    }}

    reqPromise
    .then(function(r) {{
      if (r.status === 401) {{
        window.location.reload();
        return null;
      }}
      return r.json().then(function(data) {{ return {{ ok: r.ok, data: data }}; }});
    }})
    .then(function(res) {{
      if (!res) return;
      if (!res.ok) {{
        if (sendErrEl) sendErrEl.textContent = (res.data && res.data.error) || '发送失败';
        return;
      }}
      msgInput.value = '';
      clearPendingFiles();
      msgInput.focus();
      fetchLatest();
    }})
    .catch(function() {{
      if (sendErrEl) sendErrEl.textContent = '网络请求失败';
    }})
    .finally(function() {{
      sendBtn.disabled = false;
    }});
  }}

  if (sendBtn) {{
    sendBtn.addEventListener('click', sendMessage);
  }}
  if (pickFileBtn && fileInput) {{
    pickFileBtn.addEventListener('click', function() {{
      fileInput.click();
    }});
    fileInput.addEventListener('change', function() {{
      if (fileInput.files && fileInput.files.length) {{
        appendPendingFiles(fileInput.files);
        fileInput.value = '';
      }}
    }});
  }}
  if (composeEl) {{
    composeEl.addEventListener('dragover', function(e) {{
      if (e.dataTransfer && e.dataTransfer.types && Array.prototype.indexOf.call(e.dataTransfer.types, 'Files') >= 0) {{
        e.preventDefault();
        composeEl.classList.add('is-dragover');
      }}
    }});
    composeEl.addEventListener('dragleave', function(e) {{
      if (!composeEl.contains(e.relatedTarget)) {{
        composeEl.classList.remove('is-dragover');
      }}
    }});
    composeEl.addEventListener('drop', function(e) {{
      composeEl.classList.remove('is-dragover');
      var files = extractClipboardFiles(e.dataTransfer);
      if (files.length > 0) {{
        e.preventDefault();
        appendPendingFiles(files);
      }}
    }});
  }}
  if (msgInput) {{
    msgInput.addEventListener('paste', function(e) {{
      var files = extractClipboardFiles(e.clipboardData);
      if (files.length > 0) {{
        e.preventDefault();
        appendPendingFiles(files);
      }}
    }});
    msgInput.addEventListener('keydown', function(e) {{
      if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') {{
        e.preventDefault();
        sendMessage();
      }}
    }});
  }}

  function fetchLatest() {{
    fetch('/messages/api/list', {{ cache: 'no-store' }})
      .then(function(r) {{ return r.ok ? r.json() : null; }})
      .then(function(data) {{
        if (Array.isArray(data)) {{
          messages = data;
          render();
        }}
      }})
      .catch(function() {{}});
  }}

  render();

  var es = null;
  function connectSse() {{
    if (!window.EventSource) {{
      setStatus('warn', '定时同步中');
      setInterval(fetchLatest, 2000);
      return;
    }}
    es = new EventSource('/messages/events');
    es.onopen = function() {{
      setStatus('live', '实时同步中');
    }};
    es.addEventListener('messages', function(ev) {{
      try {{
        var next = JSON.parse(ev.data);
        if (Array.isArray(next)) {{
          messages = next;
          render();
        }}
      }} catch (e) {{}}
    }});
    es.onerror = function() {{
      setStatus('warn', '重连中...');
    }};
  }}

  connectSse();
  document.addEventListener('visibilitychange', function() {{
    if (!document.hidden) fetchLatest();
  }});
}})();
</script></body></html>"#
    )
}

pub fn render_pin_page_html(share: &Share, error_msg: Option<&str>) -> String {
    let title = html_escape(&share.display_name);
    let token = html_escape(&share.token);
    let err_html = error_msg
        .map(|m| format!("<p style=\"color:#ef4444;font-size:13px;margin:8px 0 0;\">{}</p>", html_escape(m)))
        .unwrap_or_default();

    format!(
        "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title} - PIN 验证</title><style>{COMMON_CSS}</style></head><body><div class=\"wrap\" style=\"max-width:400px;margin-top:48px;\"><div class=\"card\"><h1 class=\"title\" style=\"margin-bottom:6px;\">{title}</h1><p class=\"muted\" style=\"margin-top:0;\">此分享已启用 PIN 保护，请输入访问密码。</p><form method=\"post\" action=\"/{token}/auth\" style=\"display:flex;flex-direction:column;gap:10px;\"><input class=\"search\" type=\"password\" name=\"pin\" inputmode=\"numeric\" minlength=\"4\" maxlength=\"8\" placeholder=\"输入 4–8 位 PIN\" required autofocus><button class=\"btn btn-primary\" type=\"submit\">验证并进入</button></form>{err_html}</div></div></body></html>"
    )
}

pub fn render_single_file_html(share: &Share) -> String {
    let root = &share.roots[0];
    let name = html_escape(&root.virtual_name);
    let size = std::fs::metadata(&root.source_path).map(|m| m.len()).unwrap_or(0);
    let size_str = format_bytes(size);
    let token = html_escape(&share.token);
    let enc_path = encode_url_path(&root.virtual_name);
    let dl_url = format!("/{token}/f/{enc_path}?download=1");
    let preview_url = format!("/{token}/f/{enc_path}");

    let mime = mime_guess::from_path(&root.source_path)
        .first_or_octet_stream()
        .to_string();
    let preview_block = if mime.starts_with("image/") && !mime.contains("svg") {
        format!("<div style=\"margin-top:14px;text-align:center;\"><img src=\"{preview_url}\" alt=\"{name}\" style=\"max-width:100%;max-height:60vh;border-radius:10px;\"></div>")
    } else if mime.starts_with("video/") {
        format!("<div style=\"margin-top:14px;\"><video src=\"{preview_url}\" controls style=\"width:100%;max-height:60vh;border-radius:10px;\"></video></div>")
    } else if mime.starts_with("audio/") {
        format!("<div style=\"margin-top:14px;\"><audio src=\"{preview_url}\" controls style=\"width:100%;\"></audio></div>")
    } else if mime == "application/pdf" {
        format!("<div style=\"margin-top:14px;\"><a class=\"btn\" href=\"{preview_url}\" target=\"_blank\">在浏览器中预览 PDF</a></div>")
    } else {
        String::new()
    };

    format!(
        "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{name}</title><style>{COMMON_CSS}</style></head><body><div class=\"page-shell\" id=\"page-shell\"><div class=\"wrap\" style=\"max-width:680px;margin-top:24px;\"><div class=\"card\"><div class=\"header\"><div><h1 class=\"title\">{name}</h1><div class=\"muted\">大小：{size_str} · 支持断点续传</div></div><div style=\"display:flex;gap:6px;flex-wrap:wrap;align-items:center;\">{SPLIT_MSG_CHECKBOX}<a class=\"btn btn-primary\" href=\"{dl_url}\">立即下载</a></div></div>{preview_block}</div></div>{SPLIT_MSG_PANE_AND_SCRIPT}</body></html>"
    )
}

pub fn render_directory_html(
    share: &Share,
    rel: &str,
    entries: &[DirectoryEntryDto],
) -> String {
    let title = html_escape(&share.display_name);
    let token = html_escape(&share.token);

    let mut crumbs = format!("<a href=\"/{token}\">根目录</a>");
    if !rel.is_empty() {
        let mut acc = String::new();
        for seg in rel.split('/') {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(seg);
            let href = format!("/{token}?path={}", encode_url_path(&acc));
            crumbs.push_str(&format!(" / <a href=\"{href}\">{}</a>", html_escape(seg)));
        }
    }

    let mut items_html = String::new();
    if entries.is_empty() {
        items_html.push_str("<p class=\"muted\">此目录为空</p>");
    } else {
        for e in entries {
            let name_esc = html_escape(&e.name);
            let rel_enc = encode_url_path(&e.rel_path);
            let rel_attr = html_escape(&e.rel_path);
            let time_str = format_time(e.modified_at);
            let ext_str = html_escape(&file_ext_label(e.is_dir, &e.name));
            let dir_flag = if e.is_dir { "1" } else { "0" };

            if e.is_dir {
                let dir_href = format!("/{token}?path={rel_enc}");
                let zip_href = format!("/{token}/archive?paths={rel_enc}");
                items_html.push_str(&format!(
                    "<div class=\"item\" data-name=\"{name_esc}\" data-ext=\"\" data-size=\"0\" data-mtime=\"{}\" data-dir=\"{dir_flag}\"><div class=\"item-top\"><input type=\"checkbox\" class=\"item-check sel\" value=\"{rel_attr}\" aria-label=\"选择 {name_esc}\"><a class=\"item-link\" href=\"{dir_href}\" title=\"{name_esc}\"><span class=\"dir-tag\">[目录]</span>{name_esc}</a></div><div class=\"item-bottom\"><span class=\"item-meta item-time\">{time_str}</span><span class=\"item-meta item-size\">目录</span><span class=\"item-actions\"><a class=\"mini-btn\" href=\"{zip_href}\">打包</a></span></div></div>",
                    e.modified_at
                ));
            } else {
                let dl_href = format!("/{token}/f/{rel_enc}?download=1");
                let prev_href = format!("/{token}/f/{rel_enc}");
                let size_str = format_bytes(e.size);
                let preview_btn = if e.previewable {
                    format!("<a class=\"mini-btn\" href=\"{prev_href}\" target=\"_blank\">预览</a>")
                } else {
                    String::new()
                };
                items_html.push_str(&format!(
                    "<div class=\"item\" data-name=\"{name_esc}\" data-ext=\"{ext_str}\" data-size=\"{}\" data-mtime=\"{}\" data-dir=\"{dir_flag}\"><div class=\"item-top\"><input type=\"checkbox\" class=\"item-check sel\" value=\"{rel_attr}\" aria-label=\"选择 {name_esc}\"><a class=\"item-link\" href=\"{dl_href}\" title=\"{name_esc}\">{name_esc}</a></div><div class=\"item-bottom\"><span class=\"item-meta item-time\">{time_str}</span><span class=\"item-meta item-size\">{size_str}</span><span class=\"item-actions\">{preview_btn}<a class=\"mini-btn\" href=\"{dl_href}\">下载</a></span></div></div>",
                    e.size, e.modified_at
                ));
            }
        }
    }

    let archive_all_url = if rel.is_empty() {
        format!("/{token}/archive")
    } else {
        format!("/{token}/archive?paths={}", encode_url_path(rel))
    };

    format!(
        r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title><style>{COMMON_CSS}</style></head><body>
<div class="page-shell" id="page-shell"><div class="wrap"><div class="card">
  <div class="header">
    <div><h1 class="title">{title}</h1><div class="muted">共 {} 项 · 支持断点续传</div></div>
    <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
      {SPLIT_MSG_CHECKBOX}
      <button class="btn" id="btn-zip-sel" type="button" style="display:none;">打包所选</button>
      <a class="btn btn-primary" href="{archive_all_url}">打包全部 (.zip)</a>
    </div>
  </div>
  <div class="crumbs">{crumbs}</div>
  <div class="toolbar">
    <input class="search" id="filter" type="search" placeholder="搜索文件名...">
    <label class="btn" style="gap:5px;">
      <input type="checkbox" id="hide-dirs" style="margin:0;" checked>
      仅看文件
    </label>
    <select class="select" id="sort-by" aria-label="排序字段">
      <option value="name">按名称</option>
      <option value="type">按类型</option>
      <option value="mtime" selected>按时间</option>
      <option value="size">按大小</option>
    </select>
    <button class="btn" id="sort-dir" type="button" title="切换升降序">↓ 降序</button>
    <button class="btn btn-active" id="view-grid" type="button">网格</button>
    <button class="btn" id="view-list" type="button">列表</button>
  </div>
  <div class="items" id="file-list">{items_html}</div>
</div></div>
<script>
(function(){{
  var listEl = document.getElementById('file-list');
  var btnGrid = document.getElementById('view-grid');
  var btnList = document.getElementById('view-list');
  function applyView(mode) {{
    if (!listEl) return;
    if (mode === 'list') {{
      listEl.classList.add('is-list');
      btnList && btnList.classList.add('btn-active');
      btnGrid && btnGrid.classList.remove('btn-active');
    }} else {{
      listEl.classList.remove('is-list');
      btnGrid && btnGrid.classList.add('btn-active');
      btnList && btnList.classList.remove('btn-active');
    }}
    try {{ localStorage.setItem('lds_view_mode', mode); }} catch(e) {{}}
  }}
  try {{
    var saved = localStorage.getItem('lds_view_mode');
    if (saved === 'list') applyView('list');
  }} catch(e) {{}}
  btnGrid && btnGrid.addEventListener('click', function(){{ applyView('grid'); }});
  btnList && btnList.addEventListener('click', function(){{ applyView('list'); }});

  var filter = document.getElementById('filter');
  var sortBy = document.getElementById('sort-by');
  var sortDirBtn = document.getElementById('sort-dir');
  var rows = Array.prototype.slice.call(document.querySelectorAll('#file-list .item'));
  var asc = false;

  function applySort() {{
    var field = sortBy ? sortBy.value : 'name';
    var dir = asc ? 1 : -1;
    rows.sort(function(a, b) {{
      var ad = a.getAttribute('data-dir') === '1' ? 1 : 0;
      var bd = b.getAttribute('data-dir') === '1' ? 1 : 0;
      if (ad !== bd) return bd - ad;
      if (field === 'size') {{
        return (Number(a.getAttribute('data-size')) - Number(b.getAttribute('data-size'))) * dir;
      }}
      if (field === 'mtime') {{
        return (Number(a.getAttribute('data-mtime')) - Number(b.getAttribute('data-mtime'))) * dir;
      }}
      if (field === 'type') {{
        var ae = a.getAttribute('data-ext') || '';
        var be = b.getAttribute('data-ext') || '';
        var cmp = ae.localeCompare(be) * dir;
        if (cmp !== 0) return cmp;
      }}
      var an = (a.getAttribute('data-name') || '').toLowerCase();
      var bn = (b.getAttribute('data-name') || '').toLowerCase();
      return an.localeCompare(bn) * dir;
    }});
    rows.forEach(function(r){{ listEl.appendChild(r); }});
  }}

  if (sortBy) sortBy.addEventListener('change', applySort);
  if (sortDirBtn) {{
    sortDirBtn.addEventListener('click', function(){{
      asc = !asc;
      sortDirBtn.textContent = asc ? '↑ 升序' : '↓ 降序';
      applySort();
    }});
  }}

  var hideDirs = document.getElementById('hide-dirs');
  function applyFilter() {{
    var q = filter ? filter.value.toLowerCase() : '';
    var onlyFiles = hideDirs ? hideDirs.checked : false;
    rows.forEach(function(r) {{
      var n = (r.getAttribute('data-name') || '').toLowerCase();
      var isDir = r.getAttribute('data-dir') === '1';
      var visible = n.indexOf(q) !== -1 && (!onlyFiles || !isDir);
      r.style.display = visible ? '' : 'none';
    }});
  }}
  if (filter) filter.addEventListener('input', applyFilter);
  if (hideDirs) hideDirs.addEventListener('change', applyFilter);

  // 默认显示最新文件，并隐藏文件夹；用户仍可在工具栏中切换。
  applySort();
  applyFilter();

  var zipBtn = document.getElementById('btn-zip-sel');
  var boxes = Array.prototype.slice.call(document.querySelectorAll('.sel'));
  function syncSel(){{
    var picked = boxes.filter(function(b){{ return b.checked; }}).map(function(b){{ return b.value; }});
    zipBtn.style.display = picked.length > 0 ? '' : 'none';
    zipBtn.textContent = '打包所选 (' + picked.length + ')';
  }}
  boxes.forEach(function(b){{ b.addEventListener('change', syncSel); }});
  if (zipBtn) {{
    zipBtn.addEventListener('click', function(){{
      var picked = boxes.filter(function(b){{ return b.checked; }}).map(function(b){{ return 'paths=' + encodeURIComponent(b.value); }});
      if (picked.length > 0) {{
        window.location.href = '/{token}/archive?' + picked.join('&');
      }}
    }});
  }}
}})();
</script>{SPLIT_MSG_PANE_AND_SCRIPT}</body></html>"#,
        entries.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shares::{SharePermission, ShareRoot, ShareStatus};
    use std::path::PathBuf;

    fn entry(name: &str, is_dir: bool, modified_at: i64) -> DirectoryEntryDto {
        DirectoryEntryDto {
            name: name.to_string(),
            rel_path: name.to_string(),
            is_dir,
            size: 0,
            modified_at,
            mime: if is_dir {
                "inode/directory".to_string()
            } else {
                "text/plain".to_string()
            },
            previewable: !is_dir,
        }
    }

    #[test]
    fn test_sort_entries_newest_first() {
        let mut entries = vec![
            entry("oldest.txt", false, 100),
            entry("newest.txt", false, 300),
            entry("middle", true, 200),
        ];

        sort_entries(&mut entries);

        assert_eq!(
            entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            vec!["newest.txt", "middle", "oldest.txt"]
        );
    }

    #[test]
    fn test_directory_page_defaults_to_files_only_and_newest_first() {
        let share = Share {
            id: "share-id".to_string(),
            token: "abcd".to_string(),
            token_hash: "hash".to_string(),
            display_name: "测试分享".to_string(),
            roots: vec![ShareRoot {
                source_path: PathBuf::from("shared"),
                virtual_name: "shared".to_string(),
                is_dir: true,
            }],
            permission: SharePermission::ReadOnly,
            is_public_listed: false,
            pin_hash: None,
            created_at: 0,
            expires_at: None,
            max_downloads: None,
            download_count: 0,
            downloaded_bytes: 0,
            status: ShareStatus::Active,
            total_files: None,
            total_bytes: None,
        };

        let html = render_directory_html(&share, "", &[]);

        assert!(html.contains(r#"id="hide-dirs" style="margin:0;" checked"#));
        assert!(html.contains(r#"<option value="mtime" selected>按时间</option>"#));
        assert!(html.contains("var asc = false;"));
        assert!(html.contains("applySort();\n  applyFilter();"));
    }
}
