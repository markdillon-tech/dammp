//! Bounded, read-only readiness probes. No remote hosts, application scripts or credentials in diagnostics.
use anyhow::{bail, ensure, Context, Result};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{ffi::OsStrExt, net::UnixStream},
    },
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const PING_PATH: &str = "/__dammp_fpm_ping";
pub const FPM_REPLY: &str = "dammp-fpm-ready";
pub const HTTP_PATH: &str = "/__dammp/health";
pub const HTTP_REPLY: &str = "dammp-caddy-ready";
const TIMEOUT: Duration = Duration::from_millis(700);
const LIMIT: usize = 8192;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    Starting,
    Ready,
    Degraded,
    #[default]
    Stopped,
}
impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Starting => "Starting",
            Self::Ready => "Ready",
            Self::Degraded => "Degraded",
            Self::Stopped => "Stopped",
        }
    }
}
#[derive(Clone, Debug)]
pub struct Health {
    pub state: State,
    pub detail: String,
    pub checked_at: Instant,
}
impl Default for Health {
    fn default() -> Self {
        Self::new(State::Stopped, "Service is stopped.")
    }
}
impl Health {
    pub fn new(state: State, detail: impl Into<String>) -> Self {
        Self {
            state,
            detail: detail.into(),
            checked_at: Instant::now(),
        }
    }
    pub fn assess(
        alive: bool,
        wanted: bool,
        probe: impl FnOnce() -> Result<()>,
        success: &str,
    ) -> Self {
        if !alive {
            return if wanted {
                Self::new(State::Degraded,"Service exited or failed to start. Check its log; no automatic restart is attempted.")
            } else {
                Self::default()
            };
        }
        match probe() {
            Ok(()) => Self::new(State::Ready, success),
            Err(e) => Self::new(State::Degraded, e.to_string()),
        }
    }
    pub fn display(&self) -> Self {
        if self.state == State::Ready && self.checked_at.elapsed() > Duration::from_secs(6) {
            Self{state:State::Degraded,detail:"Health check is stale. Waiting for the next check; operations or sleep can delay it.".into(),checked_at:self.checked_at}
        } else {
            self.clone()
        }
    }
}

fn remaining(end: Instant) -> Result<Duration> {
    let remaining = end.saturating_duration_since(Instant::now());
    ensure!(!remaining.is_zero(), "Readiness probe timed out");
    Ok(remaining)
}

pub fn database(cmd: &mut Command) -> Result<()> {
    database_with_timeout(cmd, TIMEOUT)
}
fn database_with_timeout(cmd: &mut Command, timeout: Duration) -> Result<()> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Could not start database readiness query")?;
    let end = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                ensure!(status.success(),"MariaDB readiness query failed. Check its log and private connection settings.");
                let mut output = Vec::new();
                child
                    .stdout
                    .take()
                    .context("Database probe output unavailable")?
                    .take(32)
                    .read_to_end(&mut output)?;
                ensure!(
                    output == b"1\n",
                    "MariaDB readiness query returned an unexpected result"
                );
                return Ok(());
            }
            Ok(None) if Instant::now() < end => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                bail!("MariaDB readiness query timed out or could not be observed");
            }
        }
    }
}

