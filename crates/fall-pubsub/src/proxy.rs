//! Reaching the PubSub host through the proxy the environment names. HTTP requests also follow
//! the proxy in the Windows settings, but reqwest does not expose that lookup, so the websocket
//! cannot reuse it.

use fall_model::{FallError, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_socks::tcp::Socks5Stream;
use url::Url;

/// A proxy's answer to `CONNECT` is a short header; anything longer is not a proxy.
const MAX_CONNECT_RESPONSE: usize = 8 * 1024;
const SOCKS_DEFAULT_PORT: u16 = 1080;
/// Environment variables that name the proxy for a `wss` address. `ALL_PROXY` is among them
/// because curl and reqwest honour it.
const PROXY_VARIABLES: [&str; 4] = ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"];

/// A variable of this process's environment, for [`connect`].
pub fn process_env(key: &str) -> Option<String> {
    std::env::var(key).ok()
}

/// Opens a TCP stream to `host:port`: directly, through an HTTP proxy with `CONNECT`, or
/// through SOCKS5 (`socks5h` resolves the host at the proxy). The `HTTPS_PROXY` and `ALL_PROXY`
/// variables that `env` reads decide. A proxy that does not answer, or of a kind Fall does not
/// know, is an error and never a direct connection.
pub async fn connect(host: &str, port: u16, env: impl Fn(&str) -> Option<String>) -> Result<TcpStream> {
    match choose_proxy(host, env) {
        None => TcpStream::connect((host, port)).await.map_err(|err| transport(&err)),
        Some(proxy) => through(&proxy, host, port).await,
    }
}

/// The first variable of `PROXY_VARIABLES` that is set. `NO_PROXY` exempts a host. A value
/// that does not parse means no proxy, as in reqwest's system proxy for the HTTP side, so both
/// connections agree.
pub(crate) fn choose_proxy(host: &str, env: impl Fn(&str) -> Option<String>) -> Option<Url> {
    let no_proxy = env("NO_PROXY").or_else(|| env("no_proxy")).unwrap_or_default();
    if bypasses(&no_proxy, host) {
        return None;
    }
    PROXY_VARIABLES
        .iter()
        .filter_map(|key| env(key))
        .find(|value| !value.trim().is_empty())
        .and_then(|value| parse_proxy(&value))
}

/// A proxy URL with any `user:password@` replaced by `***@`, safe for logs and errors.
fn redact_proxy(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let authority_end = rest.find('/').unwrap_or(rest.len());
    match rest[..authority_end].rfind('@') {
        Some(at) => format!("{scheme}://***@{}", &rest[at + 1..]),
        None => url.to_owned(),
    }
}

/// A value without a scheme, such as `proxy:8080`, is read as `http://<value>`.
fn parse_proxy(text: &str) -> Option<Url> {
    let text = text.trim();
    let with_host = |url: Url| url.host_str().is_some().then_some(url);
    if text.contains("://") {
        return Url::parse(text).ok().and_then(with_host);
    }
    Url::parse(&format!("http://{text}")).ok().and_then(with_host)
}

/// `localhost` and loopback addresses are this computer, so they never go through a proxy.
fn bypasses(no_proxy: &str, host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
    if host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback()) {
        return true;
    }
    no_proxy.split(',').map(|entry| entry.trim().to_ascii_lowercase()).filter(|entry| !entry.is_empty()).any(|entry| {
        if entry == "*" {
            return true;
        }
        let entry = strip_port(&entry).trim_start_matches('.');
        host == entry || host.ends_with(&format!(".{entry}"))
    })
}

fn strip_port(entry: &str) -> &str {
    match entry.rsplit_once(':') {
        Some((name, port)) if !name.contains(':') && port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => entry,
    }
}

async fn through(proxy: &Url, host: &str, port: u16) -> Result<TcpStream> {
    match proxy.scheme() {
        "http" => http_connect(proxy, host, port).await,
        "socks5" => socks5(proxy, host, port, true).await,
        "socks5h" => socks5(proxy, host, port, false).await,
        // A TLS session to the proxy would wrap the stream, and the websocket needs a plain
        // TCP stream here. Sending the CONNECT in clear text instead would expose the proxy
        // password, so the connection is refused.
        "https" => Err(FallError::PubSub(format!(
            "the proxy {} uses https, which the live connection does not support; use an http or socks5 proxy",
            redact_proxy(proxy.as_str())
        ))),
        other => Err(FallError::PubSub(format!("the proxy scheme {other} is not supported"))),
    }
}

