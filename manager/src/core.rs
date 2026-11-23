use crate::health::{self, Health, State};
use crate::logs;
#[path = "phpmyadmin.rs"]
mod phpmyadmin;
#[path = "recovery.rs"]
mod recovery;
#[path = "security.rs"]
mod security;
#[path = "web_guard.rs"]
mod web_guard;
use anyhow::{bail, ensure, Context, Result};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    net::{SocketAddr, TcpListener},
    os::unix::{
        fs::{OpenOptionsExt, PermissionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const PHP: &str = "/opt/homebrew/opt/php/bin/php";
const FPM: &str = "/opt/homebrew/opt/php/sbin/php-fpm";
const DB: &str = "/opt/homebrew/opt/mariadb@11.8/bin";
const CADDY: &str = "/opt/homebrew/opt/caddy/bin/caddy";

pub fn endpoint_ok(a: SocketAddr) -> bool {
    a.ip().is_loopback() && a.port() >= 1024
}
pub fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
pub fn private_dir(p: &Path) -> Result<()> {
    ensure!(
        !p.is_symlink(),
        "Private directories must not be symbolic links"
    );
    fs::create_dir_all(p)?;
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::symlink_metadata(p)?;
    ensure!(
        metadata.is_dir() && metadata.uid() == unsafe { libc::geteuid() },
        "Private directory must be owned by the current user"
    );
    fs::set_permissions(p, fs::Permissions::from_mode(0o700))?;
    Ok(())
}
pub fn write_private(p: &Path, text: &str) -> Result<()> {
    ensure!(!p.is_symlink(), "Refusing symbolic link: {}", p.display());
    let mut f = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(p)?;
    f.set_permissions(fs::Permissions::from_mode(0o600))?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    Ok(())
}
fn hex_random() -> Result<String> {
    let mut b = [0u8; 32];
    File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|v| format!("{v:02x}")).collect())
}
pub fn hash(p: &Path) -> Result<String> {
    let mut f = File::open(p)?;
    let mut h = Sha256::new();
    let mut b = [0u8; 65536];
    loop {
        let n = f.read(&mut b)?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    private_dir(dst)?;
    for entry in fs::read_dir(src)? {
        let e = entry?;
        let ty = e.file_type()?;
        let to = dst.join(e.file_name());
        if ty.is_dir() {
            copy_tree(&e.path(), &to)?;
        } else if ty.is_file() {
            fs::copy(e.path(), &to)?;
            fs::set_permissions(to, fs::Permissions::from_mode(0o600))?;
        }
    }
    Ok(())
}
fn checked(cmd: &mut Command, label: &str) -> Result<Vec<u8>> {
    let out = cmd
        .output()
        .with_context(|| format!("Could not run {label}"))?;
    // SQL errors can contain user data: preserve them privately, never put them in UI logs.
    ensure!(
        out.status.success(),
        "{label} failed (exit {:?})",
        out.status.code()
    );
    Ok(out.stdout)
}

#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    pub webroot: String,
    pub databases: Vec<String>,
    #[serde(default)]
    pub restore_limits: security::RestoreLimits,
    #[serde(default)]
    pub public_link_roots: Vec<PathBuf>,
}
#[derive(Serialize, Deserialize)]
struct Credentials {
    admin_password: String,
    app_password: String,
}
struct Service {
    name: &'static str,
    child: Option<Child>,
    wanted: bool,
}
impl Service {
    fn running(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }
    fn start(&mut self, cmd: &mut Command, log: &Path) -> Result<()> {
        self.wanted = true;
        if self.running() {
            return Ok(());
        }
        let f = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(log)?;
        use std::os::unix::fs::MetadataExt;
        let metadata = f.metadata()?;
        ensure!(
            metadata.is_file()
                && metadata.nlink() == 1
                && metadata.uid() == unsafe { libc::geteuid() },
            "Unsafe service log target"
        );
        f.set_permissions(fs::Permissions::from_mode(0o600))?;
        let mut guard = Command::new(std::env::current_exe()?);
        guard
            .arg("--service-guard")
            .arg(cmd.get_program())
            .args(cmd.get_args());
        for (key, value) in cmd.get_envs() {
            if let Some(value) = value {
                guard.env(key, value);
            }
        }
        self.child = Some(
            guard
                .stdin(Stdio::piped())
                .stdout(Stdio::from(f.try_clone()?))
                .stderr(Stdio::from(f))
                .process_group(0)
                .spawn()?,
        );
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        if let Some(c) = self.child.as_mut() {
            if c.try_wait()?.is_none() {
                // Child handle, not an imported PID: never signal an unrelated process.
                // Closing the pipe requests graceful stop; app crashes close it too.
                drop(c.stdin.take());
                let until = Instant::now() + Duration::from_secs(35);
                while c.try_wait()?.is_none() {
                    ensure!(
                        Instant::now() < until,
                        "{} still stopping; no forced kill was sent",
                        self.name
                    );
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
        self.child = None;
        self.wanted = false;
        Ok(())
    }
}

pub fn service_guard(args: &[String]) -> Result<()> {
    let program = args.first().context("Missing service program")?;
    ensure!(
        [
            FPM,
            CADDY,
            &format!("{DB}/mariadbd"),
            &format!("{DB}/mariadb-dump"),
            "/usr/bin/tar",
            "/bin/sleep"
        ]
        .contains(&program.as_str()),
        "Service executable is not allowed"
    );
    let mut child = Command::new(program)
        .args(&args[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .process_group(0)
        .spawn()?;
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut b = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut b);
        let _ = tx.send(());
    });
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "Service exited with {status}");
            return Ok(());
        }
        if rx.recv_timeout(Duration::from_millis(100)).is_ok() {
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGTERM);
            }
            // Preserve MariaDB's graceful shutdown even if it needs extra time.
            let status = child.wait()?;
            ensure!(
                status.success() || status.code().is_none(),
                "Service shutdown returned {status}"
            );
            return Ok(());
        }
    }
}

