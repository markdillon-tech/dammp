//! Best-effort diagnostic retention, confined to explicitly named private logs.
use anyhow::{ensure, Context, Result};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, SystemTime},
};

pub const SIZE: u64 = 5 * 1024 * 1024;
const AGE: Duration = Duration::from_secs(7 * 24 * 3600);
const FILES: &[&str] = &[
    "manager.log",
    "mariadb.log",
    "php-fpm.log",
    "php-fpm-console.log",
    "php-errors.log",
    "caddy.log",
    "initialization.log",
];
static LOCK: Mutex<()> = Mutex::new(());

fn check(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            ensure!(
                m.is_file() && m.uid() == unsafe { libc::geteuid() } && m.nlink() == 1,
                "Log must be a regular owner-only file without links"
            );
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
fn open(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let m = file.metadata()?;
    ensure!(
        m.is_file() && m.nlink() == 1 && m.uid() == unsafe { libc::geteuid() },
        "Unsafe log file"
    );
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    Ok(file)
}
fn archive(path: &Path, n: usize) -> PathBuf {
    PathBuf::from(format!("{}.{n}", path.display()))
}
fn old(time: SystemTime, now: SystemTime, age: Duration) -> bool {
    now.duration_since(time).unwrap_or_default() > age
}
fn request_archives(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(stamp) = name
            .strip_prefix("web-access-")
            .and_then(|s| s.strip_suffix(".log.gz").or_else(|| s.strip_suffix(".log")))
        else {
            continue;
        };
        // Caddy's exact timestamped archive format; unrelated files are never candidates.
        if stamp.len() == 23
            && stamp.bytes().enumerate().all(|(i, b)| match i {
                4 | 7 | 13 | 16 => b == b'-',
                10 => b == b'T',
                19 => b == b'.',
                _ => b.is_ascii_digit(),
            })
        {
            check(&entry.path())?;
            paths.push(entry.path());
        }
    }
    paths.sort();
    paths.reverse();
    Ok(paths)
}
fn prune_requests(dir: &Path, now: SystemTime) -> Result<()> {
    for (i, p) in request_archives(dir)?.iter().enumerate() {
        if i >= 3 || old(fs::metadata(p)?.modified()?, now, AGE) {
            fs::remove_file(p)?;
        }
    }
    Ok(())
}
fn rotate(path: &Path, size: u64, age: Duration, now: SystemTime) -> Result<()> {
    // Validate every destination before removing or renaming anything.
    for n in 1..=3 {
        check(&archive(path, n))?;
    }
    if check(path)? {
        let mut active = open(path)?;
        let m = active.metadata()?;
        if m.len() > 0 && (m.len() >= size || old(m.modified()?, now, age)) {
            let temp = path.with_file_name(format!(
                "{}.rotation-pending",
                path.file_name().unwrap().to_string_lossy()
            ));
            // An interrupted attempt is deliberately retained for inspection, never overwritten.
            let mut output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&temp)
                .context("Pending log rotation needs inspection")?;
            let copied = (|| -> Result<()> {
                active.seek(SeekFrom::Start(m.len().saturating_sub(size)))?;
                std::io::copy(&mut (&mut active).take(size), &mut output)?;
                output.sync_all()?;
                if check(&archive(path, 3))? {
                    fs::remove_file(archive(path, 3))?;
                }
                for n in (1..=2).rev() {
                    if check(&archive(path, n))? {
                        fs::rename(archive(path, n), archive(path, n + 1))?;
                    }
                }
                fs::rename(&temp, archive(path, 1))?;
                // Keep the inode: running services retain their append descriptors.
                // A concurrent external write in this copy/truncate window can be lost.
                active.set_len(0)?;
                active.sync_all()?;
                Ok(())
            })();
            copied?;
        }
    }
    for n in 1..=3 {
        let p = archive(path, n);
        if check(&p)? && old(fs::metadata(&p)?.modified()?, now, age) {
            fs::remove_file(p)?;
        }
    }
    Ok(())
}
pub fn maintain(dir: &Path) -> Result<()> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::core::private_dir(dir)?;
    let mut failures = Vec::new();
    for name in FILES {
        if let Err(e) = rotate(&dir.join(name), SIZE, AGE, SystemTime::now()) {
            failures.push(format!("{name}: {e}"));
        }
    }
    if let Err(e) = prune_requests(dir, SystemTime::now()) {
        failures.push(format!("web-access.log: {e}"));
    }
    ensure!(
        failures.is_empty(),
        "Log retention needs attention: {}",
        failures.join("; ")
    );
    Ok(())
}
pub fn append(path: &Path, event: &str) -> Result<()> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    rotate(path, SIZE, AGE, SystemTime::now())?;
    let mut f = open(path)?;
    f.seek(SeekFrom::End(0))?;
    writeln!(f, "{} {event}", crate::core::stamp())?;
    Ok(())
}
fn read_tail(path: &Path, limit: u64) -> Result<Vec<u8>> {
    if !check(path)? {
        return Ok(Vec::new());
    }
    let mut f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let length = f.metadata()?.len();
    f.seek(SeekFrom::Start(length.saturating_sub(limit)))?;
    let mut out = Vec::new();
    f.take(limit).read_to_end(&mut out)?;
    if length > limit {
        if let Some(newline) = out.iter().position(|b| *b == b'\n') {
            out.drain(..=newline);
        }
    }
    Ok(out)
}
pub fn tail(dir: &Path, name: &str) -> Result<String> {
    ensure!(
        FILES.contains(&name) || name == "web-access.log",
        "Unknown log"
    );
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::core::private_dir(dir)?;
    let path = dir.join(name);
    let mut bytes = if name == "web-access.log" {
        if let Some(p) = request_archives(dir)?.first() {
            if p.extension().is_some_and(|ext| ext == "gz") {
                let file = OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW)
                    .open(p)?;
                let mut decoded = Vec::new();
                flate2::read::GzDecoder::new(file)
                    .take(SIZE + 1)
                    .read_to_end(&mut decoded)?;
                ensure!(
                    decoded.len() as u64 <= SIZE,
                    "Request archive exceeds its read limit"
                );
                decoded.split_off(decoded.len().saturating_sub(65536))
            } else {
                read_tail(p, 65536)?
            }
        } else {
            Vec::new()
        }
    } else {
        read_tail(&archive(&path, 1), 65536)?
    };
    bytes.extend(read_tail(&path, 65536)?);
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<_> = text.lines().rev().take(80).collect();
    Ok(lines.into_iter().rev().collect::<Vec<_>>().join("\n"))
}

