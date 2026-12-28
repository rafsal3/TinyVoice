//! Explicit, pinned HTTPS asset download with validated range resume and disk-space guards.
//! No audio or transcript ever enters this module.
use crate::catalog::Catalog;
use crate::pack::{self, InstallError};
use reqwest::StatusCode;
use reqwest::blocking::Client;
use reqwest::header::{CONTENT_RANGE, ETAG, IF_RANGE, RANGE};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::error::Error;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const DISK_SAFETY_MARGIN_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug)]
pub enum DownloadError {
    Catalog(String),
    UnknownAsset,
    Http(reqwest::Error),
    Io(io::Error),
    Integrity(InstallError),
    Canceled,
    SizeMismatch,
    HashMismatch,
    AlreadyInstalled,
    AlreadyInProgress,
    InsufficientSpace { available: u64, required: u64 },
}

impl fmt::Display for DownloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Catalog(e) => write!(f, "model catalog: {e}"),
            Self::UnknownAsset => write!(f, "unknown TinyASR asset"),
            Self::Http(e) => write!(f, "model download: {e}"),
            Self::Io(e) => write!(f, "model storage: {e}"),
            Self::Integrity(e) => write!(f, "existing model: {e}"),
            Self::Canceled => write!(f, "model download canceled"),
            Self::SizeMismatch => write!(f, "model download size mismatch"),
            Self::HashMismatch => write!(f, "model download SHA-256 mismatch"),
            Self::AlreadyInstalled => write!(f, "model already downloaded by another session"),
            Self::AlreadyInProgress => write!(f, "model download already in progress"),
            Self::InsufficientSpace {
                available,
                required,
            } => write!(
                f,
                "not enough free disk space: need {required} bytes, {available} available"
            ),
        }
    }
}

impl Error for DownloadError {}

impl From<io::Error> for DownloadError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<reqwest::Error> for DownloadError {
    fn from(value: reqwest::Error) -> Self {
        Self::Http(value)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PartialMeta {
    url: String,
    sha256: String,
    bytes: u64,
    #[serde(default)]
    etag: Option<String>,
}

struct LockGuard(PathBuf);

impl LockGuard {
    fn acquire(path: PathBuf) -> Result<Self, DownloadError> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    DownloadError::AlreadyInProgress
                } else {
                    DownloadError::Io(error)
                }
            })?;
        let _ = writeln!(file, "{}", std::process::id());
        Ok(Self(path))
    }
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[derive(Clone, Copy)]
struct DownloadSpec<'a> {
    filename: &'a str,
    bytes: u64,
    unpacked_bytes: Option<u64>,
    sha256: &'a str,
    url: &'a str,
}

/// Download only an asset in a validated, pinned official catalog. Caller must invoke this
/// after a deliberate user model-download action, on a background thread.
pub fn download_official(
    catalog: &Catalog,
    id: &str,
    dest_dir: &Path,
    cancel: &AtomicBool,
    progress: impl FnMut(u64, u64),
) -> Result<PathBuf, DownloadError> {
    catalog.validate().map_err(DownloadError::Catalog)?;
    let entry = catalog.find_entry(id).ok_or(DownloadError::UnknownAsset)?;
    let spec = DownloadSpec {
        filename: entry.filename,
        bytes: entry.bytes,
        unpacked_bytes: entry.unpacked_bytes,
        sha256: entry.sha256,
        url: entry.url,
    };
    let client = build_official_client()?;
    download_with_client(
        &client,
        spec,
        dest_dir,
        cancel,
        free_disk_bytes,
        progress,
    )
}

fn build_official_client() -> Result<Client, DownloadError> {
    Ok(Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(180))
        .redirect(Policy::custom(|attempt| {
            let trusted_host = attempt
                .url()
                .host_str()
                .is_some_and(|host| host == "huggingface.co" || host.ends_with(".hf.co"));
            if attempt.previous().len() >= 5 || attempt.url().scheme() != "https" || !trusted_host {
                attempt.error("unsafe or excessive model redirect")
            } else {
                attempt.follow()
            }
        }))
        .build()?)
}

#[cfg(unix)]
pub fn free_disk_bytes(path: &Path) -> io::Result<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let c_path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid path"))?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `c_path` is a valid NUL-terminated string and `stat` is a writable output buffer.
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), stat.as_mut_ptr()) };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `statvfs` returned 0, so `stat` is initialized.
    let stat = unsafe { stat.assume_init() };
    #[allow(clippy::unnecessary_cast)]
    let free = (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64);
    Ok(free)
}

