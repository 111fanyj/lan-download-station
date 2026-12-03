use crate::shares::{is_system_junk_file, Share, ShareManager, TransferStatus};
use async_zip::tokio::write::ZipFileWriter;
use async_zip::{Compression, ZipEntryBuilder};
use axum::body::Body;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tokio::io::AsyncReadExt;
use tokio_util::compat::FuturesAsyncWriteCompatExt;
use tokio_util::io::ReaderStream;

struct ArchiveEntry {
    disk_path: PathBuf,
    zip_path: String,
}

fn collect_entries_for_target(
    disk_path: &Path,
    zip_prefix: &str,
    hide_system_files: bool,
    out: &mut Vec<ArchiveEntry>,
) {
    let Ok(meta) = std::fs::symlink_metadata(disk_path) else {
        return;
    };
    if meta.file_type().is_symlink() {
        return;
    }
    if meta.is_file() {
        out.push(ArchiveEntry {
            disk_path: disk_path.to_path_buf(),
            zip_path: zip_prefix.to_string(),
        });
        return;
    }
    if meta.is_dir() {
        let Ok(rd) = std::fs::read_dir(disk_path) else {
            return;
        };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if hide_system_files && is_system_junk_file(&name) {
                continue;
            }
            let child_zip = if zip_prefix.is_empty() {
                name
            } else {
                format!("{zip_prefix}/{name}")
            };
            collect_entries_for_target(&entry.path(), &child_zip, hide_system_files, out);
        }
    }
}

pub async fn serve_archive(
    share: Share,
    selected_paths: Vec<String>,
    remote_addr: String,
    hide_system_files: bool,
    manager: Arc<ShareManager>,
) -> Response {
    let mut entries = Vec::new();

    if selected_paths.is_empty() {
        for root in &share.roots {
            collect_entries_for_target(
                &root.source_path,
                &root.virtual_name,
                hide_system_files,
                &mut entries,
            );
        }
    } else {
        for raw in selected_paths {
            if let Ok((resolved, rel)) = ShareManager::resolve_virtual_path(&share, &raw) {
                collect_entries_for_target(&resolved, &rel, hide_system_files, &mut entries);
            }
        }
    }

    if entries.is_empty() {
        return (StatusCode::NOT_FOUND, "No files selected for archive").into_response();
    }

    let archive_name = format!("{}.zip", share.display_name);
    let encoded_name = utf8_percent_encode(&archive_name, NON_ALPHANUMERIC).to_string();
    let disposition = format!(
        "attachment; filename=\"archive.zip\"; filename*=UTF-8''{encoded_name}"
    );

    let (duplex_writer, duplex_reader) = tokio::io::duplex(512 * 1024);
    let share_id = share.id.clone();
    let transfer = manager.start_transfer(&share_id, remote_addr, archive_name, 0);
    let mgr_clone = Arc::clone(&manager);

    tokio::spawn(async move {
        let mut zip = ZipFileWriter::with_tokio(duplex_writer);
        let mut buf = vec![0u8; 256 * 1024];
        let mut total_sent: u64 = 0;
        let mut failed = false;

        for item in entries {
            let builder = ZipEntryBuilder::new(item.zip_path.into(), Compression::Stored);
            let Ok(entry_writer) = zip.write_entry_stream(builder).await else {
                failed = true;
                break;
            };
            let mut compat_writer = entry_writer.compat_write();

            let Ok(mut file) = tokio::fs::File::open(&item.disk_path).await else {
                let _ = tokio::io::AsyncWriteExt::shutdown(&mut compat_writer).await;
                continue;
            };

            loop {
                match file.read(&mut buf).await {
                    Ok(0) => break,
                    Ok(n) => {
                        if tokio::io::AsyncWriteExt::write_all(&mut compat_writer, &buf[..n])
                            .await
                            .is_err()
                        {
                            failed = true;
                            break;
                        }
                        total_sent += n as u64;
                        transfer.bytes_sent.fetch_add(n as u64, Ordering::Relaxed);
                    }
                    Err(_) => {
                        failed = true;
                        break;
                    }
                }
            }

            let inner_writer = compat_writer.into_inner();
            if inner_writer.close().await.is_err() {
                failed = true;
                break;
            }
            if failed {
                break;
            }
        }

        if !failed && zip.close().await.is_ok() {
            mgr_clone.finish_transfer(&transfer.id, TransferStatus::Completed);
            mgr_clone.record_download_completed(&share_id, total_sent);
        } else {
            mgr_clone.finish_transfer(&transfer.id, TransferStatus::Cancelled);
        }
    });

    let stream = ReaderStream::with_capacity(duplex_reader, 256 * 1024);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/zip")
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
