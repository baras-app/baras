use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use memchr::memmem;

use crate::error::CliError;
use crate::output::LiveState;

/// A client that stalls holds up the log for this long at most
const CLIENT_TIMEOUT: Duration = Duration::from_millis(200);
const REQUEST_MAX: usize = 4096;

/// Answers `GET /` with the state as it is, to programs on this computer only
pub struct Port {
    listener: TcpListener,
}

impl Port {
    pub fn open(port: u16) -> Result<Self, CliError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .and_then(|listener| listener.set_nonblocking(true).map(|()| listener))
            .map_err(|source| CliError::Port { port, source })?;
        Ok(Self { listener })
    }

    pub fn address(&self) -> Option<SocketAddr> {
        self.listener.local_addr().ok()
    }

    /// Call it often: answers whoever asked since the last call
    pub fn answer(&self, state: impl FnOnce() -> LiveState) {
        let clients: Vec<TcpStream> = std::iter::from_fn(|| self.listener.accept().ok())
            .map(|(client, _)| client)
            .collect();
        if clients.is_empty() {
            return;
        }
        let body = serde_json::to_vec(&state()).unwrap_or_default();
        for client in clients {
            if let Err(e) = reply(client, &body) {
                tracing::debug!("a request on the port was not answered: {e}");
            }
        }
    }
}

fn reply(mut client: TcpStream, state: &[u8]) -> io::Result<()> {
    // Windows hands the listener's mode on
    client.set_nonblocking(false)?;
    client.set_read_timeout(Some(CLIENT_TIMEOUT))?;
    client.set_write_timeout(Some(CLIENT_TIMEOUT))?;

    let started = Instant::now();
    let mut request = [0u8; REQUEST_MAX];
    let mut len = 0;
    while len < request.len()
        && memmem::find(&request[..len], b"\r\n\r\n").is_none()
        && started.elapsed() < CLIENT_TIMEOUT
    {
        match client.read(&mut request[len..])? {
            0 => break,
            read => len += read,
        }
    }
    let (status, body) = match request[..len].starts_with(b"GET / ") {
        true => ("200 OK", state),
        false => ("404 Not Found", &b"{}"[..]),
    };
    write!(
        client,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    client.write_all(body)
}