#[cfg(not(unix))]
pub fn free_disk_bytes(_path: &Path) -> io::Result<u64> {
    // Windows native free-space check is wired in Phase 3; do not block builds on non-Unix.
    Ok(u64::MAX)
}

pub fn cleanup_partial(dest_dir: &Path, filename: &str) {
    let _ = fs::remove_file(part_path(dest_dir, filename));
    let _ = fs::remove_file(meta_path(dest_dir, filename));
}

fn part_path(dest_dir: &Path, filename: &str) -> PathBuf {
    dest_dir.join(format!(".tinyvoice-{filename}.part"))
}

fn meta_path(dest_dir: &Path, filename: &str) -> PathBuf {
    dest_dir.join(format!(".tinyvoice-{filename}.part.json"))
}

fn lock_path(dest_dir: &Path, filename: &str) -> PathBuf {
    dest_dir.join(format!(".tinyvoice-{filename}.lock"))
}

fn required_space(bytes: u64, unpacked_bytes: Option<u64>, already_downloaded: u64) -> u64 {
    let remaining_compressed = bytes.saturating_sub(already_downloaded);
    let unpacked = unpacked_bytes.unwrap_or_else(|| bytes.saturating_mul(2));
    remaining_compressed
        .saturating_add(unpacked)
        .saturating_add(DISK_SAFETY_MARGIN_BYTES)
}

fn download_with_client(
    client: &Client,
    spec: DownloadSpec<'_>,
    dest_dir: &Path,
    cancel: &AtomicBool,
    free_space: impl Fn(&Path) -> io::Result<u64>,
    mut progress: impl FnMut(u64, u64),
) -> Result<PathBuf, DownloadError> {
    fs::create_dir_all(dest_dir)?;
    let target = dest_dir.join(spec.filename);
    if target.exists() {
        pack::verify_compressed(&target, spec.bytes, spec.sha256)
            .map_err(DownloadError::Integrity)?;
        return Ok(target);
    }
    if cancel.load(Ordering::Acquire) {
        cleanup_partial(dest_dir, spec.filename);
        return Err(DownloadError::Canceled);
    }
    let _lock = LockGuard::acquire(lock_path(dest_dir, spec.filename))?;
    if target.exists() {
        pack::verify_compressed(&target, spec.bytes, spec.sha256)
            .map_err(DownloadError::Integrity)?;
        return Ok(target);
    }

    let part = part_path(dest_dir, spec.filename);
    let meta_file = meta_path(dest_dir, spec.filename);
    let (mut resume_from, mut saved_etag) = load_matching_partial(&part, &meta_file, spec);
    if resume_from >= spec.bytes {
        cleanup_partial(dest_dir, spec.filename);
        resume_from = 0;
        saved_etag = None;
    }

    let required = required_space(spec.bytes, spec.unpacked_bytes, resume_from);
    if let Ok(available) = free_space(dest_dir)
        && available < required
    {
        return Err(DownloadError::InsufficientSpace {
            available,
            required,
        });
    }

    for attempt in 0..2 {
        let mut request = client.get(spec.url);
        let trying_resume = attempt == 0 && resume_from > 0;
        if trying_resume {
            request = request.header(RANGE, format!("bytes={resume_from}-"));
            if let Some(etag) = &saved_etag {
                request = request.header(IF_RANGE, etag.as_str());
            }
        }
        let response = request.send()?;
        let status = response.status();
        let response_etag = response
            .headers()
            .get(ETAG)
            .and_then(|value| value.to_str().ok())
            .map(ToOwned::to_owned);

        if trying_resume && status == StatusCode::PARTIAL_CONTENT {
            let valid_range = response
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|raw| parse_content_range(raw) == Some((resume_from, spec.bytes - 1, spec.bytes)));
            let valid_length = response
                .content_length()
                .is_none_or(|len| len == spec.bytes - resume_from);
            let valid_etag = saved_etag
                .as_deref()
                .is_none_or(|expected| response_etag.as_deref().is_none_or(|actual| actual == expected));
            if !valid_range || !valid_length || !valid_etag {
                cleanup_partial(dest_dir, spec.filename);
                resume_from = 0;
                saved_etag = None;
                continue;
            }
            return finish_stream(
                response,
                dest_dir,
                &part,
                &meta_file,
                &target,
                spec,
                resume_from,
                response_etag.or(saved_etag),
                cancel,
                &mut progress,
            );
        }

        if trying_resume && status == StatusCode::RANGE_NOT_SATISFIABLE {
            cleanup_partial(dest_dir, spec.filename);
            resume_from = 0;
            saved_etag = None;
            continue;
        }

        let response = response.error_for_status()?;
        if response.content_length().is_some_and(|len| len != spec.bytes) {
            cleanup_partial(dest_dir, spec.filename);
            return Err(DownloadError::SizeMismatch);
        }
        cleanup_partial(dest_dir, spec.filename);
        return finish_stream(
            response,
            dest_dir,
            &part,
            &meta_file,
            &target,
            spec,
            0,
            response_etag,
            cancel,
            &mut progress,
        );
    }
    Err(DownloadError::SizeMismatch)
}