pub struct Maintenance {
    stop: mpsc::Sender<()>,
    worker: Option<thread::JoinHandle<()>>,
    error: Arc<Mutex<Option<String>>>,
}
impl Maintenance {
    pub fn start(dir: PathBuf) -> Self {
        let (stop, rx) = mpsc::channel();
        let error = Arc::new(Mutex::new(None));
        let status = error.clone();
        let worker = thread::spawn(move || loop {
            let result = maintain(&dir).err().map(|e| e.to_string());
            *status.lock().unwrap_or_else(|e| e.into_inner()) = result;
            if rx.recv_timeout(Duration::from_secs(5)) != Err(mpsc::RecvTimeoutError::Timeout) {
                break;
            }
        });
        Self {
            stop,
            worker: Some(worker),
            error,
        }
    }
    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}
impl Drop for Maintenance {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "dammp-log-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        crate::core::private_dir(&p).unwrap();
        p
    }
    #[test]
    fn rotation_keeps_writer_and_bounded_archives() {
        let dir = fixture();
        let p = dir.join("manager.log");
        let mut writer = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&p)
            .unwrap();
        for i in 0..5 {
            writeln!(writer, "entry-{i}-padding-padding").unwrap();
            rotate(&p, 16, AGE, SystemTime::now()).unwrap();
            assert!(fs::metadata(archive(&p, 1)).unwrap().len() <= 16);
        }
        writeln!(writer, "still-writing").unwrap();
        assert!(fs::read_to_string(&p).unwrap().contains("still-writing"));
        assert!(!archive(&p, 4).exists());
        assert_eq!(
            fs::metadata(archive(&p, 3)).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(tail(&dir, "manager.log").unwrap().contains("still-writing"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn expiry_and_unknown_files() {
        let dir = fixture();
        let p = dir.join("caddy.log");
        fs::write(archive(&p, 1), "old").unwrap();
        fs::write(dir.join("personal.log"), "keep").unwrap();
        rotate(
            &p,
            16,
            AGE,
            SystemTime::now() + AGE + Duration::from_secs(2),
        )
        .unwrap();
        assert!(!archive(&p, 1).exists());
        assert!(dir.join("personal.log").exists());
        assert!(tail(&dir, "../secrets").is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn request_retention_and_compressed_tail() {
        let dir = fixture();
        for day in 10..=13 {
            let p = dir.join(format!("web-access-2026-11-{day}T12-00-00.000.log.gz"));
            let mut encoder = flate2::write::GzEncoder::new(
                File::create(p).unwrap(),
                flate2::Compression::default(),
            );
            writeln!(encoder, "request-day-{day}").unwrap();
            encoder.finish().unwrap();
        }
        let unknown = dir.join("web-access-personal.log.gz");
        fs::write(&unknown, "untouched").unwrap();
        fs::write(dir.join("web-access.log"), "current-request\n").unwrap();
        prune_requests(&dir, SystemTime::now()).unwrap();
        assert_eq!(request_archives(&dir).unwrap().len(), 3);
        let text = tail(&dir, "web-access.log").unwrap();
        assert_eq!(text, "request-day-13\ncurrent-request");
        prune_requests(&dir, SystemTime::now() + AGE + Duration::from_secs(2)).unwrap();
        assert!(request_archives(&dir).unwrap().is_empty());
        assert!(unknown.exists());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn maintenance_reports_and_recovers_without_manager_work() {
        let dir = fixture();
        let p = dir.join("manager.log");
        fs::write(&p, vec![b'x'; SIZE as usize]).unwrap();
        std::os::unix::fs::symlink(&p, archive(&p, 1)).unwrap();
        let worker = Maintenance::start(dir.clone());
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while worker.error().is_none() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(worker.error().unwrap().contains("manager.log"));
        fs::remove_file(archive(&p, 1)).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(7);
        while worker.error().is_some() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(worker.error().is_none());
        assert_eq!(fs::metadata(&p).unwrap().len(), 0);
        assert_eq!(fs::metadata(archive(&p, 1)).unwrap().len(), SIZE);
        drop(worker);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn links_and_failed_archive_preserve_active() {
        let dir = fixture();
        let p = dir.join("php-fpm.log");
        fs::write(&p, "keep original data").unwrap();
        std::os::unix::fs::symlink(&p, archive(&p, 1)).unwrap();
        assert!(rotate(&p, 4, AGE, SystemTime::now()).is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), "keep original data");
        fs::remove_file(archive(&p, 1)).unwrap();
        fs::create_dir(dir.join("php-fpm.log.rotation-pending")).unwrap();
        assert!(rotate(&p, 4, AGE, SystemTime::now()).is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), "keep original data");
        fs::remove_dir_all(dir).unwrap();
    }
}
