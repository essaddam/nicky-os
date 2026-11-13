//! The existing strict HTTP reader frames responses; this only projects JSON.
#[path = "../../../../modules/api/moli-api/tests/support/http.rs"]
mod reader;
use anyhow::{Result, ensure};
use std::time::Duration;
use tokio::{io::AsyncWriteExt, net::TcpStream};
pub async fn request(
    port: u16,
    cookie: &str,
    method: &str,
    path: &str,
    body: &str,
) -> Result<(u16, String, serde_json::Value)> {
    let mut stream = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    stream.write_all(format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: {cookie}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await?;
    let duration = if method == "POST" && path == "/api/session" {
        Duration::from_secs(60)
    } else {
        Duration::from_secs(5)
    };
    let raw = reader::read_response_with_timeout(&mut stream, duration)
        .await
        .map_err(|error| anyhow::anyhow!("HTTP framing: {error:?}"))?;
    let marker = raw
        .windows(4)
        .position(|bytes| bytes == b"\r\n\r\n")
        .ok_or_else(|| anyhow::anyhow!("missing headers"))?;
    let head = String::from_utf8(raw[..marker].to_vec())?;
    let code = head
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("missing status"))?
        .parse()?;
    let mut body = &raw[marker + 4..];
    let mut decoded = Vec::new();
    if head
        .lines()
        .any(|line| line.eq_ignore_ascii_case("transfer-encoding: chunked"))
    {
        loop {
            let end = body
                .windows(2)
                .position(|bytes| bytes == b"\r\n")
                .ok_or_else(|| anyhow::anyhow!("chunk line"))?;
            let size = std::str::from_utf8(&body[..end])?
                .split(';')
                .next()
                .unwrap_or_default();
            let size = usize::from_str_radix(size, 16)?;
            body = &body[end + 2..];
            if size == 0 {
                break;
            }
            ensure!(
                body.len() >= size + 2 && decoded.len() + size <= 1024 * 1024,
                "chunk bound"
            );
            decoded.extend_from_slice(&body[..size]);
            body = &body[size + 2..];
        }
    } else {
        decoded.extend_from_slice(body);
    }
    let json = if decoded.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&decoded)?
    };
    Ok((code, head, json))
}
