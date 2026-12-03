use crate::error::AppResult;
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
        b.is_dir
            .cmp(&a.is_dir)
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
"#;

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
        "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>LAN Download Station</title><style>{COMMON_CSS}</style></head><body><div class=\"wrap\"><div class=\"card\"><div class=\"header\"><h1 class=\"title\">LAN Download Station</h1><span class=\"muted\">局域网高速文件分发</span></div><div class=\"list\">{rows}</div></div></div></body></html>"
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
        "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{name}</title><style>{COMMON_CSS}</style></head><body><div class=\"wrap\" style=\"max-width:680px;margin-top:24px;\"><div class=\"card\"><div class=\"header\"><div><h1 class=\"title\">{name}</h1><div class=\"muted\">大小：{size_str} · 支持断点续传</div></div><a class=\"btn btn-primary\" href=\"{dl_url}\">立即下载</a></div>{preview_block}</div></div></body></html>"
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
<div class="wrap"><div class="card">
  <div class="header">
    <div><h1 class="title">{title}</h1><div class="muted">共 {} 项 · 支持断点续传</div></div>
    <div style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;">
      <button class="btn" id="btn-zip-sel" type="button" style="display:none;">打包所选</button>
      <a class="btn btn-primary" href="{archive_all_url}">打包全部 (.zip)</a>
    </div>
  </div>
  <div class="crumbs">{crumbs}</div>
  <div class="toolbar">
    <input class="search" id="filter" type="search" placeholder="搜索文件名...">
    <label class="btn" style="gap:5px;">
      <input type="checkbox" id="hide-dirs" style="margin:0;">
      仅看文件
    </label>
    <select class="select" id="sort-by" aria-label="排序字段">
      <option value="name">按名称</option>
      <option value="type">按类型</option>
      <option value="mtime">按时间</option>
      <option value="size">按大小</option>
    </select>
    <button class="btn" id="sort-dir" type="button" title="切换升降序">↑ 升序</button>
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
  var asc = true;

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
</script></body></html>"#,
        entries.len()
    )
}
