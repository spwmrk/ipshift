//! Small HTTP/1.1 client: one request per connection, and lenient enough for router firmware.
//!
//! It tells "the peer closed the connection without answering" (`Dropped`) apart from every other failure, because
//! the Huawei router does that when requests arrive back to back, and only some requests may be repeated.

use std::fmt;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use native_tls::{HandshakeError, TlsConnector, TlsStream};

use crate::lock;

const MAX_LINE: usize = 64 * 1024;
const MAX_BODY: usize = 8 * 1024 * 1024;
const MAX_RAW_CHUNKED: usize = MAX_BODY * 2;
const MAX_HEADERS: usize = 200;
const MAX_INTERIM: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    /// The peer closed the connection before sending any response byte.
    Dropped,
    Timeout,
    Other(String),
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dropped => f.write_str("ปลายทางปิดการเชื่อมต่อโดยไม่ตอบ"),
            Self::Timeout => f.write_str("หมดเวลารอคำตอบ"),
            Self::Other(detail) => f.write_str(detail),
        }
    }
}

impl From<io::Error> for HttpError {
    fn from(err: io::Error) -> Self {
        use io::ErrorKind::*;
        match err.kind() {
            ConnectionReset | ConnectionAborted | BrokenPipe | UnexpectedEof => Self::Dropped,
            TimedOut | WouldBlock => Self::Timeout,
            _ => Self::Other(err.to_string()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    pub https: bool,
    pub host: String,
    pub port: u16,
    /// Path and query, always starting with "/".
    pub path: String,
}

impl Url {
    pub fn parse(url: &str) -> Option<Self> {
        if url.bytes().any(|b| b <= 0x20 || b == 0x7f || b == b'\\') || url.chars().any(char::is_control) {
            return None;
        }
        let (https, rest) = match url.split_once("://")? {
            (s, rest) if s.eq_ignore_ascii_case("http") => (false, rest),
            (s, rest) if s.eq_ignore_ascii_case("https") => (true, rest),
            _ => return None,
        };
        let rest = rest.split('#').next()?;
        let cut = rest.find(['/', '?']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(cut);
        if authority.contains('@') {
            return None;
        }
        let default_port = if https { 443 } else { 80 };
        let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
            let (inside, after) = rest.split_once(']')?;
            if inside.is_empty() || inside.contains('[') || inside.contains(']') || !inside.contains(':') {
                return None;
            }
            let port = if after.is_empty() { default_port } else { parse_port(after.strip_prefix(':')?)? };
            (inside, port)
        } else {
            if authority.contains('[') || authority.contains(']') {
                return None;
            }
            match authority.rsplit_once(':') {
                Some((host, port)) => {
                    if host.contains(':') {
                        return None;
                    }
                    (host, parse_port(port)?)
                }
                None => (authority, default_port),
            }
        };
        if host.is_empty() {
            return None;
        }
        let path = if tail.starts_with('/') { tail.to_owned() } else { format!("/{tail}") };
        Some(Self { https, host: host.to_owned(), port, path })
    }

    pub fn authority(&self) -> String {
        let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        if self.port == if self.https { 443 } else { 80 } { host } else { format!("{host}:{}", self.port) }
    }

    pub fn same_origin(&self, other: &Self) -> bool {
        self.https == other.https && self.host.eq_ignore_ascii_case(&other.host) && self.port == other.port
    }

    /// Resolve a link found in a document at this address.
    pub fn join(&self, link: &str) -> String {
        let starts_http = link.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("http://"));
        let starts_https = link.get(..8).is_some_and(|s| s.eq_ignore_ascii_case("https://"));
        if starts_http || starts_https {
            return link.to_owned();
        }
        let origin = format!("{}://{}", if self.https { "https" } else { "http" }, self.authority());
        if link.starts_with('/') {
            return origin + link;
        }
        let base_path = self.path.split('?').next().unwrap_or("/");
        if link.starts_with('?') {
            return format!("{origin}{base_path}{link}");
        }
        format!("{origin}{}{link}", &base_path[..=base_path.rfind('/').unwrap_or(0)])
    }
}

fn parse_port(text: &str) -> Option<u16> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let port: u16 = text.parse().ok()?;
    (port > 0).then_some(port)
}

fn is_valid_token(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

const fn is_reserved_header(name: &str) -> bool {
    name.eq_ignore_ascii_case("host")
        || name.eq_ignore_ascii_case("accept-encoding")
        || name.eq_ignore_ascii_case("connection")
        || name.eq_ignore_ascii_case("content-length")
}

const fn is_sensitive_header(name: &str) -> bool {
    name.eq_ignore_ascii_case("authorization")
        || name.eq_ignore_ascii_case("cookie")
        || name.eq_ignore_ascii_case("check")
}

pub struct Request<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    pub body: &'a [u8],
    /// Limit for connecting and for each read; the whole answer may take four times as long.
    pub timeout: Duration,
}

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header_all<'a, 'b>(&'a self, name: &'b str) -> impl Iterator<Item = &'a str> + use<'a, 'b> {
        self.headers.iter().filter(move |(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.header_all(name).next()
    }

    /// The body as text, without the byte order mark this router puts in front of its pages.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(self.body.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&self.body)).into_owned()
    }
}

