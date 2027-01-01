use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;
use std::sync::Arc;
use std::thread;
use tiny_http::{Header, Method, Request, Response, Server};

// Keep one loopback origin per profile so restored tabs and localStorage survive a restart.
// A second invocation hands its URLs to the existing Chromium process.
pub struct Home {
    pub url: String,
    listener: Option<(File, Arc<Server>)>,
}

impl Drop for Home {
    fn drop(&mut self) {
        if let Some((_, server)) = &self.listener {
            server.unblock();
        }
    }
}

impl Home {
    pub fn is_primary(&self) -> bool {
        self.listener.is_some()
    }

    pub fn start(profile: &Path) -> io::Result<Self> {
        let mut state = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(profile.join("start.port"))?;
        let owner = match state.try_lock() {
            Ok(()) => true,
            Err(std::fs::TryLockError::WouldBlock) => false,
            Err(e) => return Err(e.into()),
        };
        let mut value = String::new();
        state.read_to_string(&mut value)?;
        let port = if value.is_empty() && owner {
            0
        } else {
            value
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|p| *p >= 1024)
                .ok_or_else(|| io::Error::other("시작 화면 포트 정보를 읽지 못했습니다."))?
        };
        if !owner {
            return Ok(Self {
                url: format!("http://127.0.0.1:{port}/"),
                listener: None,
            });
        }

        // Fail closed if another program has taken the profile's saved port.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        let addr = listener.local_addr()?;
        if port == 0 {
            state.rewind()?;
            writeln!(state, "{}", addr.port())?;
            state.sync_data()?;
        }
        let host = addr.to_string();
        let server = Arc::new(Server::from_listener(listener, None).map_err(io::Error::other)?);
        let worker = Arc::clone(&server);
        thread::Builder::new()
            .name("start-page".into())
            .spawn(move || {
                for request in worker.incoming_requests() {
                    respond(request, &host);
                }
            })?;
        Ok(Self {
            url: format!("http://{addr}/"),
            listener: Some((state, server)),
        })
    }
}

fn respond(request: Request, host: &str) {
    let allowed = request
        .headers()
        .iter()
        .any(|h| h.field.equiv("Host") && h.value.as_str() == host);
    if !allowed || !matches!(request.method(), Method::Get | Method::Head) {
        let _ = request.respond(Response::empty(403));
        return;
    }
    let (typ, bytes): (&str, &[u8]) = match request.url() {
        "/" => (
            "text/html; charset=utf-8",
            include_bytes!("../ui/index.html"),
        ),
        "/start.css" => ("text/css; charset=utf-8", include_bytes!("../ui/start.css")),
        "/start.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("../ui/start.js"),
        ),
        "/icon.svg" => ("image/svg+xml", include_bytes!("../ui/icon.svg")),
        "/landscape.svg" => ("image/svg+xml", crate::landscape::LAKE.as_bytes()),
        _ => {
            let _ = request.respond(Response::empty(404));
            return;
        }
    };
    let mut response = Response::from_data(bytes);
    for (key, value) in [
        ("Content-Type", typ),
        ("Cache-Control", "no-store"),
        (
            "Content-Security-Policy",
            "default-src 'none'; style-src 'self'; script-src 'self'; img-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
        ),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Cross-Origin-Resource-Policy", "same-origin"),
    ] {
        response.add_header(Header::from_bytes(key, value).expect("static HTTP header"));
    }
    let _ = request.respond(response);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;
    use std::time::Duration;

    fn fetch(home: &Home, method: &str, path: &str, host: Option<&str>) -> String {
        let addr = home.url.trim_start_matches("http://").trim_end_matches('/');
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let host = host.unwrap_or(addr);
        write!(stream, "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").unwrap();
        let mut result = String::new();
        stream.read_to_string(&mut result).unwrap();
        result
    }

    #[test]
    fn serves_only_embedded_get_and_head_requests() {
        let dir = tempfile::tempdir().unwrap();
        let home = Home::start(dir.path()).unwrap();
        for path in [
            "/",
            "/start.css",
            "/start.js",
            "/icon.svg",
            "/landscape.svg",
        ] {
            let page = fetch(&home, "GET", path, None);
            assert!(page.starts_with("HTTP/1.1 200"), "{path}");
            assert!(page.contains("frame-ancestors 'none'"));
        }
        for (method, path, host, code) in [
            ("HEAD", "/", None, 200),
            ("GET", "/../start.port", None, 404),
            ("GET", "/", Some("other.example"), 403),
            ("POST", "/", None, 403),
        ] {
            assert!(fetch(&home, method, path, host).starts_with(&format!("HTTP/1.1 {code}")));
        }
    }

    #[test]
    fn concurrent_launchers_share_the_listener_for_one_profile() {
        let dir = tempfile::tempdir().unwrap();
        let first = Home::start(dir.path()).unwrap();
        let second = Home::start(dir.path()).unwrap();
        assert!(first.is_primary() && !second.is_primary());
        assert_eq!(first.url, second.url);
        assert!(fetch(&second, "GET", "/", None).contains("시작 페이지"));
    }

    #[test]
    fn refuses_a_port_held_by_an_unrelated_process() {
        let dir = tempfile::tempdir().unwrap();
        let other = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        std::fs::write(
            dir.path().join("start.port"),
            other.local_addr().unwrap().port().to_string(),
        )
        .unwrap();
        assert!(Home::start(dir.path()).is_err());
    }
}
