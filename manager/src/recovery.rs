//! Backup publication and independent service recovery. Never scans/deletes old backups.
use anyhow::{ensure, Context, Result};
use std::{
    fs::{self, File},
    path::{Component, Path, PathBuf},
};

pub struct BackupDir {
    stage: PathBuf,
    destination: PathBuf,
    published: bool,
}
impl BackupDir {
    pub fn new(base: &Path, name: &str) -> Result<Self> {
        ensure!(
            Path::new(name).components().count() == 1
                && matches!(
                    Path::new(name).components().next(),
                    Some(Component::Normal(_))
                ),
            "Invalid backup name"
        );
        super::private_dir(base)?;
        let stage = base.join(format!(".dammp-incomplete-{name}"));
        let destination = base.join(name);
        ensure!(!destination.exists(), "Backup destination already exists");
        fs::create_dir(&stage)
            .context("Backup staging destination already exists or is unavailable")?;
        super::private_dir(&stage)?;
        Ok(Self {
            stage,
            destination,
            published: false,
        })
    }
    pub fn path(&self) -> &Path {
        &self.stage
    }
    pub fn publish(mut self) -> Result<PathBuf> {
        for name in ["database.sql", "site.tar.gz", "manifest.json"] {
            let path = self.stage.join(name);
            ensure!(path.is_file() && !path.is_symlink(), "Backup is incomplete");
            File::open(path)?.sync_all()?;
        }
        File::open(&self.stage)?.sync_all()?;
        ensure!(
            !self.destination.exists(),
            "Backup destination already exists"
        );
        fs::rename(&self.stage, &self.destination)?;
        self.published = true;
        File::open(self.destination.parent().unwrap())?
            .sync_all()
            .with_context(|| {
                format!(
                    "Backup published at {}, but directory sync failed",
                    self.destination.display()
                )
            })?;
        Ok(self.destination.clone())
    }
}
impl Drop for BackupDir {
    fn drop(&mut self) {
        // Only the staging directory created by this live operation is eligible.
        // A killed manager cannot run Drop: its reserved incomplete folder stays for review.
        if !self.published {
            let _ = fs::remove_dir_all(&self.stage);
        }
    }
}
pub fn resume(before: [bool; 2], mut start: impl FnMut(usize) -> Result<()>) -> Result<()> {
    let mut errors = Vec::new();
    for (index, wanted, name) in [(1, before[0], "PHP-FPM"), (2, before[1], "Caddy")] {
        if wanted {
            if let Err(error) = start(index) {
                errors.push(format!("{name}: {error:#}"));
            }
        }
    }
    ensure!(
        errors.is_empty(),
        "Service recovery needs attention: {}",
        errors.join("; ")
    );
    Ok(())
}
pub fn notice(base: &Path) -> String {
    let count = fs::read_dir(base)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with(".dammp-incomplete-")
                        && e.file_type().is_ok_and(|t| t.is_dir())
                })
                .count()
        })
        .unwrap_or(0);
    if count == 0 {
        String::new()
    } else {
        format!("{count} interrupted backup(s) need review in the backups folder. Incomplete folders cannot be restored; no files were automatically removed.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    fn fixture() -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "dammp-recovery-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        super::super::private_dir(&p).unwrap();
        p
    }
    #[test]
    fn both_services_attempted_and_both_errors_retained() {
        let mut calls = Vec::new();
        let e = resume([true, true], |i| {
            calls.push(i);
            anyhow::bail!("failure-{i}")
        })
        .unwrap_err()
        .to_string();
        assert_eq!(calls, vec![1, 2]);
        assert!(
            e.contains("PHP-FPM")
                && e.contains("Caddy")
                && e.contains("failure-1")
                && e.contains("failure-2")
        );
        let mut calls = Vec::new();
        resume([false, true], |i| {
            calls.push(i);
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, vec![2]);
    }
    #[test]
    fn disk_full_failure_does_not_publish_or_touch_existing_backups() {
        let base = fixture();
        fs::create_dir(base.join("existing")).unwrap();
        fs::write(base.join("existing/sentinel"), "keep").unwrap();
        let result: Result<()> = (|| {
            let stage = BackupDir::new(&base, "test")?;
            fs::write(stage.path().join("database.sql"), "partial")?;
            Err(std::io::Error::from_raw_os_error(libc::ENOSPC).into())
        })();
        assert!(result.is_err());
        assert!(!base.join("test").exists());
        assert!(!base.join(".dammp-incomplete-test").exists());
        assert_eq!(
            fs::read_to_string(base.join("existing/sentinel")).unwrap(),
            "keep"
        );
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn only_complete_backup_is_published_and_incomplete_notice_is_read_only() {
        let base = fixture();
        let stage = BackupDir::new(&base, "good").unwrap();
        for name in ["database.sql", "site.tar.gz", "manifest.json"] {
            fs::write(stage.path().join(name), "synthetic").unwrap();
        }
        assert!(!base.join("good").exists());
        let published = stage.publish().unwrap();
        assert_eq!(published, base.join("good"));
        let interrupted = base.join(".dammp-incomplete-old");
        fs::create_dir(&interrupted).unwrap();
        assert!(notice(&base).contains("1 interrupted"));
        assert!(interrupted.exists());
        assert!(published.exists());
        fs::remove_dir_all(base).unwrap();
    }
}