/// Send one request. Redirects are returned, not followed.
pub fn send(req: &Request) -> Result<Response, HttpError> {
    if !is_valid_token(req.method) {
        return Err(HttpError::Other("HTTP method ไม่ถูกต้อง".into()));
    }
    let url = Url::parse(req.url).ok_or_else(|| HttpError::Other("URL ไม่ถูกต้อง".into()))?;
    let mut out = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\nAccept-Encoding: identity\r\nConnection: close\r\n",
        req.method,
        url.path,
        url.authority()
    );
    for (name, value) in req.headers {
        if !is_valid_token(name) {
            return Err(HttpError::Other("HTTP header ไม่ถูกต้อง".into()));
        }
        if is_reserved_header(name) {
            continue;
        }
        let clean: String = value.chars().filter(|c| !c.is_control()).collect();
        out.push_str(name);
        out.push_str(": ");
        out.push_str(&clean);
        out.push_str("\r\n");
    }
    if !req.body.is_empty() || req.method.eq_ignore_ascii_case("POST") || req.method.eq_ignore_ascii_case("PUT") {
        out.push_str(&format!("Content-Length: {}\r\n", req.body.len()));
    }
    out.push_str("\r\n");
    let mut out = out.into_bytes();
    out.extend_from_slice(req.body);

    let tcp = connect(&url, req.timeout)?;
    tcp.set_read_timeout(Some(req.timeout))?;
    tcp.set_write_timeout(Some(req.timeout))?;
    tcp.set_nodelay(true)?;

    let deadline = Instant::now() + req.timeout * 4;
    if url.https {
        let mut tls = tls_connector()?.connect(&url.host, tcp).map_err(|err| match err {
            HandshakeError::WouldBlock(_) => HttpError::Timeout,
            HandshakeError::Failure(e) => HttpError::Other(format!("TLS: {e}")),
        })?;
        exchange(&mut tls, req.method, &out, deadline, req.timeout)
    } else {
        let mut tcp = tcp;
        exchange(&mut tcp, req.method, &out, deadline, req.timeout)
    }
}

/// Like `send`, but follows up to three redirects with GET and reports HTTP 4xx/5xx as an error.
/// Sensitive headers (`Authorization`, `Cookie`, `Check`) are stripped on cross-origin redirects or HTTPS downgrades.
pub fn fetch(req: &Request) -> Result<Response, HttpError> {
    let mut current_url = Url::parse(req.url).ok_or_else(|| HttpError::Other("URL ไม่ถูกต้อง".into()))?;
    let mut headers: Vec<(&str, &str)> = req.headers.to_vec();
    let mut resp = send(req)?;
    for _ in 0..3 {
        let Some(link) = resp.header("Location").filter(|_| (300..400).contains(&resp.status)) else { break };
        let next_at = current_url.join(link);
        let next_url = Url::parse(&next_at).ok_or_else(|| HttpError::Other("URL ไม่ถูกต้อง".into()))?;
        if !current_url.same_origin(&next_url) {
            headers.retain(|(name, _)| !is_sensitive_header(name));
        }
        current_url = next_url;
        resp = send(&Request { method: "GET", url: &next_at, headers: &headers, body: b"", timeout: req.timeout })?;
    }
    if resp.status >= 400 { Err(HttpError::Other(format!("HTTP {}", resp.status))) } else { Ok(resp) }
}

