//! Private, fail-closed request-time canonical-path check for Caddy.
use anyhow::{ensure, Result};
use std::{
    fs,
    io::{Read, Write},
    os::unix::{
        fs::{FileTypeExt, MetadataExt, PermissionsExt},
        net::UnixListener,
    },
    path::{Component, Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};

fn decode(uri: &str) -> Result<PathBuf> {
    let bytes = uri.split('?').next().unwrap_or("").as_bytes();
    ensure!(bytes.first() == Some(&b'/'), "Invalid request path");
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            ensure!(i + 2 < bytes.len(), "Invalid encoding");
            let text = std::str::from_utf8(&bytes[i + 1..i + 3])?;
            out.push(u8::from_str_radix(text, 16)?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    ensure!(
        !out.contains(&0) && !out.contains(&b'\\'),
        "Invalid path character"
    );
    let path = PathBuf::from(String::from_utf8(out)?);
    ensure!(
        !path.components().any(|p| matches!(p, Component::ParentDir)),
        "Traversal rejected"
    );
    Ok(path)
}
fn hidden(path: &Path) -> bool {
    path.components().any(|p| match p {
        Component::Normal(v) => {
            let v = v.to_string_lossy().to_ascii_lowercase();
            v.starts_with(".env") || v == ".git" || v == "vendor"
        }
        _ => false,
    })
}
#[cfg(test)]
fn allowed(root: &Path, uri: &str) -> Result<bool> {
    allowed_with_roots(root, uri, &[])
}
fn allowed_with_roots(root: &Path, uri: &str, trusted: &[PathBuf]) -> Result<bool> {
    let path = decode(uri)?;
    if hidden(&path) {
        return Ok(false);
    }
    let root = root.canonicalize()?;
    let mut target = root.join(path.strip_prefix("/")?);
    // Missing Laravel routes are allowed through their nearest existing ancestor.
    // A broken symlink fails closed instead of falling back to its parent.
    while !target.exists() {
        if fs::symlink_metadata(&target).is_ok() {
            return Ok(false);
        }
        if !target.pop() {
            return Ok(false);
        }
    }
    let canonical = target.canonicalize()?;
    if let Ok(relative) = canonical.strip_prefix(&root) {
        return Ok(!hidden(relative));
    }
    for mount in trusted {
        ensure!(mount.is_absolute(), "Public link roots must be absolute");
        if let Ok(mount) = mount.canonicalize() {
            if let Ok(relative) = canonical.strip_prefix(mount) {
                return Ok(!hidden(relative));
            }
        }
    }
    // Laravel's intentional public storage mount is the only automatic outside-root allowance.
    if path.starts_with("/storage") {
        let storage = root
            .parent()
            .ok_or_else(|| anyhow::anyhow!("Missing project directory"))?
            .join("storage/app/public");
        if storage.exists() {
            let storage = storage.canonicalize()?;
            if root.join("storage").canonicalize().ok().as_ref() == Some(&storage) {
                if let Ok(relative) = canonical.strip_prefix(&storage) {
                    return Ok(!hidden(relative));
                }
            }
        }
    }
    Ok(false)
}
pub struct Guard {
    root: Arc<Mutex<PathBuf>>,
    stop: mpsc::Sender<()>,
    worker: Option<thread::JoinHandle<()>>,
    socket: PathBuf,
}
impl Guard {
    pub fn start(socket: PathBuf, root: PathBuf, trusted: Vec<PathBuf>) -> Result<Self> {
        if let Ok(m) = fs::symlink_metadata(&socket) {
            ensure!(
                m.file_type().is_socket() && m.uid() == unsafe { libc::geteuid() },
                "Unsafe web guard socket"
            );
            fs::remove_file(&socket)?;
        }
        let listener = UnixListener::bind(&socket)?;
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        let root = Arc::new(Mutex::new(root));
        let current = root.clone();
        let (stop, rx) = mpsc::channel();
        let worker = thread::spawn(move || loop {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
                    let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
                    let mut bytes = Vec::new();
                    let end = std::time::Instant::now() + Duration::from_millis(300);
                    while bytes.len() < 16384
                        && std::time::Instant::now() < end
                        && !bytes.ends_with(b"\r\n\r\n")
                    {
                        let mut byte = [0];
                        match stream.read(&mut byte) {
                            Ok(1) => bytes.push(byte[0]),
                            _ => break,
                        }
                    }
                    let valid = if bytes.ends_with(b"\r\n\r\n") {
                        std::str::from_utf8(&bytes)
                            .ok()
                            .and_then(|text| {
                                let paths: Vec<_> = text
                                    .lines()
                                    .filter_map(|l| l.split_once(':'))
                                    .filter(|(k, _)| k.eq_ignore_ascii_case("X-Forwarded-Uri"))
                                    .map(|(_, v)| v.trim())
                                    .collect();
                                if paths.len() != 1 {
                                    return None;
                                }
                                let root =
                                    current.lock().unwrap_or_else(|e| e.into_inner()).clone();
                                allowed_with_roots(&root, paths[0], &trusted).ok()
                            })
                            .unwrap_or(false)
                    } else {
                        false
                    };
                    let response = if valid { "200 OK" } else { "404 Not Found" };
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {response}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => break,
            }
            if rx.recv_timeout(Duration::from_millis(5)) != Err(mpsc::RecvTimeoutError::Timeout) {
                break;
            }
        });
        Ok(Self {
            root,
            stop,
            worker: Some(worker),
            socket,
        })
    }
    pub fn set_root(&self, root: PathBuf) {
        *self.root.lock().unwrap_or_else(|e| e.into_inner()) = root;
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
        let _ = fs::remove_file(&self.socket);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_targets_and_laravel_mount() {
        let base = std::env::temp_dir().join(format!("dammp-guard-{}", super::super::stamp()));
        let public = base.join("public");
        fs::create_dir_all(&public).unwrap();
        fs::write(base.join("secret"), "private").unwrap();
        std::os::unix::fs::symlink(base.join("secret"), public.join("linked")).unwrap();
        assert!(!allowed(&public, "/linked").unwrap());
        assert!(allowed_with_roots(&public, "/linked", std::slice::from_ref(&base)).unwrap());
        assert!(!allowed(&public, "/nested/%2eenv").unwrap());
        assert!(allowed(&public, "/new/laravel/route?q=yes").unwrap());
        fs::create_dir_all(base.join("storage/app/public")).unwrap();
        fs::write(base.join("storage/app/public/photo.txt"), "photo").unwrap();
        std::os::unix::fs::symlink(base.join("storage/app/public"), public.join("storage"))
            .unwrap();
        assert!(allowed(&public, "/storage/photo.txt").unwrap());
        std::os::unix::fs::symlink(base.join("secret"), base.join("storage/app/public/escape"))
            .unwrap();
        assert!(!allowed(&public, "/storage/escape").unwrap());
        fs::remove_dir_all(base).unwrap();
    }
}
