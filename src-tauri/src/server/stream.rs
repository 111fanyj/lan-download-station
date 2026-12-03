use crate::server::range::{check_if_range_matches, parse_range_header, RangeParseResult};
use crate::shares::{LiveTransfer, ShareManager, TransferStatus};
use axum::body::Body;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures::Stream;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::SystemTime;
use tokio::io::{AsyncReadExt, AsyncSeekExt, SeekFrom};
use tokio_util::io::ReaderStream;

struct TrackedFileStream {
    inner: ReaderStream<tokio::io::Take<tokio::fs::File>>,
    transfer: Arc<LiveTransfer>,
    manager: Arc<ShareManager>,
    share_id: String,
    expected_bytes: u64,
    sent_bytes: u64,
    count_as_download: bool,
    finished: bool,
}

impl Stream for TrackedFileStream {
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
                    let status = if self.sent_bytes >= self.expected_bytes {
                        TransferStatus::Completed
                    } else {
                        TransferStatus::Cancelled
                    };
                    self.manager.finish_transfer(&self.transfer.id, status);
                    if status == TransferStatus::Completed {
                        self.manager.record_download_completed(
                            &self.share_id,
                            self.sent_bytes,
                            self.count_as_download,
                        );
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

impl Drop for TrackedFileStream {
    fn drop(&mut self) {
        if !self.finished {
            self.finished = true;
            if self.sent_bytes >= self.expected_bytes {
                self.manager
                    .finish_transfer(&self.transfer.id, TransferStatus::Completed);
                self.manager.record_download_completed(
                    &self.share_id,
                    self.sent_bytes,
                    self.count_as_download,
                );
            } else {
                self.manager
                    .finish_transfer(&self.transfer.id, TransferStatus::Cancelled);
            }
        }
    }
}

fn is_xss_risky_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "html" | "htm" | "xhtml" | "svg" | "xml" | "mhtml"
    )
}

fn build_content_disposition(file_name: &str, force_attachment: bool) -> String {
    let disp_type = if force_attachment {
        "attachment"
    } else {
        "inline"
    };
    let ascii_fallback: String = file_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let encoded = utf8_percent_encode(file_name, NON_ALPHANUMERIC).to_string();
    format!("{disp_type}; filename=\"{ascii_fallback}\"; filename*=UTF-8''{encoded}")
}

pub async fn serve_file(
    method: Method,
    headers: HeaderMap,
    path: &Path,
    share_id: &str,
    remote_addr: String,
    force_download: bool,
    buffer_bytes: usize,
    manager: Arc<ShareManager>,
) -> Response {
    let Ok(meta) = tokio::fs::metadata(path).await else {
        return (StatusCode::NOT_FOUND, "File not found").into_response();
    };
    if !meta.is_file() {
        return (StatusCode::BAD_REQUEST, "Not a file").into_response();
    }

    let file_size = meta.len();
    let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    let mtime_secs = modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let etag = format!("\"{file_size:x}-{mtime_secs:x}\"");
    let last_modified = httpdate::fmt_http_date(modified);

    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "download".to_string());

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let risky = is_xss_risky_extension(ext);
    let as_attachment = force_download || risky;

    let mime = mime_guess::from_path(path)
        .first_or_octet_stream()
        .to_string();

    let range_hdr = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let if_range_hdr = headers.get(header::IF_RANGE).and_then(|v| v.to_str().ok());

    let parsed_range = if check_if_range_matches(if_range_hdr, &etag, &last_modified) {
        parse_range_header(range_hdr, file_size)
    } else {
        RangeParseResult::NoneOrFallback
    };

    let (status, start, end) = match parsed_range {
        RangeParseResult::NoneOrFallback => {
            if file_size == 0 {
                let mut builder = Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_LENGTH, "0")
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::ETAG, &etag)
                    .header(header::LAST_MODIFIED, &last_modified)
                    .header(header::CONTENT_TYPE, &mime)
                    .header(
                        header::CONTENT_DISPOSITION,
                        build_content_disposition(&file_name, as_attachment),
                    )
                    .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
                if risky {
                    builder = builder.header(header::CONTENT_SECURITY_POLICY, "sandbox");
                }
                if method != Method::HEAD {
                    let transfer = manager.start_transfer(share_id, remote_addr, file_name, 0);
                    manager.finish_transfer(&transfer.id, TransferStatus::Completed);
                    manager.record_download_completed(share_id, 0, true);
                }
                return builder
                    .body(Body::empty())
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
            }
            (StatusCode::OK, 0, file_size - 1)
        }
        RangeParseResult::Single { start, end } => (StatusCode::PARTIAL_CONTENT, start, end),
        RangeParseResult::Unsatisfiable => {
            let mut res = (StatusCode::RANGE_NOT_SATISFIABLE, "Range Not Satisfiable").into_response();
            if let Ok(v) = HeaderValue::from_str(&format!("bytes */{file_size}")) {
                res.headers_mut().insert(header::CONTENT_RANGE, v);
            }
            return res;
        }
    };

    let content_len = end - start + 1;
    let count_as_download = status == StatusCode::OK || end + 1 == file_size;

    let mut builder = Response::builder().status(status);
    builder = builder
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, content_len.to_string())
        .header(header::ETAG, etag)
        .header(header::LAST_MODIFIED, last_modified)
        .header(header::CONTENT_TYPE, mime)
        .header(
            header::CONTENT_DISPOSITION,
            build_content_disposition(&file_name, as_attachment),
        )
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");

    if risky {
        builder = builder.header(header::CONTENT_SECURITY_POLICY, "sandbox");
    }

    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{file_size}"),
        );
    }

    if method == Method::HEAD {
        return builder
            .body(Body::empty())
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }

    let Ok(mut file) = tokio::fs::File::open(path).await else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Failed to open file").into_response();
    };

    let buf_size = buffer_bytes.clamp(64 * 1024, 4 * 1024 * 1024);
    file.set_max_buf_size(buf_size);

    if start > 0 {
        if file.seek(SeekFrom::Start(start)).await.is_err() {
            return (StatusCode::INTERNAL_SERVER_ERROR, "Seek failed").into_response();
        }
    }

    let take = file.take(content_len);
    let reader_stream = ReaderStream::with_capacity(take, buf_size);

    let transfer = manager.start_transfer(share_id, remote_addr, file_name, content_len);
    let tracked = TrackedFileStream {
        inner: reader_stream,
        transfer,
        manager,
        share_id: share_id.to_string(),
        expected_bytes: content_len,
        sent_bytes: 0,
        count_as_download,
        finished: false,
    };

    builder
        .body(Body::from_stream(tracked))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
