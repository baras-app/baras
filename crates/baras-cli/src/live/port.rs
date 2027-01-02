use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use memchr::memmem;

use crate::error::CliError;
use crate::output::LiveState;

/// For the whole exchange
const CLIENT_TIMEOUT: Duration = Duration::from_secs(2);
const CLIENTS_MAX: usize = 32;
const REQUEST_MAX: usize = 16 * 1024;
const HEAD_END: &[u8] = b"\r\n\r\n";

/// Answers `GET /` with the state as it is, to programs on this computer only. Never waits for a client: the log is read
/// on the same thread.
pub struct Port {
    listener: TcpListener,
    clients: Vec<Client>,
    /// Also to pages in a browser
    allow_browsers: bool,
}

struct Client {
    stream: TcpStream,
    came: Instant,
    request: Vec<u8>,
    /// Bytes still to send
    reply: Option<Vec<u8>>,
    sent: usize,
}

impl Port {
    pub fn open(port: u16, allow_browsers: bool) -> Result<Self, CliError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .and_then(|listener| listener.set_nonblocking(true).map(|()| listener))
            .map_err(|source| CliError::Port { port, source })?;
        Ok(Self {
            listener,
            clients: Vec::new(),
            allow_browsers,
        })
    }

    pub fn address(&self) -> Option<SocketAddr> {
        self.listener.local_addr().ok()
    }

    /// Call it often: each time everybody gets as far as they can without waiting
    pub fn answer(&mut self, state: impl Fn() -> LiveState) {
        while self.clients.len() < CLIENTS_MAX
            && let Ok((stream, _)) = self.listener.accept()
        {
            if stream.set_nonblocking(true).is_ok() {
                self.clients.push(Client {
                    stream,
                    came: Instant::now(),
                    request: Vec::new(),
                    reply: None,
                    sent: 0,
                });
            }
        }
        let mut body = None;
        let allow_browsers = self.allow_browsers;
        self.clients.retain_mut(|client| {
            let state = || {
                let body = body.get_or_insert_with(|| serde_json::to_vec(&state()).unwrap_or_default());
                body.clone()
            };
            match client.go_on(allow_browsers, state) {
                Ok(is_done) => !is_done && client.came.elapsed() < CLIENT_TIMEOUT,
                Err(e) => {
                    tracing::debug!("a request on the port was not answered: {e}");
                    false
                }
            }
        });
    }
}

impl Client {
    /// Whether it has its whole answer
    fn go_on(&mut self, allow_browsers: bool, state: impl FnOnce() -> Vec<u8>) -> io::Result<bool> {
        if self.reply.is_none() {
            if !self.read()? {
                return Ok(false);
            }
            self.reply = Some(reply(&self.request, allow_browsers, state));
        }
        let reply = self.reply.as_deref().unwrap_or_default();
        while self.sent < reply.len() {
            match self.stream.write(&reply[self.sent..]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(sent) => self.sent += sent,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(false),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(true)
    }

    /// Whether the request is there
    fn read(&mut self) -> io::Result<bool> {
        let mut piece = [0; 4096];
        loop {
            if self.request.len() > REQUEST_MAX || memmem::find(&self.request, HEAD_END).is_some() {
                return Ok(true);
            }
            match self.stream.read(&mut piece) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(read) => self.request.extend_from_slice(&piece[..read]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(false),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }
}

fn reply(request: &[u8], allow_browsers: bool, state: impl FnOnce() -> Vec<u8>) -> Vec<u8> {
    let text = String::from_utf8_lossy(request);
    let mut lines = text.lines();
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, target) = (first.next().unwrap_or_default(), first.next().unwrap_or_default());
    let path = target.split('?').next().unwrap_or_default();
    let host = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("host"))
        .map(|(_, host)| host.trim());

    let empty = || b"{}".to_vec();
    let (status, body) = match (method, path) {
        _ if request.len() > REQUEST_MAX => ("431 Request Header Fields Too Large", empty()),
        // A website can point its own name at this computer to get around the browser's rules
        _ if !allow_browsers && !host.is_none_or(is_this_computer) => ("403 Forbidden", empty()),
        ("GET" | "HEAD", "/") => ("200 OK", state()),
        ("OPTIONS", "/") if allow_browsers => ("204 No Content", Vec::new()),
        _ => ("404 Not Found", empty()),
    };
    let browsers = match allow_browsers {
        true => {
            "Access-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD\r\n\
             Access-Control-Allow-Headers: *\r\nAccess-Control-Allow-Private-Network: true\r\n"
        }
        false => "",
    };
    // A 204 has no length
    let length = match status.starts_with("204") {
        true => String::new(),
        false => format!("Content-Type: application/json\r\nContent-Length: {}\r\n", body.len()),
    };
    let mut reply = format!("HTTP/1.1 {status}\r\n{length}{browsers}Connection: close\r\n\r\n").into_bytes();
    if method != "HEAD" {
        reply.extend(body);
    }
    reply
}

fn is_this_computer(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    name == "127.0.0.1" || name.eq_ignore_ascii_case("localhost")
}