fn record(kind: u8, body: &[u8]) -> Vec<u8> {
    let n = body.len() as u16;
    let mut bytes = vec![1, kind, 0, 1, (n >> 8) as u8, n as u8, 0, 0];
    bytes.extend_from_slice(body);
    bytes
}
fn request() -> Vec<u8> {
    let mut bytes = record(1, &[0, 1, 0, 0, 0, 0, 0, 0]);
    let mut params = Vec::new();
    for (key, value) in [
        ("REQUEST_METHOD", "GET"),
        ("SCRIPT_NAME", PING_PATH),
        ("SCRIPT_FILENAME", PING_PATH),
        ("REQUEST_URI", PING_PATH),
        ("QUERY_STRING", ""),
        ("SERVER_PROTOCOL", "HTTP/1.1"),
        ("GATEWAY_INTERFACE", "CGI/1.1"),
    ] {
        params.extend([key.len() as u8, value.len() as u8]);
        params.extend_from_slice(key.as_bytes());
        params.extend_from_slice(value.as_bytes());
    }
    bytes.extend(record(4, &params));
    bytes.extend(record(4, &[]));
    bytes.extend(record(5, &[]));
    bytes
}
fn unix_read(stream: &mut UnixStream, buffer: &mut [u8], end: Instant) -> Result<()> {
    let mut offset = 0;
    while offset < buffer.len() {
        stream.set_read_timeout(Some(remaining(end)?))?;
        let n = stream
            .read(&mut buffer[offset..])
            .context("PHP-FPM ping timed out or failed")?;
        ensure!(n > 0, "PHP-FPM closed its readiness response early");
        offset += n;
    }
    Ok(())
}
fn parse_cgi(output: &[u8]) -> Result<()> {
    let text = std::str::from_utf8(output).context("PHP-FPM returned invalid readiness data")?;
    let (headers, body) = text
        .split_once("\r\n\r\n")
        .context("PHP-FPM readiness response was incomplete")?;
    for line in headers.lines() {
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("status") {
                ensure!(
                    value.trim().split_whitespace().next() == Some("200"),
                    "PHP-FPM readiness returned a failure status"
                );
            }
        }
    }
    ensure!(
        body.trim() == FPM_REPLY,
        "PHP-FPM readiness identity did not match. Restart PHP after configuration changes."
    );
    Ok(())
}
pub fn fpm(socket: &Path) -> Result<()> {
    fpm_with_timeout(socket, TIMEOUT)
}
fn connect_unix(socket: &Path, end: Instant) -> Result<UnixStream> {
    let path = socket.as_os_str().as_bytes();
    // A nonblocking connect is required: a full Unix-socket backlog must not hang the monitor.
    let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    ensure!(
        path.len() < address.sun_path.len() && !path.contains(&0),
        "PHP-FPM socket path is invalid or too long"
    );
    address.sun_family = libc::AF_UNIX as _;
    #[cfg(target_os = "macos")]
    {
        address.sun_len = std::mem::size_of::<libc::sockaddr_un>() as _;
    }
    for (dst, src) in address.sun_path.iter_mut().zip(path) {
        *dst = *src as _;
    }
    let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
    ensure!(fd >= 0, "Could not create PHP-FPM readiness socket");
    // From here the stream owns fd and closes it on every error path.
    let stream = unsafe { UnixStream::from_raw_fd(fd) };
    ensure!(
        unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } >= 0,
        "Could not secure readiness socket descriptor"
    );
    stream.set_nonblocking(true)?;
    let connected = unsafe {
        libc::connect(
            fd,
            &address as *const _ as *const libc::sockaddr,
            std::mem::size_of_val(&address) as _,
        )
    };
    if connected < 0 {
        let code = std::io::Error::last_os_error().raw_os_error();
        ensure!(
            matches!(code, Some(libc::EINPROGRESS | libc::EAGAIN)),
            "PHP-FPM readiness socket is unavailable"
        );
        loop {
            let mut poll = libc::pollfd {
                fd: stream.as_raw_fd(),
                events: libc::POLLOUT,
                revents: 0,
            };
            let count = unsafe {
                libc::poll(
                    &mut poll,
                    1,
                    remaining(end)?.as_millis().max(1).min(i32::MAX as u128) as i32,
                )
            };
            if count < 0
                && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
            {
                continue;
            }
            ensure!(count > 0, "PHP-FPM readiness connection timed out");
            let mut error: libc::c_int = 0;
            let mut size = std::mem::size_of_val(&error) as libc::socklen_t;
            ensure!(
                unsafe {
                    libc::getsockopt(
                        fd,
                        libc::SOL_SOCKET,
                        libc::SO_ERROR,
                        &mut error as *mut _ as *mut _,
                        &mut size,
                    )
                } == 0
                    && error == 0,
                "PHP-FPM readiness connection failed"
            );
            break;
        }
    }
    stream.set_nonblocking(false)?;
    Ok(stream)
}
fn fpm_with_timeout(socket: &Path, timeout: Duration) -> Result<()> {
    let end = Instant::now() + timeout;
    let mut stream = connect_unix(socket, end)?;
    stream.set_write_timeout(Some(remaining(end)?))?;
    stream.write_all(&request())?;
    let mut output = Vec::new();
    let mut total = 0;
    for _ in 0..64 {
        let mut header = [0u8; 8];
        unix_read(&mut stream, &mut header, end)?;
        ensure!(
            header[0] == 1 && header[2] == 0 && header[3] == 1,
            "PHP-FPM returned an invalid FastCGI record"
        );
        let length = u16::from_be_bytes([header[4], header[5]]) as usize;
        total += length;
        ensure!(
            total <= LIMIT,
            "PHP-FPM readiness response exceeded its limit"
        );
        let mut body = vec![0; length];
        unix_read(&mut stream, &mut body, end)?;
        let mut padding = vec![0; header[6] as usize];
        unix_read(&mut stream, &mut padding, end)?;
        match header[1] {
            6 => output.extend(body),
            7 => ensure!(
                body.is_empty(),
                "PHP-FPM reported an error during its readiness ping"
            ),
            3 => {
                ensure!(
                    body.len() == 8 && body[..5] == [0, 0, 0, 0, 0],
                    "PHP-FPM readiness request did not complete successfully"
                );
                return parse_cgi(&output);
            }
            _ => bail!("PHP-FPM returned an unexpected readiness record"),
        }
    }
    bail!("PHP-FPM readiness response contained too many records")
}