fn backup_helper(
    command: &Command,
    stdout: Stdio,
    stderr: Stdio,
) -> Result<std::process::ExitStatus> {
    let mut guard = Command::new(std::env::current_exe()?);
    guard
        .arg("--service-guard")
        .arg(command.get_program())
        .args(command.get_args());
    for (key, value) in command.get_envs() {
        if let Some(value) = value {
            guard.env(key, value);
        } else {
            guard.env_remove(key);
        }
    }
    if let Some(dir) = command.get_current_dir() {
        guard.current_dir(dir);
    }
    let mut child = guard
        .stdin(Stdio::piped())
        .stdout(stdout)
        .stderr(stderr)
        .process_group(0)
        .spawn()?;
    // Child::wait closes child.stdin. Hold the control pipe separately until the
    // helper exits; manager termination closes it and asks its guardian to stop it.
    let control = child
        .stdin
        .take()
        .context("Backup helper control pipe unavailable")?;
    let result = child.wait();
    drop(control);
    Ok(result?)
}

pub struct Stack {
    pub root: PathBuf,
    pub settings: Settings,
    db: Service,
    php: Service,
    web: Service,
    last_health: [State; 3],
    log_maintenance: logs::Maintenance,
    web_guard: web_guard::Guard,
    // Drop the maintenance worker before releasing exclusive runtime ownership.
    _lock: File,
}
impl Stack {
    pub fn new() -> Result<Self> {
        let root = PathBuf::from(std::env::var("HOME")?)
            .join("Library/Application Support/Dillon Local Stack");
        private_dir(&root)?;
        for d in [
            "config",
            "data",
            "run",
            "logs",
            "backups",
            "www",
            "www/public",
            "www/uploads",
        ] {
            private_dir(&root.join(d))?;
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(root.join("run/manager.lock"))?;
        lock.try_lock_exclusive()
            .context("DAMMP is already open. Use the existing window.")?;
        let settings: Settings = if root.join("config/settings.json").is_file() {
            serde_json::from_slice(&fs::read(root.join("config/settings.json"))?)?
        } else {
            Settings::default()
        };
        let log_maintenance = logs::Maintenance::start(root.join("logs"));
        let guard_root = if settings.webroot.is_empty() {
            root.join("www/public")
        } else {
            PathBuf::from(&settings.webroot)
        };
        let web_guard = web_guard::Guard::start(
            root.join("run/web-guard.sock"),
            guard_root,
            settings.public_link_roots.clone(),
        )?;
        let stack = Self {
            root,
            settings,
            _lock: lock,
            db: Service {
                name: "MariaDB",
                child: None,
                wanted: false,
            },
            php: Service {
                name: "PHP",
                child: None,
                wanted: false,
            },
            web: Service {
                name: "Caddy",
                child: None,
                wanted: false,
            },
            last_health: [State::Stopped; 3],
            log_maintenance,
            web_guard,
        };
        let welcome = stack.root.join("www/public/index.php");
        // Rebrand only our exact shipped page; preserve any owner customizations.
        if let Ok(page) = fs::read_to_string(&welcome) {
            if page.trim_end() == include_str!("../assets/legacy-welcome.php").trim_end() {
                write_private(&welcome, include_str!("../assets/welcome.php"))?;
            }
        }
        stack.migrate_fpm_ping()?;
        phpmyadmin::update(&stack.root)?;
        Ok(stack)
    }
    pub fn save(&self) -> Result<()> {
        write_private(
            &self.root.join("config/settings.json"),
            &serde_json::to_string_pretty(&self.settings)?,
        )
    }
    pub fn audit(&self, event: &str) {
        let _ = logs::append(&self.root.join("logs/manager.log"), event);
    }
    pub fn log_retention_error(&self) -> Option<String> {
        self.log_maintenance.error()
    }
    pub fn recovery_notice(&self) -> String {
        recovery::notice(&self.root.join("backups"))
    }
    pub fn statuses(&mut self) -> [bool; 3] {
        [self.db.running(), self.php.running(), self.web.running()]
    }
    fn readiness(&self, index: usize) -> Result<()> {
        match index {
            0 => health::database(self.cli().args([
                "--connect-timeout=1",
                "--skip-reconnect",
                "--batch",
                "--skip-column-names",
                "-e",
                "SELECT 1;",
            ])),
            1 => health::fpm(&self.root.join("run/php.sock")),
            2 => {
                health::http(8741)?;
                health::http(8742)
            }
            _ => bail!("Unknown service"),
        }
    }
    pub fn health(&mut self) -> [Health; 3] {
        let alive = self.statuses();
        let wanted = [self.db.wanted, self.php.wanted, self.web.wanted];
        let health = [
            Health::assess(
                alive[0],
                wanted[0],
                || self.readiness(0),
                "Authenticated SELECT 1 succeeded.",
            ),
            Health::assess(
                alive[1],
                wanted[1],
                || self.readiness(1),
                "PHP-FPM answered its private FastCGI ping.",
            ),
            Health::assess(
                alive[2],
                wanted[2],
                || self.readiness(2),
                "Both Caddy listeners answered their dedicated readiness route.",
            ),
        ];
        for (i, h) in health.iter().enumerate() {
            if self.last_health[i] != h.state {
                self.audit(&format!(
                    "{} health: {}",
                    ["MariaDB", "PHP-FPM", "Caddy"][i],
                    h.state.label()
                ));
                self.last_health[i] = h.state;
            }
        }
        health
    }
    fn migrate_fpm_ping(&self) -> Result<()> {
        let path = self.root.join("config/php-fpm.conf");
        if path.is_file() {
            let mut text = fs::read_to_string(&path)?;
            if !text
                .lines()
                .any(|line| line.trim_start().starts_with("ping.path"))
            {
                // Existing DAMMP-generated config ends in its local pool. Preserve all settings.
                ensure!(
                    text.lines().filter(|line| line.starts_with('[')).last() == Some("[local]"),
                    "Custom PHP-FPM pools need an explicit readiness configuration review"
                );
                text.push_str(&format!(
                    "\nping.path={}\nping.response={}\n",
                    health::PING_PATH,
                    health::FPM_REPLY
                ));
                write_private(&path, &text)?;
            }
        }
        Ok(())
    }
    fn cli(&self) -> Command {
        let mut c = Command::new(format!("{DB}/mariadb"));
        c.arg(format!(
            "--defaults-file={}",
            self.root.join("config/client.cnf").display()
        ));
        c
    }
    pub fn sql(&self, sql: &str) -> Result<String> {
        let mut child = self
            .cli()
            .arg("--batch")
            .arg("--skip-column-names")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        child.stdin.take().unwrap().write_all(sql.as_bytes())?;
        let o = child.wait_with_output()?;
        ensure!(
            o.status.success(),
            "Database command failed; credentials and SQL are hidden"
        );
        Ok(String::from_utf8_lossy(&o.stdout).to_string())
    }
    pub fn versions(&self) -> String {
        let mut result = String::new();
        for (name, path, args) in [
            ("PHP", PHP, vec!["-v"]),
            (
                "MariaDB",
                concat!("/opt/homebrew/opt/mariadb@11.8/bin/", "mariadbd"),
                vec!["--no-defaults", "--version"],
            ),
            ("Caddy", CADDY, vec!["version"]),
        ] {
            match checked(Command::new(path).args(args), name) {
                Ok(o) => {
                    let text = String::from_utf8_lossy(&o);
                    let version = text
                        .split_whitespace()
                        .map(|s| s.trim_start_matches('v'))
                        .find(|s| {
                            s.chars().next().is_some_and(|c| c.is_ascii_digit()) && s.contains('.')
                        })
                        .map(|s| s.split('-').next().unwrap_or(s))
                        .unwrap_or("unknown");
                    result.push_str(&format!("{name}: {version}\n"));
                }
                Err(_) => result.push_str(&format!("{name}: unavailable\n")),
            }
        }
        let pma = fs::read_to_string(self.root.join("phpmyadmin/libraries/classes/Version.php"))
            .unwrap_or_default();
        let version = pma
            .lines()
            .find(|l| l.contains("const VERSION ="))
            .and_then(|l| l.split('\'').nth(1))
            .unwrap_or("unavailable");
        result.push_str(&format!("phpMyAdmin: {version}\n"));
        result
    }
    pub fn setup(&mut self) -> Result<()> {
        ensure!(
            !self.statuses().iter().any(|x| *x),
            "Stop services before setup"
        );
        for path in [PHP, FPM, CADDY, &format!("{DB}/mariadbd")] {
            ensure!(Path::new(path).is_file(), "Missing component: {path}");
        }
        if !self.root.join("config/credentials.json").exists() {
            let creds = Credentials {
                admin_password: hex_random()?,
                app_password: hex_random()?,
            };
            write_private(
                &self.root.join("config/credentials.json"),
                &serde_json::to_string(&creds)?,
            )?;
        }
        let root = self.root.display().to_string();
        ensure!(
            !root.contains(['\n', '\r', '"', '\'']),
            "Unsupported characters in runtime path"
        );
        write_private(&self.root.join("config/mariadb.cnf"),&format!("[mysqld]\nbasedir=/opt/homebrew/opt/mariadb@11.8\ndatadir=\"{root}/data\"\nsocket=\"{root}/run/db.sock\"\npid-file=\"{root}/run/db.pid\"\nbind-address=127.0.0.1\nport=3307\nskip-name-resolve\nlocal-infile=0\nskip-log-bin\ncharacter-set-server=utf8mb4\ncollation-server=utf8mb4_unicode_ci\nmax-connections=30\n"))?;
        let user = String::from_utf8(checked(
            Command::new("/usr/bin/id").arg("-un"),
            "current user",
        )?)?
        .trim()
        .to_string();
        ensure!(
            user.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
            "Unsupported user name"
        );
        if !self.root.join("data/mysql").is_dir() {
            let output = Command::new(format!("{DB}/mariadb-install-db"))
                .args([
                    "--no-defaults",
                    "--basedir=/opt/homebrew/opt/mariadb@11.8",
                    &format!("--datadir={root}/data"),
                    "--auth-root-authentication-method=socket",
                    &format!("--auth-root-socket-user={user}"),
                    "--skip-test-db",
                ])
                .output()?;
            write_private(
                &self.root.join("logs/initialization.log"),
                &String::from_utf8_lossy(&output.stdout),
            )?;
            ensure!(
                output.status.success(),
                "MariaDB initialization failed; inspect private initialization log"
            );
        }
        write_private(
            &self.root.join("config/client.cnf"),
            &format!("[client]\nprotocol=socket\nsocket=\"{root}/run/db.sock\"\nuser={user}\n"),
        )?;
        write_private(&self.root.join("config/php.ini"),&format!("[PHP]\nexpose_php=Off\ndisplay_errors=Off\nlog_errors=On\nerror_log=\"{root}/logs/php-errors.log\"\nmemory_limit=256M\nupload_max_filesize=64M\npost_max_size=72M\nmax_execution_time=120\ndate.timezone=Asia/Kuala_Lumpur\nsession.save_path=\"{root}/run\"\nsession.cookie_httponly=1\nsession.cookie_samesite=Lax\n"))?;
        write_private(&self.root.join("config/php-fpm.conf"),&format!("[global]\npid={root}/run/php.pid\nerror_log={root}/logs/php-fpm.log\ndaemonize=no\n[local]\nlisten={root}/run/php.sock\nlisten.mode=0600\npm=ondemand\npm.max_children=4\npm.process_idle_timeout=10s\ncatch_workers_output=yes\nclear_env=yes\nsecurity.limit_extensions=.php\n"))?;
        if !self.root.join("www/public/index.php").exists() {
            write_private(
                &self.root.join("www/public/index.php"),
                include_str!("../assets/welcome.php"),
            )?;
        }
        let installed_pma = Path::new("/opt/homebrew/share/phpmyadmin");
        let version = Path::new("libraries/classes/Version.php");
        if !self.root.join("phpmyadmin/index.php").exists()
            || hash(&installed_pma.join(version)).ok()
                != hash(&self.root.join("phpmyadmin").join(version)).ok()
        {
            let staged = self.root.join(format!("phpmyadmin-stage-{}", stamp()));
            copy_tree(installed_pma, &staged)?;
            if self.root.join("phpmyadmin").exists() {
                fs::rename(
                    self.root.join("phpmyadmin"),
                    self.root.join(format!("phpmyadmin-previous-{}", stamp())),
                )?;
            }
            fs::rename(staged, self.root.join("phpmyadmin"))?;
        }
        private_dir(&self.root.join("phpmyadmin/tmp"))?;
        phpmyadmin::update(&self.root)?;
        let secret = hex_random()?;
        write_private(&self.root.join("phpmyadmin/config.inc.php"),&format!("<?php\n$cfg['blowfish_secret'] = hex2bin('{secret}');\n$i=1;\n$cfg['Servers'][$i]['auth_type']='cookie';\n$cfg['Servers'][$i]['host']='127.0.0.1';\n$cfg['Servers'][$i]['port']='3307';\n$cfg['Servers'][$i]['AllowNoPassword']=false;\n$cfg['Servers'][$i]['AllowRoot']=false;\n$cfg['AllowArbitraryServer']=false;\n$cfg['VersionCheck']=false;\n$cfg['TempDir']='{root}/phpmyadmin/tmp';\n"))?;
        self.save()?;
        self.caddy_config()?;
        self.migrate_fpm_ping()?;
        self.audit("Setup completed");
        Ok(())
    }
    fn webroot(&self) -> PathBuf {
        if self.settings.webroot.is_empty() {
            self.root.join("www/public")
        } else {
            PathBuf::from(&self.settings.webroot)
        }
    }
    pub fn set_webroot(&mut self, value: &str) -> Result<()> {
        ensure!(
            !self.web.running() && !self.php.running(),
            "Stop web services before changing the document root"
        );
        if !value.is_empty() {
            let p = Path::new(value).canonicalize()?;
            ensure!(
                p.is_dir() && p.file_name().is_some_and(|v| v == "public"),
                "Choose a public directory"
            );
            ensure!(
                !p.starts_with("/Applications/XAMPP"),
                "Legacy XAMPP paths are excluded from this build"
            );
            ensure!(p.join("index.php").is_file(), "public/index.php is missing");
            ensure!(
                !value.contains(['\n', '\r', '"', '\'']),
                "Unsupported path characters"
            );
        }
        self.settings.webroot = value.to_string();
        self.web_guard.set_root(self.webroot());
        self.save()?;
        self.caddy_config()
    }
    fn caddy_config(&self) -> Result<()> {
        let root = self.root.display();
        let web = self.webroot();
        let text = format!(
            r#"{{
 admin off
 auto_https off
 persist_config off
}}
http://127.0.0.1:8741 {{
 bind 127.0.0.1
 respond /__dammp/health "dammp-caddy-ready" 200
 log_skip /__dammp/health
 root * "{}"
 forward_auth "unix/{root}/run/web-guard.sock" {{
  uri /__dammp/validate
 }}
 @hidden path_regexp hidden (?i)(^|/)(\.env[^/]*|\.git|vendor)(/|$)
 respond @hidden 404
 @uploadedPhp path_regexp uploaded (?i)^/(storage|uploads)/.*\.php
 respond @uploadedPhp 404
 php_fastcgi "unix/{root}/run/php.sock"
 file_server
 header X-Content-Type-Options nosniff
 log {{
  output file "{root}/logs/web-access.log" {{
   roll_size 5MiB
   roll_keep 3
   roll_keep_for 168h
  }}
 }}
}}
http://127.0.0.1:8742 {{
 bind 127.0.0.1
 respond /__dammp/health "dammp-caddy-ready" 200
 root * "{root}/phpmyadmin"
 @private path /config* /tmp/* /setup/* /libraries/* /vendor/*
 respond @private 404
 php_fastcgi "unix/{root}/run/php.sock"
 file_server
 header X-Content-Type-Options nosniff
}}
"#,
            web.display()
        );
        write_private(&self.root.join("config/Caddyfile"), &text)
    }
    fn check_port(port: u16) -> Result<()> {
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse()?;
        ensure!(endpoint_ok(addr), "Unsafe endpoint");
        TcpListener::bind(addr)
            .with_context(|| format!("Port {port} is already occupied; no process was stopped"))?;
        Ok(())
    }
    fn wait_db(&mut self) -> Result<()> {
        let end = Instant::now() + Duration::from_secs(30);
        while Instant::now() < end {
            ensure!(self.db.running(), "MariaDB exited; inspect MariaDB logs");
            if health::database(self.cli().args([
                "--connect-timeout=1",
                "--skip-reconnect",
                "--batch",
                "--skip-column-names",
                "-e",
                "SELECT 1;",
            ]))
            .is_ok()
            {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(200));
        }
        bail!("MariaDB readiness timed out")
    }
    pub fn start_service(&mut self, index: usize) -> Result<()> {
        ensure!(index < 3, "Unknown service");
        ensure!(
            self.root.join("config/mariadb.cnf").is_file(),
            "Run Setup first"
        );
        if self.statuses()[index] {
            // Give a dead child's guardian time to acknowledge its exit. Never
            // restart a still-live service as a side effect of Start/Start all.
            let until = Instant::now() + Duration::from_secs(2);
            while self.statuses()[index] {
                match self.readiness(index) {
                    Ok(())=>return Ok(()),
                    Err(error) if Instant::now()>=until=>bail!("{} is running but not ready: {error:#}. Stop explicitly before restarting.",["MariaDB","PHP-FPM","Caddy"][index]),
                    Err(_)=>{},
                }
                thread::sleep(Duration::from_millis(20));
            }
        }
        match index {
            0 => self.db.wanted = true,
            1 => self.php.wanted = true,
            2 => self.web.wanted = true,
            _ => unreachable!(),
        }
        let result = (|| {
            match index {
                0 => {
                    Self::check_port(3307)?;
                    self.db.start(
                        Command::new(format!("{DB}/mariadbd")).arg(format!(
                            "--defaults-file={}",
                            self.root.join("config/mariadb.cnf").display()
                        )),
                        &self.root.join("logs/mariadb.log"),
                    )?;
                    self.wait_db()?;
                    let c: Credentials = serde_json::from_slice(&fs::read(
                        self.root.join("config/credentials.json"),
                    )?)?;
                    self.sql(&format!("CREATE USER IF NOT EXISTS 'dillon_admin'@'127.0.0.1' IDENTIFIED BY '{}'; GRANT ALL PRIVILEGES ON *.* TO 'dillon_admin'@'127.0.0.1' WITH GRANT OPTION; CREATE USER IF NOT EXISTS 'dillon_app'@'127.0.0.1' IDENTIFIED BY '{}'; GRANT ALL PRIVILEGES ON `sandbox\\_%`.* TO 'dillon_app'@'127.0.0.1';",c.admin_password,c.app_password))?;
                }
                1 => {
                    self.php.start(
                        Command::new(FPM).args([
                            "-c",
                            &self.root.join("config/php.ini").display().to_string(),
                            "-y",
                            &self.root.join("config/php-fpm.conf").display().to_string(),
                            "-F",
                        ]),
                        &self.root.join("logs/php-fpm-console.log"),
                    )?;
                    let until = Instant::now() + Duration::from_secs(10);
                    loop {
                        ensure!(self.php.running(), "PHP-FPM exited; inspect its log");
                        if health::fpm(&self.root.join("run/php.sock")).is_ok() {
                            break;
                        }
                        ensure!(Instant::now() < until, "PHP-FPM socket readiness timed out");
                        thread::sleep(Duration::from_millis(100));
                    }
                }
                2 => {
                    Self::check_port(8741)?;
                    Self::check_port(8742)?;
                    self.caddy_config()?;
                    checked(
                        Command::new(CADDY).args([
                            "validate",
                            "--config",
                            &self.root.join("config/Caddyfile").display().to_string(),
                            "--adapter",
                            "caddyfile",
                        ]),
                        "Caddy configuration validation",
                    )?;
                    self.web.start(
                        Command::new(CADDY)
                            .env("XDG_DATA_HOME", self.root.join("config/caddy-data"))
                            .env("XDG_CONFIG_HOME", self.root.join("config/caddy-config"))
                            .args([
                                "run",
                                "--config",
                                &self.root.join("config/Caddyfile").display().to_string(),
                                "--adapter",
                                "caddyfile",
                            ]),
                        &self.root.join("logs/caddy.log"),
                    )?;
                    let until = Instant::now() + Duration::from_secs(10);
                    loop {
                        ensure!(self.web.running(), "Caddy exited; inspect its log");
                        if self.readiness(2).is_ok() {
                            break;
                        }
                        ensure!(Instant::now() < until, "Caddy listener readiness timed out");
                        thread::sleep(Duration::from_millis(100));
                    }
                }
                _ => unreachable!(),
            }
            self.audit(&format!(
                "{} started",
                ["MariaDB", "PHP-FPM", "Caddy"][index]
            ));
            Ok(())
        })();
        if result.is_err() {
            let _ = self.stop_service(index);
            match index {
                0 => self.db.wanted = true,
                1 => self.php.wanted = true,
                2 => self.web.wanted = true,
                _ => unreachable!(),
            }
        }
        result
    }
    pub fn stop_service(&mut self, index: usize) -> Result<()> {
        match index {
            0 => self.db.stop()?,
            1 => self.php.stop()?,
            2 => self.web.stop()?,
            _ => bail!("Unknown service"),
        }
        self.audit(&format!(
            "{} stopped",
            ["MariaDB", "PHP-FPM", "Caddy"][index]
        ));
        Ok(())
    }
    pub fn start(&mut self) -> Result<()> {
        let before = self.statuses();
        for index in 0..3 {
            if let Err(error) = self.start_service(index) {
                for rollback in (0..3).rev() {
                    if !before[rollback] {
                        let _ = self.stop_service(rollback);
                    }
                }
                return Err(error);
            }
        }
        self.audit("All services started");
        Ok(())
    }
    pub fn stop(&mut self) -> Result<()> {
        self.web.stop()?;
        self.php.stop()?;
        self.db.stop()?;
        self.audit("All services stopped");
        Ok(())
    }
    pub fn health_regression(&mut self) -> Result<()> {
        self.stop()?;
        for index in 0..3 {
            self.start_service(index)?;
            let states = self.health().map(|h| h.state);
            let mut expected = [State::Stopped; 3];
            expected[index] = State::Ready;
            ensure!(
                states == expected,
                "Independent readiness check failed: {states:?}"
            );
            self.stop_service(index)?;
        }
        self.start()?;
        ensure!(
            self.health().iter().all(|h| h.state == State::Ready),
            "Whole stack was not ready"
        );
        let client = self.root.join("config/client.cnf");
        let saved = fs::read_to_string(&client)?;
        write_private(
            &client,
            &format!(
                "[client]\nprotocol=socket\nsocket=\"{}/run/missing-health-test.sock\"\n",
                self.root.display()
            ),
        )?;
        let broken = self.health();
        write_private(&client, &saved)?;
        ensure!(
            self.statuses() == [true; 3] && broken[0].state == State::Degraded,
            "Live database with failed query was shown as ready"
        );
        ensure!(
            self.health()[0].state == State::Ready,
            "Database did not recover after probe connection restoration"
        );
        let socket = self.root.join("run/php.sock");
        let moved = self.root.join("run/php-health-test.sock");
        ensure!(
            !moved.exists(),
            "Old PHP health-test socket requires inspection"
        );
        fs::rename(&socket, &moved)?;
        let broken = self.health();
        fs::rename(&moved, &socket)?;
        ensure!(
            self.statuses() == [true; 3] && broken[1].state == State::Degraded,
            "Live PHP with unreachable socket was shown as ready"
        );
        ensure!(
            self.health()[1].state == State::Ready,
            "PHP did not recover after socket restoration"
        );
        self.stop_service(2)?;
        let config = self.root.join("config/Caddyfile");
        let saved = fs::read_to_string(&config)?;
        write_private(
            &config,
            &saved.replace(health::HTTP_REPLY, "wrong-readiness-identity"),
        )?;
        self.web.start(
            Command::new(CADDY)
                .env("XDG_DATA_HOME", self.root.join("config/caddy-data"))
                .env("XDG_CONFIG_HOME", self.root.join("config/caddy-config"))
                .args([
                    "run",
                    "--config",
                    &config.display().to_string(),
                    "--adapter",
                    "caddyfile",
                ]),
            &self.root.join("logs/caddy.log"),
        )?;
        thread::sleep(Duration::from_millis(700));
        let broken = self.health();
        let alive = self.statuses();
        let stopped = self.stop_service(2);
        write_private(&config, &saved)?;
        stopped?;
        ensure!(
            alive == [true; 3]
                && broken[2].state == State::Degraded
                && broken[2].detail.contains("identity"),
            "Live Caddy with a wrong response was shown as ready or not exercised"
        );
        self.start_service(2)?;
        ensure!(
            self.health()[2].state == State::Ready,
            "Caddy did not recover after readiness route restoration"
        );
        // A guardian exit is unrequested here: wanted stays true until an explicit Stop.
        drop(
            self.php
                .child
                .as_mut()
                .context("PHP guardian missing")?
                .stdin
                .take(),
        );
        let end = Instant::now() + Duration::from_secs(5);
        while self.php.running() && Instant::now() < end {
            thread::sleep(Duration::from_millis(50));
        }
        ensure!(
            self.health()[1].state == State::Degraded,
            "Unexpected service exit was shown as an intentional stop"
        );
        self.stop_service(1)?;
        ensure!(
            self.health()[1].state == State::Stopped,
            "Explicit stop did not clear degraded state"
        );
        self.start_service(1)?;
        ensure!(
            self.health()[1].state == State::Ready,
            "PHP could not restart after an unexpected exit"
        );
        self.stop()?;
        ensure!(
            self.health().iter().all(|h| h.state == State::Stopped),
            "Stopped services were probed or remained ready"
        );
        Ok(())
    }
    fn valid_db(name: &str) -> Result<()> {
        ensure!(
            name.starts_with("sandbox_")
                && name.len() < 64
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
            "Only sandbox_ database names are managed"
        );
        Ok(())
    }
    pub fn import(&mut self, file: &Path) -> Result<String> {
        ensure!(self.db.running(), "Start the stack first");
        ensure!(file.is_file(), "SQL file not found");
        // Early user-facing guardrail; the schema-scoped account below enforces privileges.
        let text = fs::read_to_string(file)?;
        let upper = text.to_ascii_uppercase();
        for word in [
            "CREATE DATABASE",
            "CREATE SCHEMA",
            "DROP DATABASE",
            "USE `",
            "USE ",
            "CREATE USER",
            "GRANT ",
            "INTO OUTFILE",
            "INTO DUMPFILE",
            "SET GLOBAL",
            "LOAD DATA",
            "INSTALL PLUGIN",
        ] {
            ensure!(
                !upper.contains(word),
                "Import contains a server-level instruction ({word}); review manually first"
            );
        }
        let name = format!("sandbox_{}", stamp());
        Self::valid_db(&name)?;
        self.sql(&format!(
            "CREATE DATABASE `{name}` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;"
        ))?;
        if let Err(error) = self.import_scoped(file, &name) {
            self.audit("SQL import failed; partial sandbox retained for inspection");
            return Err(error.context(format!("Import failed. Partial database {name} was retained; other databases were not selected as an import target.")));
        }
        self.settings.databases.push(name.clone());
        self.save()?;
        self.audit("SQL imported into new sandbox");
        Ok(name)
    }
    fn import_scoped(&self, file: &Path, name: &str) -> Result<()> {
        Self::valid_db(name)?;
        let nonce = hex_random()?;
        let user = format!("dammp_import_{}", &nonce[..16]);
        let password = hex_random()?;
        let config = self.root.join(format!("config/import-{nonce}.cnf"));
        let imported = (|| {
            self.sql(&format!("CREATE USER '{user}'@'localhost' IDENTIFIED BY '{password}'; GRANT ALL PRIVILEGES ON `{name}`.* TO '{user}'@'localhost';"))?;
            write_private(&config,&format!("[client]\nprotocol=socket\nsocket=\"{}/run/db.sock\"\nuser={user}\npassword={password}\n",self.root.display()))?;
            let status = Command::new(format!("{DB}/mariadb"))
                .arg(format!("--defaults-file={}", config.display()))
                .args(["--binary-mode", "--local-infile=0", name])
                .stdin(Stdio::from(File::open(file)?))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()?;
            ensure!(
                status.success(),
                "Schema-scoped SQL import was rejected or failed"
            );
            Ok(())
        })();
        let cleanup = self.sql(&format!("DROP USER IF EXISTS '{user}'@'localhost';"));
        if config.exists() {
            fs::remove_file(&config).context("Could not remove temporary import credentials")?;
        }
        cleanup.context(
            "Temporary import account cleanup failed; restart MariaDB and review accounts",
        )?;
        imported
    }
    pub fn counts(&self, name: &str) -> Result<String> {
        Self::valid_db(name)?;
        self.sql(&format!(
            "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema='{name}';"
        ))
    }
    pub fn fingerprint(&self, name: &str) -> Result<String> {
        Self::valid_db(name)?;
        let o = checked(
            Command::new(format!("{DB}/mariadb-dump"))
                .arg(format!(
                    "--defaults-file={}",
                    self.root.join("config/client.cnf").display()
                ))
                .args([
                    "--skip-comments",
                    "--skip-dump-date",
                    "--skip-extended-insert",
                    "--skip-add-locks",
                    "--skip-disable-keys",
                    "--hex-blob",
                    "--order-by-primary",
                    name,
                ]),
            "Database fingerprint",
        )?;
        Ok(format!("{:x}", Sha256::digest(o)))
    }
    pub fn backup(&mut self, name: &str) -> Result<PathBuf> {
        Self::valid_db(name)?;
        ensure!(self.db.running(), "Start stack before backup");
        let id = format!("{}-{}-{name}", stamp(), &hex_random()?[..8]);
        let transaction = recovery::BackupDir::new(&self.root.join("backups"), &id)?;
        let folder = transaction.path().to_path_buf();
        let web_was = self.web.running();
        let php_was = self.php.running();
        let result: Result<PathBuf> = (|| {
            self.web.stop()?;
            self.php.stop()?;
            let sql = folder.join("database.sql");
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&sql)?;
            let mut dump = Command::new(format!("{DB}/mariadb-dump"));
            dump.arg(format!(
                "--defaults-file={}",
                self.root.join("config/client.cnf").display()
            ))
            .args([
                "--single-transaction",
                "--routines",
                "--events",
                "--triggers",
                "--hex-blob",
                name,
            ]);
            let status = backup_helper(&dump, Stdio::from(file), Stdio::null())?;
            ensure!(
                status.success(),
                "Database backup failed; incomplete backup has no manifest"
            );
            // A stopped web tier makes the optional file snapshot consistent with the SQL snapshot.
            let site = self
                .webroot()
                .parent()
                .context("Invalid web root")?
                .to_path_buf();
            let archive = folder.join("site.tar.gz");
            let mut tar = Command::new("/usr/bin/tar");
            tar.args(["-czf"])
                .arg(&archive)
                .args([
                    "--exclude=./vendor",
                    "--exclude=./node_modules",
                    "--exclude=./.git",
                ])
                .arg("-C")
                .arg(&site)
                .arg(".");
            let status = backup_helper(&tar, Stdio::inherit(), Stdio::inherit())?;
            fs::set_permissions(&archive, fs::Permissions::from_mode(0o600))?;
            ensure!(
                status.success(),
                "File archive failed; backup is incomplete"
            );
            let manifest = serde_json::json!({"format":1,"database":name,"database_sha256":hash(&sql)?,"site_sha256":hash(&archive)?,"source_webroot":self.webroot(),"created_ms":stamp(),"note":"Restore always creates a fresh sandbox. Site archive is recovered separately for review."});
            write_private(
                &folder.join("manifest.json"),
                &serde_json::to_string_pretty(&manifest)?,
            )?;
            let published = transaction.publish()?;
            self.audit("Backup completed with SHA256 manifest");
            Ok(published)
        })();
        let resumed = recovery::resume([php_was, web_was], |index| self.start_service(index));
        if resumed.is_err() {
            self.audit("Backup workflow could not restore all prior service states; every selected service was attempted");
        }
        match (result, resumed) {
            (Ok(path), Ok(())) => Ok(path),
            (Ok(path), Err(error)) => Err(error.context(format!(
                "Verified backup is available at {}; service recovery failed",
                path.display()
            ))),
            (Err(error), Ok(())) => Err(error),
            (Err(backup), Err(resume)) => {
                bail!("Backup failed: {backup:#}; service recovery also failed: {resume:#}")
            }
        }
    }
    pub fn restore(&mut self, folder: &Path) -> Result<String> {
        let base = self.root.join("backups").canonicalize()?;
        let selected = folder.canonicalize()?;
        ensure!(
            selected.starts_with(&base),
            "Choose a managed backup folder"
        );
        ensure!(
            !selected.strip_prefix(&base)?.components().any(|p| p
                .as_os_str()
                .to_string_lossy()
                .starts_with(".dammp-incomplete-")),
            "This backup is incomplete. Choose a published, verified backup folder."
        );
        let m: serde_json::Value =
            serde_json::from_slice(&fs::read(folder.join("manifest.json"))?)?;
        ensure!(
            m["database_sha256"].as_str() == Some(&hash(&folder.join("database.sql"))?),
            "SQL checksum mismatch"
        );
        ensure!(
            m["site_sha256"].as_str() == Some(&hash(&folder.join("site.tar.gz"))?),
            "Site checksum mismatch"
        );
        let recovered = self.root.join("recovered-sites");
        private_dir(&recovered)?;
        let staging = recovered.join(format!("restore-stage-{}", stamp()));
        ensure!(
            !staging.exists(),
            "Recovery staging destination already exists"
        );
        private_dir(&staging)?;
        let restored: Result<String> = (|| {
            let decoder = flate2::read::GzDecoder::new(File::open(folder.join("site.tar.gz"))?);
            security::extract(decoder, &staging, &self.settings.restore_limits)?;
            let name = self.import(&folder.join("database.sql"))?;
            let destination = recovered.join(&name);
            ensure!(!destination.exists(), "Recovery destination already exists");
            fs::rename(&staging, destination)?;
            Ok(name)
        })();
        if restored.is_err() {
            fs::remove_dir_all(&staging)
                .context("Restore failed; could not remove its new partial recovery folder")?;
        }
        let name = restored?;
        self.audit("Backup restored into a fresh sandbox and private recovered-sites folder");
        Ok(name)
    }
    pub fn log_tail(&self, which: &str) -> String {
        logs::tail(&self.root.join("logs"), which)
            .unwrap_or_else(|e| format!("Could not read private log: {e}"))
    }
}
impl Drop for Stack {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn network_boundaries() {
        for a in [
            "0.0.0.0:8741",
            "[::]:8741",
            "192.168.1.1:8741",
            "127.0.0.1:80",
        ] {
            assert!(!endpoint_ok(a.parse().unwrap()));
        }
        assert!(endpoint_ok("127.0.0.1:8741".parse().unwrap()));
    }
    #[test]
    fn database_boundaries() {
        assert!(Stack::valid_db("sandbox_123").is_ok());
        for n in ["mysql", "home_management", "sandbox_`;DROP", "sandbox_../x"] {
            assert!(Stack::valid_db(n).is_err());
        }
    }
    #[test]
    fn private_file_and_hash() {
        let p = std::env::temp_dir().join(format!("dillon-private-{}.txt", stamp()));
        write_private(&p, "test").unwrap();
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            hash(&p).unwrap(),
            "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
        );
    }
    #[test]
    fn private_paths_reject_symlinks() {
        let root = std::env::temp_dir().join(format!("dammp-links-{}", stamp()));
        private_dir(&root).unwrap();
        let original = root.join("original");
        write_private(&original, "unchanged").unwrap();
        let link = root.join("link");
        std::os::unix::fs::symlink(&original, &link).unwrap();
        assert!(write_private(&link, "overwrite").is_err());
        assert_eq!(fs::read_to_string(&original).unwrap(), "unchanged");
        let directory_link = root.join("directory-link");
        std::os::unix::fs::symlink(&root, &directory_link).unwrap();
        assert!(private_dir(&directory_link).is_err());
    }
}
