use crate::shares::{is_system_junk_file, LiveTransfer, Share, ShareManager, TransferStatus};
use async_zip::tokio::write::ZipFileWriter;
use async_zip::{Compression, ZipEntryBuilder};
use axum::body::Body;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures::Stream;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use tokio::io::{AsyncReadExt, DuplexStream};
use tokio_util::compat::FuturesAsyncWriteCompatExt;
use tokio_util::io::ReaderStream;

struct ArchiveEntry {
    disk_path: PathBuf,
    zip_path: String,
    size: u64,
}

struct TrackedArchiveStream {
    inner: ReaderStream<DuplexStream>,
    transfer: Arc<LiveTransfer>,
    manager: Arc<ShareManager>,
    share_id: String,
    writer_ok: Arc<AtomicBool>,
    sent_bytes: u64,
    finished: bool,
}

impl Stream for TrackedArchiveStream {
    type Item = Result<Bytes, std::io::Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let poll = Pin::new(&mut self.inner).poll_next(cx);
        match &poll {
            Poll::Ready(Some(Ok(chunk))) => {
                let len = chunk.len() as u64;
                self.sent_bytes += len;
                self.transfer.bytes_sent.fetch_add(len, Ordering::Relaxed);
            }
            Poll::Ready(None) => {
                if !self.finished {
                    self.finished = true;
                    if self.writer_ok.load(Ordering::Acquire) {
                        self.manager
                            .finish_transfer(&self.transfer.id, TransferStatus::Completed);
                        self.manager.record_download_completed(
                            &self.share_id,
                            self.sent_bytes,
                            true,
                        );
                    } else {
                        self.manager
                            .finish_transfer(&self.transfer.id, TransferStatus::Failed);
                    }
                }
            }
            Poll::Ready(Some(Err(_))) => {
                if !self.finished {
                    self.finished = true;
                    self.manager
                        .finish_transfer(&self.transfer.id, TransferStatus::Failed);
                }
            }
            Poll::Pending => {}
        }
        poll
    }
}

impl Drop for TrackedArchiveStream {
    fn drop(&mut self) {
        if !self.finished {
            self.finished = true;
            self.manager
                .finish_transfer(&self.transfer.id, TransferStatus::Cancelled);
        }
    }
}

fn collect_entries_for_target(
    disk_path: &Path,
    zip_prefix: &str,
    hide_system_files: bool,
    seen: &mut HashSet<String>,
    out: &mut Vec<ArchiveEntry>,
) {
    let Ok(meta) = std::fs::symlink_metadata(disk_path) else {
        return;
    };
    if meta.file_type().is_symlink() {
        return;
    }
    if meta.is_file() {
        let zip_path = zip_prefix.to_string();
        if seen.insert(zip_path.clone()) {
            out.push(ArchiveEntry {
                disk_path: disk_path.to_path_buf(),
                zip_path,
                size: meta.len(),
            });
        }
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
            collect_entries_for_target(&entry.path(), &child_zip, hide_system_files, seen, out);
        }
    }
}

pub async fn serve_archive(
    share: Share,
    selected_paths: Vec<String>,
    remote_addr: String,
    hide_system_files: bool,
    buffer_bytes: usize,
    manager: Arc<ShareManager>,
) -> Response {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();

    if selected_paths.is_empty() {
        for root in &share.roots {
            collect_entries_for_target(
                &root.source_path,
                &root.virtual_name,
                hide_system_files,
                &mut seen,
                &mut entries,
            );
        }
    } else {
        for raw in selected_paths {
            if let Ok((resolved, rel)) = ShareManager::resolve_virtual_path(&share, &raw) {
                collect_entries_for_target(
                    &resolved,
                    &rel,
                    hide_system_files,
                    &mut seen,
                    &mut entries,
                );
            }
        }
    }

    if entries.is_empty() {
        return (StatusCode::NOT_FOUND, "No files selected for archive").into_response();
    }

    let total_raw_bytes: u64 = entries.iter().map(|e| e.size).sum();
    let archive_name = format!("{}.zip", share.display_name);
    let encoded_name = utf8_percent_encode(&archive_name, NON_ALPHANUMERIC).to_string();
    let disposition = format!(
        "attachment; filename=\"archive.zip\"; filename*=UTF-8''{encoded_name}"
    );

    let buf_size = buffer_bytes.clamp(64 * 1024, 4 * 1024 * 1024);
    let duplex_cap = buf_size.saturating_mul(2).min(8 * 1024 * 1024);
    let (duplex_writer, duplex_reader) = tokio::io::duplex(duplex_cap);
    let share_id = share.id.clone();
    let transfer = manager.start_transfer(&share_id, remote_addr, archive_name, total_raw_bytes);
    let writer_ok = Arc::new(AtomicBool::new(false));
    let writer_ok_clone = Arc::clone(&writer_ok);

    tokio::spawn(async move {
        let mut zip = ZipFileWriter::with_tokio(duplex_writer);
        let mut buf = vec![0u8; buf_size];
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
                failed = true;
                break;
            };
            file.set_max_buf_size(buf_size);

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
                    }
                    Err(_) => {
                        failed = true;
                        break;
                    }
                }
            }

            if failed {
                break;
            }

            let inner_writer = compat_writer.into_inner();
            if inner_writer.close().await.is_err() {
                failed = true;
                break;
            }
        }

        if !failed && zip.close().await.is_ok() {
            writer_ok_clone.store(true, Ordering::Release);
        }
    });

    let reader_stream = ReaderStream::with_capacity(duplex_reader, buf_size);
    let tracked = TrackedArchiveStream {
        inner: reader_stream,
        transfer,
        manager,
        share_id,
        writer_ok,
        sent_bytes: 0,
        finished: false,
    };

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/zip")
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from_stream(tracked))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