fn tls_connector() -> Result<TlsConnector, HttpError> {
    static CONNECTOR: Mutex<Option<TlsConnector>> = Mutex::new(None);
    let mut slot = lock(&CONNECTOR);
    if let Some(connector) = slot.as_ref() {
        return Ok(connector.clone());
    }
    let connector = TlsConnector::new().map_err(|_| HttpError::Other("เริ่มระบบ TLS ของ Windows ไม่สำเร็จ".into()))?;
    *slot = Some(connector.clone());
    Ok(connector)
}

fn connect(url: &Url, timeout: Duration) -> Result<TcpStream, HttpError> {
    let mut last = HttpError::Other(format!("ไม่พบที่อยู่ของ {}", url.host));
    for addr in (url.host.as_str(), url.port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&addr, timeout) {
            Ok(stream) => return Ok(stream),
            Err(err) => last = err.into(),
        }
    }
    Err(last)
}

trait TimeoutStream: Read + Write {
    fn cap_read_timeout(&mut self, _remaining: Duration) {}
}

impl TimeoutStream for TcpStream {
    fn cap_read_timeout(&mut self, remaining: Duration) {
        let _ = self.set_read_timeout(Some(remaining.max(Duration::from_millis(1))));
    }
}

impl TimeoutStream for TlsStream<TcpStream> {
    fn cap_read_timeout(&mut self, remaining: Duration) {
        let _ = self.get_mut().set_read_timeout(Some(remaining.max(Duration::from_millis(1))));
    }
}

fn exchange<S: TimeoutStream>(
    stream: &mut S,
    method: &str,
    out: &[u8],
    deadline: Instant,
    read_timeout: Duration,
) -> Result<Response, HttpError> {
    stream.write_all(out)?;
    stream.flush()?;
    let mut reader =
        Reader { stream, buf: Vec::new(), pos: 0, deadline, read_timeout, started_response: false, total_read: 0 };
    let mut interim = 0;
    loop {
        let (status, headers) = reader.head()?;
        if (100..200).contains(&status) && status != 101 {
            interim += 1;
            if interim > MAX_INTERIM {
                return Err(HttpError::Other("คำตอบ HTTP ผิดรูปแบบ".into()));
            }
            continue;
        }
        let body = if method.eq_ignore_ascii_case("HEAD") || matches!(status, 204 | 304 | 101) {
            Vec::new()
        } else if is_chunked(&headers)? {
            reader.chunked()?
        } else if let Some(length) = content_length(&headers)? {
            reader.exact(length)?
        } else {
            reader.rest()?
        };
        return Ok(Response { status, headers, body });
    }
}

fn is_chunked(headers: &[(String, String)]) -> Result<bool, HttpError> {
    let mut tokens = headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("Transfer-Encoding"))
        .flat_map(|(_, v)| v.split(','))
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let Some(first) = tokens.next() else { return Ok(false) };
    let mut last = first;
    let mut seen_chunked = first.eq_ignore_ascii_case("chunked");
    for token in tokens {
        if seen_chunked {
            // Transfer-Encoding after chunked leaves message framing ambiguous.
            return Err(HttpError::Other("คำตอบ HTTP ผิดรูปแบบ".into()));
        }
        seen_chunked = token.eq_ignore_ascii_case("chunked");
        last = token;
    }
    Ok(last.eq_ignore_ascii_case("chunked"))
}

