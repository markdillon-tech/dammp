mod core;
mod health;
mod logs;
mod self_test;
mod ui;
#[cfg(test)]
mod ui_tests;
use anyhow::{ensure, Result};
use core::Stack;
use eframe::egui;
use std::{
    io::{BufRead, Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::mpsc,
    thread,
    time::Duration,
};

enum Action {
    Setup,
    Start,
    Stop,
    StartService(usize),
    StopService(usize),
    Import(String),
    Backup(String),
    Restore(String),
    Root(String),
    Versions,
    Updates,
    Log(String),
    Quit,
}
#[derive(Default)]
struct Snapshot {
    status: [bool; 3],
    health: [health::Health; 3],
    databases: Vec<String>,
    root: String,
    message: String,
    log: String,
    versions: String,
    updates: String,
    retention_error: Option<String>,
    done: bool,
    quit: bool,
}
struct Desktop {
    tx: mpsc::Sender<Action>,
    rx: mpsc::Receiver<Snapshot>,
    state: Snapshot,
    busy: bool,
    sql: String,
    backup: String,
    webroot: String,
    selected: String,
    tab: usize,
    credentials: bool,
    close_pending: bool,
    sidebar_collapsed: bool,
}
impl Desktop {
    fn new(stack: Stack, ctx: egui::Context) -> Self {
        let sql = String::new();
        let root = stack.root.display().to_string();
        let webroot = stack.settings.webroot.clone();
        let versions = stack.versions();
        let recovery_notice = stack.recovery_notice();
        let (tx, work) = mpsc::channel();
        let (send, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut stack = stack;
            loop {
                let action = work.recv_timeout(Duration::from_secs(2));
                let mut quit = false;
                let mut done = false;
                let mut message = String::new();
                let mut log = String::new();
                let mut versions = String::new();
                let mut updates = String::new();
                match action {
                    Ok(action) => {
                        done = true;
                        let result: Result<String> = (|| {
                            Ok(match action {
                                Action::Setup => {
                                    stack.setup()?;
                                    "Private runtime configured. Ready to start.".into()
                                }
                                Action::Start => {
                                    stack.start()?;
                                    "Stack started. Available only on this Mac.".into()
                                }
                                Action::Stop => {
                                    stack.stop()?;
                                    "All services stopped.".into()
                                }
                                Action::StartService(index) => {
                                    stack.start_service(index)?;
                                    format!("{} started.", ["MariaDB", "PHP-FPM", "Caddy"][index])
                                }
                                Action::StopService(index) => {
                                    stack.stop_service(index)?;
                                    format!(
                                        "{} stopped. Other services were left unchanged.",
                                        ["MariaDB", "PHP-FPM", "Caddy"][index]
                                    )
                                }
                                Action::Import(path) => {
                                    format!("Imported into {}", stack.import(&PathBuf::from(path))?)
                                }
                                Action::Backup(name) => format!(
                                    "Verified backup files saved: {}",
                                    stack.backup(&name)?.display()
                                ),
                                Action::Restore(path) => format!(
                                    "Restored into {}",
                                    stack.restore(&PathBuf::from(path))?
                                ),
                                Action::Root(path) => {
                                    stack.set_webroot(&path)?;
                                    "Document root saved.".into()
                                }
                                Action::Versions => {
                                    versions = stack.versions();
                                    "Installed component versions refreshed.".into()
                                }
                                Action::Updates => {
                                    let o = std::process::Command::new("/opt/homebrew/bin/brew")
                                        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
                                        .args([
                                            "outdated",
                                            "--json=v2",
                                            "php",
                                            "mariadb@11.8",
                                            "caddy",
                                            "phpmyadmin",
                                        ])
                                        .output()?;
                                    ensure!(o.status.success(), "Update check failed");
                                    let report: serde_json::Value =
                                        serde_json::from_slice(&o.stdout)?;
                                    let names = report["formulae"]
                                        .as_array()
                                        .map(|rows| {
                                            rows.iter()
                                                .filter_map(|row| row["name"].as_str())
                                                .collect::<Vec<_>>()
                                        })
                                        .unwrap_or_default();
                                    updates = if names.is_empty() {
                                        "No component updates in the cached catalog.".into()
                                    } else {
                                        format!("Updates available: {}", names.join(", "))
                                    };
                                    "Update comparison uses Homebrew's cached catalog. No updates were installed.".into()
                                }
                                Action::Log(name) => {
                                    log = stack.log_tail(&name);
                                    "Private log loaded. Logs can contain request details.".into()
                                }
                                Action::Quit => {
                                    stack.stop()?;
                                    quit = true;
                                    "Services stopped. Closing.".into()
                                }
                            })
                        })();
                        message = match result {
                            Ok(m) => m,
                            Err(e) => format!("Action failed: {e:#}"),
                        };
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                let state = Snapshot {
                    status: stack.statuses(),
                    health: stack.health(),
                    databases: stack.settings.databases.clone(),
                    root: stack.root.display().to_string(),
                    message,
                    log,
                    versions,
                    updates,
                    retention_error: stack.log_retention_error(),
                    done,
                    quit,
                };
                if send.send(state).is_err() {
                    break;
                }
                ctx.request_repaint();
                if quit {
                    break;
                }
            }
        });
        Self {
            tx,
            rx,
            state: Snapshot {
                root,
                versions,
                message: recovery_notice,
                ..Default::default()
            },
            busy: false,
            sql,
            backup: String::new(),
            webroot,
            selected: String::new(),
            tab: 0,
            credentials: false,
            close_pending: false,
            sidebar_collapsed: false,
        }
    }
    fn act(&mut self, a: Action) {
        if !self.busy {
            match &a {
                Action::Start => {
                    for i in 0..3 {
                        if !self.state.status[i] {
                            self.state.health[i] = health::Health::new(
                                health::State::Starting,
                                "Starting service; waiting for its readiness check.",
                            );
                        }
                    }
                }
                Action::StartService(i) => {
                    self.state.health[*i] = health::Health::new(
                        health::State::Starting,
                        "Starting service; waiting for its readiness check.",
                    );
                }
                Action::Backup(_) => {
                    for i in [1, 2] {
                        if self.state.status[i] {
                            self.state.health[i] = health::Health::new(
                                health::State::Stopped,
                                "Temporarily paused for backup; checks resume when it finishes.",
                            );
                        }
                    }
                }
                _ => {}
            }
            self.busy = true;
            self.state.message = "Working…".into();
            if self.tx.send(a).is_err() {
                self.busy = false;
                self.state.message = "Service worker stopped. Close and reopen the app.".into();
            }
        }
    }
    fn open(&mut self, path: &str) {
        if let Err(e) = std::process::Command::new("/usr/bin/open")
            .arg(path)
            .spawn()
        {
            self.state.message = format!("Could not open: {e}");
        }
    }
}
impl eframe::App for Desktop {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        while let Ok(s) = self.rx.try_recv() {
            self.state.retention_error = s.retention_error;
            if !self.busy || s.done {
                self.state.health = s.health;
            }
            self.state.status = s.status;
            self.state.databases = s.databases;
            self.state.root = s.root;
            if s.done {
                self.busy = false;
                self.state.message = s.message;
                if !s.log.is_empty() {
                    self.state.log = s.log
                }
                if !s.versions.is_empty() {
                    self.state.versions = s.versions
                }
                if !s.updates.is_empty() {
                    self.state.updates = s.updates;
                }
            }
            if s.quit {
                self.close_pending = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.close_pending {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if !self.busy {
                self.act(Action::Quit)
            }
        }
        self.render(ui);
        ctx.request_repaint_after(Duration::from_secs(1));
    }
}

fn integration(stack: &mut Stack, path: &str) -> Result<()> {
    stack.setup()?;
    stack.start()?;
    for (port, path, expected) in [
        (8741, "/", 200),
        (8741, "/.env", 404),
        (8741, "/.ENV", 404),
        (8741, "/uploads/probe.php", 404),
        (8742, "/", 200),
        (8742, "/config.inc.php", 404),
        (8742, "/CONFIG.INC.PHP", 404),
        (8742, "/setup/", 404),
    ] {
        let mut stream = TcpStream::connect(("127.0.0.1", port))?;
        stream.set_read_timeout(Some(Duration::from_secs(20)))?;
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )?;
        let mut response = String::new();
        stream.read_to_string(&mut response)?;
        ensure!(
            response.starts_with(&format!("HTTP/1.1 {expected}")),
            "HTTP boundary failed on port {port} path {path}: {}",
            response.lines().next().unwrap_or("empty")
        );
        if port == 8741 && path == "/" {
            ensure!(
                response.contains("DAMMP is running."),
                "PHP page not rendered"
            );
        }
        if port == 8742 && path == "/" {
            ensure!(
                response.contains("phpMyAdmin") && !response.contains("Fatal error"),
                "phpMyAdmin did not render"
            );
        }
    }
    let source_hash = core::hash(&PathBuf::from(path))?;
    let name = stack.import(&PathBuf::from(path))?;
    let count = stack.counts(&name)?;
    let table_count: usize = count.trim().parse()?;
    let fingerprint = stack.fingerprint(&name)?;
    let backup = stack.backup(&name)?;
    let restored = stack.restore(&backup)?;
    ensure!(
        fingerprint == stack.fingerprint(&restored)?,
        "Restored schema/data fingerprint mismatch"
    );
    let versions = stack.versions();
    stack.stop()?;
    // Prove clean restart, not merely initial bootstrap.
    stack.start()?;
    ensure!(
        stack.fingerprint(&name)? == fingerprint,
        "Restart changed database contents"
    );
    stack.stop()?;
    let conflict = TcpListener::bind("127.0.0.1:8741")?;
    ensure!(stack.start().is_err(), "Port conflict was not rejected");
    ensure!(
        !stack.statuses().iter().any(|v| *v),
        "Failed startup left owned services running"
    );
    ensure!(
        conflict.local_addr()?.port() == 8741,
        "Foreign listener was affected"
    );
    drop(conflict);
    let report = serde_json::json!({"sql_source_sha256":source_hash,"database":name,"restored_database":restored,"table_count":table_count,"schema_data_sha256":fingerprint,"backup":backup,"versions":versions,"result":"PASS: HTTP/PHP/phpMyAdmin, hidden-file denial, import, full schema/data fingerprint, backup, restore, restart and port-conflict isolation"});
    let p = stack.root.join("integration-result.json");
    core::write_private(&p, &serde_json::to_string_pretty(&report)?)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
fn main() -> Result<()> {
    unsafe {
        libc::umask(0o077);
    }
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|v| v == "--service-guard") {
        return core::service_guard(&args[2..]);
    }
    if args.get(1).is_some_and(|v| v == "self-test") && args.len() == 2 {
        return self_test::run();
    }
    if args.get(1).is_some_and(|v| v == "crash-test") {
        let mut child = std::process::Command::new(std::env::current_exe()?)
            .arg("hold-test")
            .stdout(std::process::Stdio::piped())
            .spawn()?;
        let mut reader = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut ready = String::new();
        reader.read_line(&mut ready)?;
        ensure!(ready.trim() == "READY", "Crash test startup failed");
        child.kill()?;
        child.wait()?;
        for _ in 0..150 {
            if [8741, 8742, 3307]
                .iter()
                .all(|p| TcpListener::bind(("127.0.0.1", *p)).is_ok())
            {
                println!("PASS: manager killed; guardians stopped all services");
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
        anyhow::bail!("Crash cleanup timed out");
    }
    let mut stack = Stack::new()?;
    if args.get(1).is_some_and(|v| v == "health-test") {
        stack.health_regression()?;
        println!("PASS: independent readiness; live-but-failed database, PHP and Caddy detection; recovery; unexpected exit; explicit stop");
        return Ok(());
    }
    if args.get(1).is_some_and(|v| v == "security-test") {
        stack.start()?;
        let listeners = std::process::Command::new("/usr/sbin/lsof")
            .args([
                "-nP",
                "-iTCP:3307",
                "-iTCP:8741",
                "-iTCP:8742",
                "-sTCP:LISTEN",
            ])
            .output()?;
        ensure!(
            listeners.status.success(),
            "Could not inspect runtime listeners"
        );
        let listeners = String::from_utf8_lossy(&listeners.stdout);
        for port in [3307, 8741, 8742] {
            ensure!(
                listeners.contains(&format!("127.0.0.1:{port}")),
                "Expected loopback listener missing"
            );
        }
        for line in listeners.lines().skip(1) {
            let address = line.split_whitespace().rev().nth(1).unwrap_or("");
            ensure!(
                address.starts_with("127.0.0.1:"),
                "A selected runtime port has a non-loopback listener"
            );
        }
        let victim = format!("sandbox_security_{}", core::stamp());
        stack.sql(&format!("CREATE DATABASE `{victim}`; CREATE TABLE `{victim}`.sentinel(value INT); INSERT INTO `{victim}`.sentinel VALUES (7);"))?;
        let baseline_users =
            stack.sql("SELECT COUNT(*) FROM mysql.user WHERE User LIKE 'dammp_import_%';")?;
        let fixture = stack
            .root
            .join(format!("run/security-import-{}.sql", core::stamp()));
        core::write_private(
            &fixture,
            &format!("CREATE TABLE own_table(value INT); DELETE\nFROM `{victim}`.sentinel;"),
        )?;
        ensure!(
            stack.import(&fixture).is_err(),
            "Cross-schema SQL import was not denied"
        );
        ensure!(
            stack
                .sql(&format!("SELECT value FROM `{victim}`.sentinel;"))?
                .trim()
                == "7",
            "Import modified another sandbox"
        );
        core::write_private(&fixture, "SELECT COUNT(*) FROM mysql.user;")?;
        ensure!(
            stack.import(&fixture).is_err(),
            "SQL import accessed system-account data"
        );
        let marker = stack
            .root
            .join(format!("run/import-shell-marker-{}", core::stamp()));
        core::write_private(
            &fixture,
            &format!("\\! /usr/bin/touch '{}'\n", marker.display()),
        )?;
        ensure!(
            stack.import(&fixture).is_err(),
            "SQL client command was not rejected"
        );
        ensure!(
            !marker.exists(),
            "SQL client executed a local shell command"
        );
        ensure!(
            stack.sql("SELECT COUNT(*) FROM mysql.user WHERE User LIKE 'dammp_import_%';")?
                == baseline_users,
            "Temporary import user was not removed"
        );
        let before = stack.statuses();
        ensure!(
            stack
                .backup(&format!("sandbox_missing_{}", core::stamp()))
                .is_err(),
            "Invalid backup unexpectedly succeeded"
        );
        ensure!(
            stack.statuses() == before,
            "Failed backup did not recover prior service state"
        );
        stack.stop()?;
        println!("PASS: cross-schema denial, system-table denial, client-shell denial, temporary-user cleanup and failed-backup recovery");
        return Ok(());
    }
    if args.get(1).is_some_and(|v| v == "control-test") {
        for index in 0..3 {
            stack.start_service(index)?;
            let mut expected = [false; 3];
            expected[index] = true;
            ensure!(
                stack.statuses() == expected,
                "Starting one service affected another"
            );
            stack.start_service(index)?;
            ensure!(stack.statuses() == expected, "Repeated Start changed state");
            stack.stop_service(index)?;
            stack.stop_service(index)?;
            ensure!(
                stack.statuses() == [false; 3],
                "Individual stop left services running"
            );
        }
        stack.start()?;
        stack.stop_service(1)?;
        ensure!(
            stack.statuses() == [true, false, true],
            "PHP Stop affected another service"
        );
        stack.start_service(1)?;
        stack.stop_service(0)?;
        ensure!(
            stack.statuses() == [false, true, true],
            "Database Stop affected another service"
        );
        stack.start_service(0)?;
        stack.stop_service(2)?;
        ensure!(
            stack.statuses() == [true, true, false],
            "Caddy Stop affected another service"
        );
        let occupied = TcpListener::bind("127.0.0.1:8741")?;
        ensure!(
            stack.start_service(2).is_err(),
            "Occupied port was not rejected"
        );
        ensure!(
            stack.statuses() == [true, true, false],
            "Failed individual start affected other services"
        );
        ensure!(
            stack.start().is_err(),
            "Whole-stack conflict was not rejected"
        );
        ensure!(
            stack.statuses() == [true, true, false],
            "Whole-stack rollback stopped preexisting services"
        );
        drop(occupied);
        stack.start()?;
        stack.stop()?;
        println!("PASS: independent start/stop, repeated actions, mixed states, occupied port, rollback and whole-stack controls");
        return Ok(());
    }
    if args.get(1).is_some_and(|v| v == "hold-test") {
        stack.start()?;
        println!("READY");
        std::io::stdout().flush()?;
        loop {
            thread::sleep(Duration::from_secs(1));
        }
    }
    if args.get(1).is_some_and(|v| v == "self-test") {
        let path = args
            .get(2)
            .ok_or_else(|| anyhow::anyhow!("Supply SQL backup path"))?;
        return integration(&mut stack, path);
    }
    if args.get(1).is_some_and(|v| v == "versions") {
        println!("{}", stack.versions());
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 460.0])
            .with_min_inner_size([860.0, 460.0]),
        ..Default::default()
    };
    eframe::run_native(
        "DAMMP",
        options,
        Box::new(move |cc| {
            ui::configure(&cc.egui_ctx);
            Ok(Box::new(Desktop::new(stack, cc.egui_ctx.clone())))
        }),
    )
    .map_err(|e| anyhow::anyhow!(e.to_string()))
}
