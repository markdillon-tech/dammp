#[path = "../../../manager/src/core.rs"]
mod core;
#[path = "../../../manager/src/health.rs"]
mod health;
#[path = "../../../manager/src/logs.rs"]
mod logs;
use std::{
    io::{BufRead, Write},
    path::Path,
};
fn main() -> anyhow::Result<()> {
    unsafe {
        libc::umask(0o077);
    }
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).is_some_and(|s| s == "--service-guard") {
        return core::service_guard(&args[2..]);
    }
    let home = std::path::PathBuf::from(std::env::var("HOME")?);
    anyhow::ensure!(
        home.parent() == Some(Path::new("/private/tmp"))
            && home
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("dr63-")
            && std::fs::read_to_string(home.join(".dammp-recovery-test"))? == "disposable-only",
        "Recovery harness requires its disposable HOME marker"
    );
    let mut stack = core::Stack::new()?;
    stack.setup()?;
    stack.start()?;
    anyhow::ensure!(
        stack
            .sql("SELECT @@datadir;")?
            .contains(&home.display().to_string()),
        "Wrong database runtime"
    );
    println!("READY");
    std::io::stdout().flush()?;
    for line in std::io::stdin().lock().lines() {
        let request: serde_json::Value = serde_json::from_str(&line?)?;
        let value = request["value"].as_str().unwrap_or("");
        let result: anyhow::Result<serde_json::Value> = (|| {
            Ok(match request["action"].as_str() {
                Some("sql") => stack.sql(value)?.into(),
                Some("backup") => stack.backup(value)?.display().to_string().into(),
                Some("restore") => stack.restore(Path::new(value))?.into(),
                Some("fingerprint") => stack.fingerprint(value)?.into(),
                Some("status") => serde_json::json!(stack.statuses()),
                Some("notice") => stack.recovery_notice().into(),
                Some("health") => format!("{:?}", stack.health().map(|h| h.state)).into(),
                Some("start") => {
                    stack.start_service(request["index"].as_u64().unwrap() as usize)?;
                    true.into()
                }
                Some("stop") => {
                    stack.stop_service(request["index"].as_u64().unwrap() as usize)?;
                    true.into()
                }
                Some("file_limit") => {
                    let n = request["bytes"].as_u64().unwrap();
                    let lim = libc::rlimit {
                        rlim_cur: n,
                        rlim_max: libc::RLIM_INFINITY,
                    };
                    anyhow::ensure!(
                        unsafe { libc::setrlimit(libc::RLIMIT_FSIZE, &lim) } == 0,
                        "Could not set test file limit"
                    );
                    true.into()
                }
                Some("quit") => {
                    stack.stop()?;
                    println!("{}", serde_json::json!({"ok":true,"value":true}));
                    return Ok(serde_json::Value::Null);
                }
                _ => anyhow::bail!("Unknown test action"),
            })
        })();
        if request["action"] == "quit" {
            break;
        }
        let response = match result {
            Ok(value) => serde_json::json!({"ok":true,"value":value}),
            Err(e) => serde_json::json!({"ok":false,"error":format!("{e:#}")}),
        };
        println!("{response}");
        std::io::stdout().flush()?;
    }
    stack.stop()?;
    Ok(())
}