fn content_length(headers: &[(String, String)]) -> Result<Option<usize>, HttpError> {
    let mut expected: Option<usize> = None;
    for (_, raw) in headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case("Content-Length")) {
        let text = raw.trim();
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(HttpError::Other("คำตอบ HTTP ผิดรูปแบบ".into()));
        }
        let length = text.parse::<usize>().map_err(|_| HttpError::Other("คำตอบ HTTP ใหญ่เกินไป".into()))?;
        if let Some(prev) = expected
            && prev != length
        {
            return Err(HttpError::Other("คำตอบ HTTP ผิดรูปแบบ".into()));
        }
        expected = Some(length);
    }
    Ok(expected)
}

struct Reader<'a, S: TimeoutStream> {
    stream: &'a mut S,
    buf: Vec<u8>,
    pos: usize,
    deadline: Instant,
    read_timeout: Duration,
    started_response: bool,
    total_read: usize,
}

impl<S: TimeoutStream> Reader<'_, S> {
    fn compact(&mut self) {
        if self.pos == 0 {
            return;
        }
        if self.pos >= self.buf.len() {
            self.buf.clear();
            self.pos = 0;
        } else if self.pos >= 8192 {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
    }

    fn incomplete_or_dropped(&self) -> HttpError {
        if self.started_response {
            HttpError::Other("ได้รับคำตอบไม่ครบ".into())
        } else {
            HttpError::Dropped
        }
    }

    /// Read more bytes; false at the end of the stream.
    fn fill(&mut self) -> Result<bool, HttpError> {
        let Some(remaining) = self.deadline.checked_duration_since(Instant::now()) else {
            return Err(HttpError::Timeout);
        };
        if remaining.is_zero() {
            return Err(HttpError::Timeout);
        }
        if remaining < self.read_timeout {
            self.stream.cap_read_timeout(remaining);
        }
        let mut chunk = [0u8; 8192];
        let n = loop {
            match self.stream.read(&mut chunk) {
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                Err(err) => {
                    let err: HttpError = err.into();
                    return Err(if self.started_response && err == HttpError::Dropped {
                        HttpError::Other("ได้รับคำตอบไม่ครบ".into())
                    } else {
                        err
                    });
                }
                Ok(n) => break n,
            }
        };
        if n > 0 {
            self.started_response = true;
            self.total_read = self.total_read.saturating_add(n);
            self.buf.extend_from_slice(&chunk[..n]);
        }
        Ok(n > 0)
    }

    fn line(&mut self) -> Result<String, HttpError> {
        loop {
            if let Some(end) = self.buf[self.pos..].iter().position(|&b| b == b'\n') {
                let line =
                    String::from_utf8_lossy(&self.buf[self.pos..self.pos + end]).trim_end_matches('\r').to_owned();
                self.pos += end + 1;
                return Ok(line);
            }
            if self.buf.len() - self.pos > MAX_LINE {
                return Err(HttpError::Other("คำตอบ HTTP ผิดรูปแบบ".into()));
            }
            if !self.fill()? {
                return Err(self.incomplete_or_dropped());
            }
        }
    }

    fn head(&mut self) -> Result<(u16, Vec<(String, String)>), HttpError> {
        let first = self.line()?;
        let mut parts = first.split_whitespace();
        let version = parts.next().unwrap_or("");
        let code = parts.next().unwrap_or("");
        let status = if matches!(version, "HTTP/1.0" | "HTTP/1.1")
            && code.len() == 3
            && code.bytes().all(|b| b.is_ascii_digit())
        {
            code.parse().unwrap_or(0)
        } else {
            0
        };
        if !(100..=599).contains(&status) {
            return Err(HttpError::Other("คำตอบ HTTP ผิดรูปแบบ".into()));
        }
        let mut headers = Vec::new();
        loop {
            let line = self.line()?;
            if line.is_empty() {
                self.compact();
                return Ok((status, headers));
            }
            if headers.len() >= MAX_HEADERS {
                return Err(HttpError::Other("คำตอบ HTTP ผิดรูปแบบ".into()));
            }
            let Some((name, value)) = line.split_once(':') else {
                return Err(HttpError::Other("คำตอบ HTTP ผิดรูปแบบ".into()));
            };
            let name = name.trim();
            if name.is_empty() || name.bytes().any(|b| b.is_ascii_whitespace()) {
                return Err(HttpError::Other("คำตอบ HTTP ผิดรูปแบบ".into()));
            }
            headers.push((name.to_owned(), value.trim().to_owned()));
        }
    }

    fn exact(&mut self, length: usize) -> Result<Vec<u8>, HttpError> {
        if length > MAX_BODY {
            return Err(HttpError::Other("คำตอบ HTTP ใหญ่เกินไป".into()));
        }
        while self.buf.len() - self.pos < length {
            if !self.fill()? {
                return Err(HttpError::Other("ได้รับคำตอบไม่ครบ".into()));
            }
        }
        let body = self.buf[self.pos..self.pos + length].to_vec();
        self.pos += length;
        self.compact();
        Ok(body)
    }

    fn chunked(&mut self) -> Result<Vec<u8>, HttpError> {
        let mut body = Vec::new();
        let raw_start = self.total_read.saturating_sub(self.buf.len() - self.pos);
        loop {
            if self.total_read.saturating_sub(raw_start) > MAX_RAW_CHUNKED {
                return Err(HttpError::Other("คำตอบ HTTP ใหญ่เกินไป".into()));
            }
            let line = self.line()?;
            let size_text = line.split(';').next().unwrap_or("").trim();
            if size_text.is_empty() || !size_text.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(HttpError::Other("คำตอบ HTTP ผิดรูปแบบ".into()));
            }
            let size =
                usize::from_str_radix(size_text, 16).map_err(|_| HttpError::Other("คำตอบ HTTP ใหญ่เกินไป".into()))?;
            if size == 0 {
                return Ok(body);
            }
            if size > MAX_BODY || size > MAX_BODY - body.len() {
                return Err(HttpError::Other("คำตอบ HTTP ใหญ่เกินไป".into()));
            }
            body.extend(self.exact(size)?);
            if self.total_read.saturating_sub(raw_start) > MAX_RAW_CHUNKED {
                return Err(HttpError::Other("คำตอบ HTTP ใหญ่เกินไป".into()));
            }
            if !self.line()?.is_empty() {
                return Err(HttpError::Other("คำตอบ HTTP ผิดรูปแบบ".into()));
            }
            self.compact();
        }
    }

    fn rest(&mut self) -> Result<Vec<u8>, HttpError> {
        while self.fill()? {
            if self.buf.len() - self.pos > MAX_BODY {
                return Err(HttpError::Other("คำตอบ HTTP ใหญ่เกินไป".into()));
            }
        }
        Ok(self.buf.split_off(self.pos))
    }
}