async fn http_connect(proxy: &Url, host: &str, port: u16) -> Result<TcpStream> {
    let (proxy_host, proxy_port) = proxy_address(proxy, 80)?;
    let mut stream = TcpStream::connect((proxy_host.as_str(), proxy_port)).await.map_err(|err| transport(&err))?;
    let target = authority(host, port);
    let mut request = format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n");
    if let Some(credentials) = credentials(proxy) {
        request.push_str(&format!("Proxy-Authorization: Basic {}\r\n", base64(credentials.as_bytes())));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await.map_err(|err| transport(&err))?;

    let status_line = read_response_head(&mut stream).await?;
    let status = status_line.split_whitespace().nth(1).unwrap_or_default();
    if status.len() == 3 && status.starts_with('2') {
        Ok(stream)
    } else {
        Err(FallError::PubSub(format!("the proxy refused the tunnel: {status_line}")))
    }
}

/// Reads byte by byte up to the blank line, so no byte of the tunnel is consumed.
async fn read_response_head(stream: &mut TcpStream) -> Result<String> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() >= MAX_CONNECT_RESPONSE {
            return Err(FallError::PubSub("the proxy sent an oversized answer to CONNECT".into()));
        }
        let byte = stream.read_u8().await.map_err(|err| transport(&err))?;
        head.push(byte);
    }
    let head = String::from_utf8_lossy(&head);
    // The status line reaches the UI as the disconnect reason, so it is cut and cleaned.
    Ok(head.lines().next().unwrap_or_default().trim().chars().filter(|c| !c.is_control()).take(120).collect())
}

async fn socks5(proxy: &Url, host: &str, port: u16, resolve_here: bool) -> Result<TcpStream> {
    let (proxy_host, proxy_port) = proxy_address(proxy, SOCKS_DEFAULT_PORT)?;
    let proxy_addr = (proxy_host.as_str(), proxy_port);
    let user = decode_component(proxy.username());
    let password = decode_component(proxy.password().unwrap_or_default());
    let socks_error = |err: tokio_socks::Error| FallError::PubSub(format!("the SOCKS5 proxy failed: {err}"));

    let stream = if resolve_here {
        let target = tokio::net::lookup_host((host, port))
            .await
            .map_err(|err| transport(&err))?
            .next()
            .ok_or_else(|| FallError::PubSub(format!("{host} did not resolve")))?;
        if user.is_empty() {
            Socks5Stream::connect(proxy_addr, target).await
        } else {
            Socks5Stream::connect_with_password(proxy_addr, target, &user, &password).await
        }
    } else if user.is_empty() {
        Socks5Stream::connect(proxy_addr, (host, port)).await
    } else {
        Socks5Stream::connect_with_password(proxy_addr, (host, port), &user, &password).await
    };
    Ok(stream.map_err(socks_error)?.into_inner())
}

fn proxy_address(proxy: &Url, default_port: u16) -> Result<(String, u16)> {
    let host = proxy
        .host_str()
        .ok_or_else(|| FallError::PubSub(format!("the proxy {} has no host", redact_proxy(proxy.as_str()))))?;
    let host = host.trim_start_matches('[').trim_end_matches(']').to_owned();
    Ok((host, proxy.port_or_known_default().unwrap_or(default_port)))
}

fn authority(host: &str, port: u16) -> String {
    if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") }
}

fn credentials(proxy: &Url) -> Option<String> {
    if proxy.username().is_empty() {
        return None;
    }
    let password = decode_component(proxy.password().unwrap_or_default());
    Some(format!("{}:{password}", decode_component(proxy.username())))
}

/// The URL keeps user and password percent-encoded; the proxy expects the raw text.
fn decode_component(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes.get(index + 1..index + 3).and_then(|pair| std::str::from_utf8(pair).ok());
        match (bytes[index], hex.and_then(|pair| u8::from_str_radix(pair, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                index += 3;
            }
            (byte, _) => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn base64(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let bytes = [chunk[0], chunk.get(1).copied().unwrap_or(0), chunk.get(2).copied().unwrap_or(0)];
        let group = u32::from(bytes[0]) << 16 | u32::from(bytes[1]) << 8 | u32::from(bytes[2]);
        for position in 0..4 {
            if position <= chunk.len() {
                let sextet = (group >> (18 - 6 * position)) & 0x3f;
                out.push(char::from(ALPHABET[sextet as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn transport(err: &std::io::Error) -> FallError {
    FallError::Transport(err.to_string())
}
