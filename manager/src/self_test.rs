//! Generated-only self-test. Refuses to construct a Stack outside its marked HOME.
use crate::core::{self, Stack};
use anyhow::{ensure, Context, Result};
use std::{fs, path::Path, time::Duration};

pub fn run() -> Result<()> {
    let home = std::path::PathBuf::from(std::env::var("HOME")?);
    ensure!(
        home.parent() == Some(Path::new("/private/tmp"))
            && home
                .file_name()
                .context("Missing HOME name")?
                .to_string_lossy()
                .starts_with("dammp64-")
            && fs::read_to_string(home.join(".dammp-self-test"))? == "disposable-only",
        "Generated self-test requires the marked disposable HOME created by scripts/test-self.py"
    );
    let mut stack = Stack::new()?;
    stack.setup()?;
    stack.start()?;
    ensure!(
        stack
            .sql("SELECT @@datadir;")?
            .contains(&home.display().to_string()),
        "Wrong self-test datadir"
    );
    let cases = [
        ("empty-schema", "-- Deliberately empty schema\n", 0),
        ("empty-table", "CREATE TABLE empty_items(id BIGINT PRIMARY KEY, note TEXT NULL) ENGINE=InnoDB;", 1),
        ("unicode-null", "SET NAMES utf8mb4; CREATE TABLE items(id INT PRIMARY KEY, value TEXT NULL) ENGINE=InnoDB; INSERT INTO items VALUES(1,'中文 café 😀 مرحبا'),(2,NULL),(3,''),(4,'line one\\nline two');", 1),
        ("binary-large", "CREATE TABLE payloads(id INT PRIMARY KEY, payload LONGBLOB, note LONGTEXT) ENGINE=InnoDB; INSERT INTO payloads VALUES(1,UNHEX('0001FF00275C0D0A'),REPEAT('a',1048576));", 1),
        ("relations", "CREATE TABLE parents(id INT PRIMARY KEY, name VARCHAR(100) UNIQUE) ENGINE=InnoDB; CREATE TABLE children(id INT PRIMARY KEY, parent_id INT, amount DECIMAL(20,6), INDEX(parent_id), FOREIGN KEY(parent_id) REFERENCES parents(id)) ENGINE=InnoDB; INSERT INTO parents VALUES(1,'one'); INSERT INTO children VALUES(1,1,123456789.123456);", 2),
        ("generated-columns", "CREATE TABLE totals(id INT PRIMARY KEY, units INT, price DECIMAL(10,2), total DECIMAL(12,2) AS (units * price) STORED, INDEX(total)) ENGINE=InnoDB; INSERT INTO totals(id,units,price) VALUES(1,3,12.50);", 1),
        ("transactions", "CREATE TABLE entries(id INT PRIMARY KEY) ENGINE=InnoDB; START TRANSACTION; INSERT INTO entries VALUES(1); COMMIT; START TRANSACTION; INSERT INTO entries VALUES(2); ROLLBACK;", 1),
    ];
    let mut checks = Vec::new();
    let mut persisted = Vec::new();
    let site = stack.root.join("www");
    let sentinel = site.join("self-test-sentinel.txt");
    core::write_private(&sentinel, "generated disposable site sentinel\n")?;
    for (label, sql, expected) in cases {
        // Avoid timestamp name collisions even on very fast hosts.
        std::thread::sleep(Duration::from_millis(2));
        let fixture = home.join(format!("{label}.sql"));
        core::write_private(&fixture, sql)?;
        let fixture_hash = core::hash(&fixture)?;
        let name = stack.import(&fixture)?;
        ensure!(
            stack.counts(&name)?.trim() == expected.to_string(),
            "{label}: object count mismatch"
        );
        let before = stack.fingerprint(&name)?;
        let backup = stack.backup(&name)?;
        let restored = stack.restore(&backup)?;
        ensure!(restored != name, "{label}: restore reused source");
        ensure!(
            stack.fingerprint(&restored)? == before,
            "{label}: restore fingerprint mismatch"
        );
        ensure!(
            stack.fingerprint(&name)? == before,
            "{label}: source changed"
        );
        ensure!(
            core::hash(&fixture)? == fixture_hash,
            "{label}: fixture changed"
        );
        ensure!(
            fs::read_to_string(
                stack
                    .root
                    .join("recovered-sites")
                    .join(&restored)
                    .join("self-test-sentinel.txt")
            )? == fs::read_to_string(&sentinel)?,
            "{label}: recovered site mismatch"
        );
        if label == "transactions" {
            ensure!(
                stack
                    .sql(&format!(
                        "SELECT GROUP_CONCAT(id) FROM `{restored}`.entries;"
                    ))?
                    .trim()
                    == "1",
                "Rolled-back row survived"
            );
        }
        if label == "binary-large" {
            ensure!(
                stack
                    .sql(&format!(
                        "SELECT HEX(payload),CHAR_LENGTH(note) FROM `{restored}`.payloads;"
                    ))?
                    .trim()
                    == "0001FF00275C0D0A\t1048576",
                "Binary or large value changed"
            );
        }
        persisted.push((restored, before));
        checks.push(serde_json::json!({"case":label,"passed":true,"objects":expected}));
        println!(
            "PASS: generated {label} import, backup, separate restore and source preservation"
        );
    }
    stack.stop()?;
    stack.start()?;
    for (name, hash) in persisted {
        ensure!(stack.fingerprint(&name)? == hash, "Restart changed {name}");
    }
    stack.stop()?;
    checks.push(serde_json::json!({"case":"restart-all-fixtures","passed":true}));
    core::write_private(
        &home.join("self-test-result.json"),
        &serde_json::to_string_pretty(&checks)?,
    )?;
    println!("PASS: all generated fixtures survived restart");
    Ok(())
}