/// application/x-www-form-urlencoded, with the same escaping as Python's urlencode.
pub fn form_encode(fields: &[(&str, &str)]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let push_escaped = |out: &mut String, text: &str| {
        for b in text.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => out.push(b as char),
                b' ' => out.push('+'),
                _ => {
                    out.push('%');
                    out.push(HEX[(b >> 4) as usize] as char);
                    out.push(HEX[(b & 0x0f) as usize] as char);
                }
            }
        }
    };
    let mut out = String::new();
    for (i, (k, v)) in fields.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        push_escaped(&mut out, k);
        out.push('=');
        push_escaped(&mut out, v);
    }
    out
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    fn read_with(method: &str, raw: &[u8]) -> Result<Response, HttpError> {
        let timeout = Duration::from_secs(5);
        exchange(&mut Fake(raw.to_vec()), method, b"", Instant::now() + timeout, timeout)
    }

    #[test]
    fn urls() {
        let url = Url::parse("http://192.168.1.1:8080/a/b.xml?x=1#f").unwrap();
        assert_eq!(
            (url.https, url.host.as_str(), url.port, url.path.as_str()),
            (false, "192.168.1.1", 8080, "/a/b.xml?x=1")
        );
        assert_eq!(url.join("/ctl"), "http://192.168.1.1:8080/ctl");
        assert_eq!(url.join("ctl"), "http://192.168.1.1:8080/a/ctl");
        assert_eq!(url.join("?y=2"), "http://192.168.1.1:8080/a/b.xml?y=2");
        assert_eq!(url.join("http://x/y"), "http://x/y");
        assert_eq!(url.join("HTTPS://X/Y"), "HTTPS://X/Y");
        assert_eq!(Url::parse("https://1.1.1.1").unwrap().path, "/");
        assert_eq!(Url::parse("http://[fe80::1]/").unwrap().authority(), "[fe80::1]");
        assert_eq!(Url::parse("http://[fe80::1]:8080/").unwrap().port, 8080);
        for bad in [
            "ftp://x/",
            "x",
            "http://",
            "http://a b/",
            "http://a/\r\nX: y",
            "http://u:p@h/",
            "http://h:99999/",
            "http://fe80::1/",
            "http://[192.168.1.1]/",
            "http://[fe80::1/",
            "http://[[fe80::1]]/",
            "http://h:+80/",
            "http://h:0/",
            "http://h\\@evil/",
        ] {
            assert_eq!(Url::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn answers() {
        assert_eq!(read_with("GET", b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nabcdef").unwrap().body, b"abc");
        assert_eq!(read_with("GET", b"HTTP/1.0 200 OK\n\n\xef\xbb\xbfhi").unwrap().text(), "hi");
        assert_eq!(
            read_with("HEAD", b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n").unwrap().body,
            Vec::<u8>::new()
        );
        assert_eq!(
            read_with("GET", b"HTTP/1.1 100 C\r\n\r\nHTTP/1.1 403 F\r\nContent-Length: 0\r\n\r\n").unwrap().status,
            403
        );
        assert_eq!(read_with("GET", b"HTTP/1.1 101 Switching\r\n\r\n").unwrap().status, 101);
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2;x\r\nde\r\n0\r\n\r\n";
        assert_eq!(read_with("GET", chunked).unwrap().body, b"abcde");
        let many_chunks =
            format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{}0\r\n\r\n", "1\r\na\r\n".repeat(2000));
        assert_eq!(read_with("GET", many_chunks.as_bytes()).unwrap().body.len(), 2000);
        assert_eq!(read_with("GET", b"").unwrap_err(), HttpError::Dropped);
        assert!(matches!(read_with("GET", b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n"), Err(HttpError::Other(_))));
        assert!(matches!(
            read_with("GET", b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc"),
            Err(HttpError::Other(_))
        ));
        assert!(matches!(
            read_with("GET", b"HTTP/1.1 200 OK\r\nContent-Length: abc\r\n\r\nx"),
            Err(HttpError::Other(_))
        ));
        assert!(matches!(
            read_with("GET", b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nContent-Length: 4\r\n\r\nabcd"),
            Err(HttpError::Other(_))
        ));
        assert!(matches!(
            read_with("GET", b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked, gzip\r\n\r\n0\r\n\r\n"),
            Err(HttpError::Other(_))
        ));
        assert_eq!(read_with("GET", b"HTTP/1.1 200 OK\r\nTransfer-Encoding: unchunked\r\n\r\nhi").unwrap().body, b"hi");
        assert!(matches!(
            read_with("GET", b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\naXX0\r\n\r\n"),
            Err(HttpError::Other(_))
        ));
        assert!(matches!(
            read_with("GET", b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na"),
            Err(HttpError::Other(_))
        ));
        assert!(matches!(read_with("GET", b"HTTP/1.1 99 OK\r\n\r\n"), Err(HttpError::Other(_))));
        assert!(matches!(read_with("GET", b"HTTP/1.1 200 OK\r\nbadheader\r\n\r\n"), Err(HttpError::Other(_))));
        assert!(matches!(read_with("GET", b"garbage\r\n\r\n"), Err(HttpError::Other(_))));
        let too_many_interim = "HTTP/1.1 100 C\r\n\r\n".repeat(MAX_INTERIM + 1) + "HTTP/1.1 200 OK\r\n\r\n";
        assert!(matches!(read_with("GET", too_many_interim.as_bytes()), Err(HttpError::Other(_))));
        let too_many_headers = format!("HTTP/1.1 200 OK\r\n{}\r\n", "X-A: 1\r\n".repeat(MAX_HEADERS + 1));
        assert!(matches!(read_with("GET", too_many_headers.as_bytes()), Err(HttpError::Other(_))));
    }

    #[test]
    fn request_validation() {
        let bad_method = send(&Request {
            method: "GET\r\nX: 1",
            url: "http://127.0.0.1:1/",
            headers: &[],
            body: b"",
            timeout: Duration::from_secs(1),
        });
        assert!(matches!(bad_method, Err(HttpError::Other(_))));
        let bad_header = send(&Request {
            method: "GET",
            url: "http://127.0.0.1:1/",
            headers: &[("X-Bad\r\nEvil", "1")],
            body: b"",
            timeout: Duration::from_secs(1),
        });
        assert!(matches!(bad_header, Err(HttpError::Other(_))));
    }

    #[test]
    fn loopback_send_and_redirect_header_stripping() {
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        let target_addr = target.local_addr().unwrap();
        let target_thread = thread::spawn(move || {
            let (mut stream, _) = target.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap();
            let raw = String::from_utf8_lossy(&buf[..n]).into_owned();
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
            raw
        });

        let redirector = TcpListener::bind("127.0.0.1:0").unwrap();
        let redir_addr = redirector.local_addr().unwrap();
        let redir_thread = thread::spawn(move || {
            let (mut stream, _) = redirector.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap();
            let raw = String::from_utf8_lossy(&buf[..n]).into_owned();
            let resp =
                format!("HTTP/1.1 302 Found\r\nLocation: http://{target_addr}/final\r\nContent-Length: 0\r\n\r\n");
            let _ = stream.write_all(resp.as_bytes());
            raw
        });

        let url = format!("http://{redir_addr}/start");
        let resp = fetch(&Request {
            method: "GET",
            url: &url,
            headers: &[
                ("Host", "spoof.example"),
                ("User-Agent", "CleanChangeIP/2.0"),
                ("Authorization", "Basic secret"),
                ("Cookie", "sid=secret"),
                ("Check", "sig"),
            ],
            body: b"",
            timeout: Duration::from_secs(2),
        })
        .unwrap();
        assert_eq!(resp.body, b"ok");
        let first_req = redir_thread.join().unwrap();
        let second_req = target_thread.join().unwrap();
        assert_eq!(first_req.to_ascii_lowercase().matches("\nhost:").count(), 1);
        assert!(first_req.contains("Authorization: Basic secret"));
        assert!(second_req.contains("User-Agent: CleanChangeIP/2.0"));
        assert!(!second_req.to_ascii_lowercase().contains("authorization:"));
        assert!(!second_req.to_ascii_lowercase().contains("cookie:"));
        assert!(!second_req.to_ascii_lowercase().contains("check:"));
    }

    #[test]
    fn loopback_read_deadline_caps_trickle() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n");
            thread::sleep(Duration::from_millis(600));
        });
        let started = Instant::now();
        let url = format!("http://{addr}/slow");
        let err =
            send(&Request { method: "GET", url: &url, headers: &[], body: b"", timeout: Duration::from_millis(80) })
                .unwrap_err();
        let elapsed = started.elapsed();
        assert_eq!(err, HttpError::Timeout);
        assert!(elapsed < Duration::from_millis(450), "elapsed={elapsed:?}");
        let _ = handle.join();
    }

    #[test]
    fn form_escaping() {
        assert_eq!(
            form_encode(&[("x.X_HW_Token", "a b"), ("p", "cA==+/ö")]),
            "x.X_HW_Token=a+b&p=cA%3D%3D%2B%2F%C3%B6"
        );
    }

    struct Fake(Vec<u8>);
    impl Read for Fake {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            let n = out.len().min(self.0.len()).min(7);
            out[..n].copy_from_slice(&self.0[..n]);
            self.0.drain(..n);
            Ok(n)
        }
    }
    impl Write for Fake {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            Ok(data.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl TimeoutStream for Fake {}
}
