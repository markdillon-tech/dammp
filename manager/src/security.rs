use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct RestoreLimits {
    pub max_expanded_bytes: u64,
    pub max_file_bytes: u64,
    pub max_entries: u64,
    pub max_seconds: u64,
}
impl Default for RestoreLimits {
    fn default() -> Self {
        Self {
            max_expanded_bytes: 4 * 1024 * 1024 * 1024,
            max_file_bytes: 1024 * 1024 * 1024,
            max_entries: 100_000,
            max_seconds: 120,
        }
    }
}
struct Budget<R> {
    inner: R,
    left: u64,
    deadline: Instant,
}
impl<R: Read> Read for Budget<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if Instant::now() >= self.deadline {
            return Err(std::io::Error::other("Restore time limit exceeded"));
        }
        if buf.is_empty() {
            return Ok(0);
        }
        // Probe EOF at the boundary, rather than silently treating quota exhaustion as EOF.
        if self.left == 0 {
            let mut one = [0];
            return if self.inner.read(&mut one)? == 0 {
                Ok(0)
            } else {
                Err(std::io::Error::other(
                    "Restore expanded-size limit exceeded",
                ))
            };
        }
        let length = buf.len().min(self.left.min(usize::MAX as u64) as usize);
        let n = self.inner.read(&mut buf[..length])?;
        self.left -= n as u64;
        Ok(n)
    }
}
fn relative(path: &Path) -> Result<PathBuf> {
    let mut safe = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(p) => safe.push(p),
            Component::RootDir | Component::CurDir => {}
            _ => anyhow::bail!("Unsafe archive path rejected"),
        }
    }
    Ok(safe)
}
/// Decode before SQL import, into a newly created private staging directory only.
pub fn extract<R: Read>(reader: R, destination: &Path, limits: &RestoreLimits) -> Result<()> {
    ensure!(
        limits.max_expanded_bytes > 0
            && limits.max_file_bytes > 0
            && limits.max_file_bytes <= limits.max_expanded_bytes
            && limits.max_entries > 0
            && limits.max_seconds > 0,
        "Restore limits must be nonzero; file limit cannot exceed total limit"
    );
    let deadline = Instant::now()
        .checked_add(Duration::from_secs(limits.max_seconds))
        .context("Restore time limit is too large")?;
    let budget = Budget {
        inner: reader,
        left: limits.max_expanded_bytes,
        deadline,
    };
    let mut archive = tar::Archive::new(budget);
    archive.set_mask(0o077);
    archive.set_preserve_permissions(false);
    archive.set_preserve_ownerships(false);
    archive.set_unpack_xattrs(false);
    for (i, entry) in archive.entries()?.enumerate() {
        ensure!(
            (i as u64) < limits.max_entries,
            "Restore entry-count limit exceeded"
        );
        ensure!(Instant::now() < deadline, "Restore time limit exceeded");
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        if !(kind.is_file() || kind.is_dir()) {
            continue;
        }
        ensure!(
            !kind.is_file() || entry.size() <= limits.max_file_bytes,
            "Restore individual-file limit exceeded"
        );
        let path = relative(&entry.path()?)?;
        let mode = entry.header().mode()?;
        ensure!(
            entry.unpack_in(destination)?,
            "Unsafe archive path rejected"
        );
        let target = destination.join(path);
        ensure!(!target.is_symlink(), "Restored links are not allowed");
        fs::set_permissions(
            &target,
            fs::Permissions::from_mode(if kind.is_dir() {
                0o700
            } else {
                0o600 | (mode & 0o100)
            }),
        )?;
        // Include directories implicitly created for nested regular files.
        let mut parent = target.parent();
        while let Some(p) = parent {
            if !p.starts_with(destination) {
                break;
            }
            fs::set_permissions(p, fs::Permissions::from_mode(0o700))?;
            if p == destination {
                break;
            }
            parent = p.parent();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    fn fixture() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "dammp-extract-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        crate::core::private_dir(&p).unwrap();
        p
    }
    fn archive(count: usize, size: usize, mode: u32) -> Vec<u8> {
        let mut tar = tar::Builder::new(Vec::new());
        for i in 0..count {
            let mut h = tar::Header::new_gnu();
            h.set_size(size as u64);
            h.set_mode(mode);
            h.set_cksum();
            tar.append_data(
                &mut h,
                format!("nested/file-{i}"),
                Cursor::new(vec![b'a'; size]),
            )
            .unwrap();
        }
        tar.into_inner().unwrap()
    }
    #[test]
    fn private_permissions_keep_owner_execution() {
        let p = fixture();
        extract(
            Cursor::new(archive(1, 4, 0o7777)),
            &p,
            &RestoreLimits::default(),
        )
        .unwrap();
        assert_eq!(
            fs::metadata(p.join("nested/file-0"))
                .unwrap()
                .permissions()
                .mode()
                & 0o7777,
            0o700
        );
        assert_eq!(
            fs::metadata(p.join("nested")).unwrap().permissions().mode() & 0o777,
            0o700
        );
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn file_count_and_decoded_byte_limits_are_enforced() {
        let p = fixture();
        let data = archive(2, 32, 0o666);
        let mut limits = RestoreLimits::default();
        limits.max_entries = 1;
        assert!(extract(Cursor::new(&data), &p, &limits)
            .unwrap_err()
            .to_string()
            .contains("entry-count"));
        limits.max_entries = 3;
        limits.max_file_bytes = 16;
        assert!(extract(Cursor::new(&data), &p, &limits)
            .unwrap_err()
            .to_string()
            .contains("individual-file"));
        limits.max_file_bytes = 512;
        limits.max_expanded_bytes = 600;
        assert!(extract(Cursor::new(&data), &p, &limits).is_err());
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn decode_time_budget_is_enforced() {
        struct Slow(std::io::Cursor<Vec<u8>>);
        impl Read for Slow {
            fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                std::thread::sleep(Duration::from_millis(1100));
                self.0.read(b)
            }
        }
        let p = fixture();
        let mut limits = RestoreLimits::default();
        limits.max_seconds = 1;
        assert!(extract(Slow(Cursor::new(archive(1, 4, 0o600))), &p, &limits).is_err());
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn traversal_and_invalid_limits_rejected() {
        assert!(relative(Path::new("../../outside")).is_err());
        assert_eq!(
            relative(Path::new("/inside/file")).unwrap(),
            PathBuf::from("inside/file")
        );
        let p = fixture();
        let mut limits = RestoreLimits::default();
        limits.max_seconds = 0;
        assert!(extract(Cursor::new(archive(1, 4, 0o600)), &p, &limits).is_err());
        fs::remove_dir_all(p).unwrap();
    }
}