fn load_matching_partial(part: &Path, meta_file: &Path, spec: DownloadSpec<'_>) -> (u64, Option<String>) {
    let Ok(meta_text) = fs::read_to_string(meta_file) else {
        return (0, None);
    };
    let Ok(meta) = serde_json::from_str::<PartialMeta>(&meta_text) else {
        let _ = fs::remove_file(part);
        let _ = fs::remove_file(meta_file);
        return (0, None);
    };
    if meta.url != spec.url
        || meta.bytes != spec.bytes
        || !meta.sha256.eq_ignore_ascii_case(spec.sha256)
    {
        let _ = fs::remove_file(part);
        let _ = fs::remove_file(meta_file);
        return (0, None);
    }
    match fs::metadata(part) {
        Ok(stat) if stat.is_file() && stat.len() > 0 && stat.len() < spec.bytes => {
            (stat.len(), meta.etag)
        }
        _ => {
            let _ = fs::remove_file(part);
            let _ = fs::remove_file(meta_file);
            (0, None)
        }
    }
}

fn parse_content_range(header: &str) -> Option<(u64, u64, u64)> {
    let rest = header.trim().strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let start: u64 = start.parse().ok()?;
    let end: u64 = end.parse().ok()?;
    let total: u64 = total.parse().ok()?;
    if start <= end && end < total {
        Some((start, end, total))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn finish_stream(
    mut input: impl Read,
    dest_dir: &Path,
    part: &Path,
    meta_file: &Path,
    target: &Path,
    spec: DownloadSpec<'_>,
    resume_from: u64,
    etag: Option<String>,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(u64, u64),
) -> Result<PathBuf, DownloadError> {
    let meta = PartialMeta {
        url: spec.url.to_owned(),
        sha256: spec.sha256.to_ascii_lowercase(),
        bytes: spec.bytes,
        etag,
    };
    let meta_json = serde_json::to_vec(&meta)
        .map_err(|error| DownloadError::Io(io::Error::other(error)))?;
    fs::write(meta_file, meta_json)?;

    let mut hash = Sha256::new();
    let mut count = 0u64;
    let mut buf = [0u8; 64 * 1024];

    let mut output = if resume_from > 0 {
        let mut existing = File::open(part)?;
        loop {
            let n = existing.read(&mut buf)?;
            if n == 0 {
                break;
            }
            count += n as u64;
            if count > resume_from {
                cleanup_partial(dest_dir, spec.filename);
                return Err(DownloadError::SizeMismatch);
            }
            hash.update(&buf[..n]);
        }
        if count != resume_from {
            cleanup_partial(dest_dir, spec.filename);
            return Err(DownloadError::SizeMismatch);
        }
        progress(count, spec.bytes);
        OpenOptions::new().append(true).open(part)?
    } else {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(part)?
    };

    let stream_result = (|| -> Result<(), DownloadError> {
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err(DownloadError::Canceled);
            }
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            count += n as u64;
            if count > spec.bytes {
                return Err(DownloadError::SizeMismatch);
            }
            output.write_all(&buf[..n])?;
            hash.update(&buf[..n]);
            progress(count, spec.bytes);
        }
        output.flush()?;
        output.sync_all()?;
        if count != spec.bytes {
            return Err(DownloadError::SizeMismatch);
        }
        if format!("{:x}", hash.finalize()) != spec.sha256.to_ascii_lowercase() {
            return Err(DownloadError::HashMismatch);
        }
        fs::hard_link(part, target).map_err(|error| {
            if error.kind() == io::ErrorKind::AlreadyExists {
                DownloadError::AlreadyInstalled
            } else {
                DownloadError::Io(error)
            }
        })?;
        Ok(())
    })();

    match stream_result {
        Ok(()) => {
            cleanup_partial(dest_dir, spec.filename);
            Ok(target.to_path_buf())
        }
        Err(DownloadError::Canceled | DownloadError::SizeMismatch | DownloadError::HashMismatch) => {
            cleanup_partial(dest_dir, spec.filename);
            Err(stream_result.unwrap_err())
        }
        Err(error) => {
            // Preserve partial file on transient I/O or network failure so retry can resume.
            let _ = output.flush();
            let _ = output.sync_all();
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::io::BufReader;
    use std::net::TcpListener;
    use std::sync::atomic::AtomicU64;
    use std::thread;

    static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tinyvoice-dl-{label}-{}-{}",
            std::process::id(),
            TEST_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn spawn_server(
        handler: impl FnOnce(Vec<String>) -> Vec<u8> + Send + 'static,
    ) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut headers = Vec::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                headers.push(line.trim_end().to_owned());
            }
            let reply = handler(headers);
            let mut writer = stream;
            let _ = writer.write_all(&reply);
            let _ = writer.flush();
        });
        (format!("http://{addr}/model.tzf.gz"), handle)
    }

    fn spawn_two_request_server(
        first: impl FnOnce(Vec<String>) -> Vec<u8> + Send + 'static,
        second: impl FnOnce(Vec<String>) -> Vec<u8> + Send + 'static,
    ) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for handler in [
                Box::new(first) as Box<dyn FnOnce(Vec<String>) -> Vec<u8>>,
                Box::new(second),
            ] {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut headers = Vec::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    headers.push(line.trim_end().to_owned());
                }
                let reply = handler(headers);
                let mut writer = stream;
                let _ = writer.write_all(&reply);
                let _ = writer.flush();
            }
        });
        (format!("http://{addr}/model.tzf.gz"), handle)
    }

    fn http_response(status: &str, headers: &[(&str, String)], body: &[u8]) -> Vec<u8> {
        let mut out = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n", body.len());
        for (name, value) in headers {
            out.push_str(&format!("{name}: {value}\r\n"));
        }
        out.push_str("Connection: close\r\n\r\n");
        let mut bytes = out.into_bytes();
        bytes.extend_from_slice(body);
        bytes
    }

    #[test]
    fn parses_strict_content_range() {
        assert_eq!(parse_content_range("bytes 10-19/20"), Some((10, 19, 20)));
        assert_eq!(parse_content_range("bytes 20-19/20"), None);
        assert_eq!(parse_content_range("bytes 0-20/20"), None);
        assert_eq!(parse_content_range("items 0-9/10"), None);
    }

    #[test]
    fn resumes_only_valid_range_and_verifies_full_sha256() {
        let payload = b"0123456789abcdef".to_vec();
        let server_payload = payload.clone();
        let sha = format!("{:x}", Sha256::digest(&payload));
        let dir = temp_dir("resume");
        let (url, server) = spawn_server(move |headers| {
            let range = headers
                .iter()
                .find(|line| line.to_ascii_lowercase().starts_with("range:"))
                .cloned();
            assert!(range.is_some_and(|r| r.eq_ignore_ascii_case("range: bytes=6-")));
            http_response(
                "206 Partial Content",
                &[
                    ("Content-Range", "bytes 6-15/16".into()),
                    ("ETag", "\"v1\"".into()),
                ],
                &server_payload[6..],
            )
        });
        let spec = DownloadSpec {
            filename: "model.tzf.gz",
            bytes: 16,
            unpacked_bytes: Some(32),
            sha256: &sha,
            url: &url,
        };
        fs::write(part_path(&dir, spec.filename), &payload[..6]).unwrap();
        let meta = PartialMeta {
            url: url.clone(),
            sha256: sha.clone(),
            bytes: 16,
            etag: Some("\"v1\"".into()),
        };
        fs::write(meta_path(&dir, spec.filename), serde_json::to_vec(&meta).unwrap()).unwrap();
        let client = Client::builder().no_proxy().build().unwrap();
        let mut last = (0, 0);
        let out = download_with_client(
            &client,
            spec,
            &dir,
            &AtomicBool::new(false),
            |_| Ok(u64::MAX),
            |done, total| last = (done, total),
        )
        .unwrap();
        server.join().unwrap();
        assert_eq!(fs::read(out).unwrap(), b"0123456789abcdef");
        assert_eq!(last, (16, 16));
        assert!(!part_path(&dir, spec.filename).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_range_restarts_cleanly_from_zero() {
        let payload = b"abcdef0123456789".to_vec();
        let full = payload.clone();
        let sha = format!("{:x}", Sha256::digest(&payload));
        let dir = temp_dir("badrange");
        let (url, server) = spawn_two_request_server(
            move |_| {
                http_response(
                    "206 Partial Content",
                    &[("Content-Range", "bytes 0-15/16".into())],
                    &payload,
                )
            },
            move |headers| {
                assert!(
                    !headers
                        .iter()
                        .any(|line| line.to_ascii_lowercase().starts_with("range:"))
                );
                http_response("200 OK", &[], &full)
            },
        );
        let spec = DownloadSpec {
            filename: "model.tzf.gz",
            bytes: 16,
            unpacked_bytes: Some(32),
            sha256: &sha,
            url: &url,
        };
        fs::write(part_path(&dir, spec.filename), b"abcd").unwrap();
        let meta = PartialMeta {
            url: url.clone(),
            sha256: sha.clone(),
            bytes: 16,
            etag: None,
        };
        fs::write(meta_path(&dir, spec.filename), serde_json::to_vec(&meta).unwrap()).unwrap();
        let client = Client::builder().no_proxy().build().unwrap();
        let out = download_with_client(
            &client,
            spec,
            &dir,
            &AtomicBool::new(false),
            |_| Ok(u64::MAX),
            |_, _| {},
        )
        .unwrap();
        server.join().unwrap();
        assert_eq!(fs::read(out).unwrap(), b"abcdef0123456789");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_disk_full_hash_mismatch_cancel_and_preserves_existing() {
        let dir = temp_dir("errors");
        let payload = b"good-bytes".to_vec();
        let expected = format!("{:x}", Sha256::digest(&payload));
        let spec = DownloadSpec {
            filename: "model.tzf.gz",
            bytes: payload.len() as u64,
            unpacked_bytes: Some(32),
            sha256: &expected,
            url: "http://127.0.0.1:1/unused",
        };
        let client = Client::builder().no_proxy().build().unwrap();
        assert!(matches!(
            download_with_client(
                &client,
                spec,
                &dir,
                &AtomicBool::new(false),
                |_| Ok(10),
                |_, _| {},
            ),
            Err(DownloadError::InsufficientSpace { .. })
        ));

        let (bad_url, server) = spawn_server(|_| http_response("200 OK", &[], b"evil-bytes"));
        let bad_spec = DownloadSpec { url: &bad_url, ..spec };
        assert!(matches!(
            download_with_client(
                &client,
                bad_spec,
                &dir,
                &AtomicBool::new(false),
                |_| Ok(u64::MAX),
                |_, _| {},
            ),
            Err(DownloadError::HashMismatch)
        ));
        server.join().unwrap();
        assert!(!dir.join("model.tzf.gz").exists());
        assert!(!part_path(&dir, spec.filename).exists());

        fs::write(dir.join("model.tzf.gz"), &payload).unwrap();
        let cancel = AtomicBool::new(true);
        let out = download_with_client(
            &client,
            spec,
            &dir,
            &cancel,
            |_| Ok(u64::MAX),
            |_, _| {},
        )
        .unwrap();
        assert_eq!(fs::read(out).unwrap(), payload);

        let dir2 = temp_dir("cancel");
        assert!(matches!(
            download_with_client(
                &client,
                spec,
                &dir2,
                &AtomicBool::new(true),
                |_| Ok(u64::MAX),
                |_, _| {},
            ),
            Err(DownloadError::Canceled)
        ));
        assert!(!dir2.join("model.tzf.gz").exists());

        let _lock = LockGuard::acquire(lock_path(&dir2, spec.filename)).unwrap();
        assert!(matches!(
            download_with_client(
                &client,
                spec,
                &dir2,
                &AtomicBool::new(false),
                |_| Ok(u64::MAX),
                |_, _| {},
            ),
            Err(DownloadError::AlreadyInProgress)
        ));

        fs::remove_dir_all(dir).unwrap();
        fs::remove_dir_all(dir2).unwrap();
    }

    #[test]
    fn official_client_rejects_untrusted_redirect() {
        let (url, server) = spawn_server(|_| {
            http_response(
                "302 Found",
                &[("Location", "https://example.com/evil.gz".into())],
                b"",
            )
        });
        let client = build_official_client().unwrap();
        let err = client.get(url).send().unwrap_err();
        server.join().unwrap();
        assert!(err.is_redirect());
    }
}