fn validate_http(output: &[u8]) -> Result<()> {
    let text = std::str::from_utf8(output).context("Caddy returned invalid readiness data")?;
    let (headers, body) = text
        .split_once("\r\n\r\n")
        .context("Caddy readiness response was incomplete")?;
    let mut status = headers.lines().next().unwrap_or("").split_whitespace();
    ensure!(
        matches!(status.next(), Some("HTTP/1.0" | "HTTP/1.1")) && status.next() == Some("200"),
        "Caddy readiness endpoint did not return HTTP 200"
    );
    ensure!(
        body.trim() == HTTP_REPLY,
        "Caddy readiness identity did not match. Restart Caddy to refresh its routes."
    );
    Ok(())
}
pub fn http(port: u16) -> Result<()> {
    http_with_timeout(port, TIMEOUT)
}
fn http_with_timeout(port: u16, timeout: Duration) -> Result<()> {
    let end = Instant::now() + timeout;
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&address, remaining(end)?)
        .context("Caddy readiness endpoint is unreachable")?;
    stream.set_write_timeout(Some(remaining(end)?))?;
    write!(
        stream,
        "GET {HTTP_PATH} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )?;
    let mut output = Vec::new();
    let mut buffer = [0u8; 1024];
    loop {
        stream.set_read_timeout(Some(remaining(end)?))?;
        let n = stream
            .read(&mut buffer)
            .context("Caddy readiness response timed out or failed")?;
        if n == 0 {
            break;
        }
        ensure!(
            output.len() + n <= LIMIT,
            "Caddy readiness response exceeded its limit"
        );
        output.extend_from_slice(&buffer[..n]);
    }
    validate_http(&output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stopped_and_crashed_are_distinct() {
        assert_eq!(
            Health::assess(
                false,
                false,
                || panic!("must not probe an unowned endpoint"),
                ""
            )
            .state,
            State::Stopped
        );
        assert_eq!(
            Health::assess(
                false,
                true,
                || panic!("must not probe an unowned endpoint"),
                ""
            )
            .state,
            State::Degraded
        );
    }
    #[test]
    fn readiness_is_not_process_liveness() {
        assert_eq!(
            Health::assess(true, true, || Ok(()), "ok").state,
            State::Ready
        );
        assert_eq!(
            Health::assess(true, true, || bail!("failed"), "ok").state,
            State::Degraded
        );
    }
    #[test]
    fn rejects_wrong_http_identity_and_status() {
        assert!(validate_http(b"HTTP/1.0 200 OK\r\n\r\ndammp-caddy-ready").is_ok());
        assert!(validate_http(b"HTTP/1.1 200 OK\r\n\r\nother service").is_err());
        assert!(validate_http(b"HTTP/1.1 503 Unavailable\r\n\r\ndammp-caddy-ready").is_err());
    }
    #[test]
    fn rejects_incomplete_or_failed_fpm_reply() {
        assert!(parse_cgi(b"Content-type: text/plain\r\n\r\ndammp-fpm-ready").is_ok());
        assert!(parse_cgi(b"Status: 500 Error\r\n\r\ndammp-fpm-ready").is_err());
        assert!(parse_cgi(b"pong").is_err());
    }
    #[test]
    fn bounded_database_probe() {
        let start = Instant::now();
        assert!(database_with_timeout(
            Command::new("/bin/sleep").arg("10"),
            Duration::from_millis(40)
        )
        .is_err());
        assert!(start.elapsed() < Duration::from_secs(1));
    }
    #[test]
    fn stale_checks_never_stay_green() {
        let mut h = Health::new(State::Ready, "ok");
        h.checked_at = Instant::now() - Duration::from_secs(7);
        assert_eq!(h.display().state, State::Degraded);
    }
    #[test]
    fn http_timeout_and_size_limit() {
        for huge in [false, true] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                let mut b = [0; 1024];
                let _ = socket.read(&mut b);
                if huge {
                    let _ = socket.write_all(&vec![b'x'; LIMIT + 1024]);
                } else {
                    thread::sleep(Duration::from_millis(150));
                }
            });
            assert!(http_with_timeout(port, Duration::from_millis(50)).is_err());
            server.join().unwrap();
        }
    }
}
