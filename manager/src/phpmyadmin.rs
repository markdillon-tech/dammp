use super::{hash, private_dir, security, stamp, write_private};
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

const DIGEST: &str = include_str!("../../components/phpmyadmin/vendor-bundle.sha256");
fn bundle() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("DAMMP_VENDOR_BUNDLE") {
        return Ok(path.into());
    }
    let exe = std::env::current_exe()?;
    let resource = exe
        .parent()
        .context("Executable directory unavailable")?
        .join("../Resources/phpmyadmin-vendor.tar.gz");
    if resource.is_file() {
        return Ok(resource);
    }
    Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join("../work/phpmyadmin-vendor.tar.gz"))
}
pub fn update(root: &Path) -> Result<()> {
    let pma = root.join("phpmyadmin");
    if !pma.join("index.php").exists() {
        return Ok(());
    }
    let version = fs::read_to_string(pma.join("libraries/classes/Version.php"))?;
    ensure!(
        version.contains("'5.2.3'"),
        "phpMyAdmin base changed; review the compatible dependency overlay before updating"
    );
    let marker = pma.join("vendor/.dammp-bundle-sha256");
    if fs::read_to_string(&marker)
        .ok()
        .is_some_and(|s| s.trim() == DIGEST.trim())
    {
        return Ok(());
    }
    let archive = bundle()?;
    ensure!(
        hash(&archive)
            .context("Private phpMyAdmin bundle is missing; run scripts/prepare-phpmyadmin.py")?
            == DIGEST.trim(),
        "Private phpMyAdmin bundle checksum mismatch"
    );
    private_dir(&pma)?;
    ensure!(
        !pma.join("vendor").is_symlink(),
        "Linked phpMyAdmin vendor directory is not supported"
    );
    let staging = root.join(format!("pma-vendor-stage-{}", stamp()));
    ensure!(!staging.exists(), "Private vendor staging already exists");
    private_dir(&staging)?;
    let result = (|| -> Result<()> {
        let limits = security::RestoreLimits {
            max_expanded_bytes: 256 * 1024 * 1024,
            max_file_bytes: 32 * 1024 * 1024,
            max_entries: 20_000,
            max_seconds: Duration::from_secs(120).as_secs(),
        };
        security::extract(
            flate2::read::GzDecoder::new(fs::File::open(archive)?),
            &staging,
            &limits,
        )?;
        ensure!(
            staging.join("vendor/autoload.php").is_file(),
            "Vendor bundle is incomplete"
        );
        write_private(&staging.join("vendor/.dammp-bundle-sha256"), DIGEST)?;
        let previous = root.join(format!("pma-vendor-previous-{}", stamp()));
        ensure!(!previous.exists(), "Previous vendor staging already exists");
        fs::rename(pma.join("vendor"), &previous)?;
        if let Err(e) = fs::rename(staging.join("vendor"), pma.join("vendor")) {
            fs::rename(&previous, pma.join("vendor"))
                .context("Vendor update failed and rollback needs inspection")?;
            return Err(e.into());
        }
        // Only superseded library files; config, sessions, databases and backups are separate.
        fs::remove_dir_all(previous)?;
        Ok(())
    })();
    if staging.exists() {
        fs::remove_dir_all(staging)?;
    }
    result
}
