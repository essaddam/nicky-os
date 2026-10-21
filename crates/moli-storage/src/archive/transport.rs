use super::ArchiveError;
use bytes::Bytes;
use http::{HeaderValue, Method, Request, StatusCode, Uri};
use http_body_util::Full;
use moli_net::{WebLimits, WebUrl};
use std::net::IpAddr;
use std::time::Duration;

#[derive(Debug)]
pub(super) struct Endpoint {
    url: WebUrl,
    authority: String,
}
fn private(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback(),
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_loopback(),
    }
}
impl Endpoint {
    pub fn new(value: &str) -> Result<Self, ArchiveError> {
        if value.len() > 2048 || value.contains('#') {
            return Err(ArchiveError::Configuration);
        }
        let uri: Uri = value.parse().map_err(|_| ArchiveError::Configuration)?;
        let tls = match uri.scheme_str() {
            Some("https") => true,
            Some("http") => false,
            _ => return Err(ArchiveError::Configuration),
        };
        let authority = uri.authority().ok_or(ArchiveError::Configuration)?;
        if authority.as_str().contains('@') || uri.query().is_some() {
            return Err(ArchiveError::Configuration);
        }
        let suffix = authority
            .as_str()
            .strip_prefix(authority.host())
            .ok_or(ArchiveError::Configuration)?;
        let port = if suffix.is_empty() {
            if tls { 443 } else { 80 }
        } else {
            suffix
                .strip_prefix(':')
                .and_then(|value| value.parse::<u16>().ok())
                .filter(|port| *port > 0)
                .ok_or(ArchiveError::Configuration)?
        };
        let host = authority
            .host()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_owned();
        if !tls && host.parse::<IpAddr>().is_ok_and(|ip| !private(ip)) {
            return Err(ArchiveError::Configuration);
        }
        Ok(Self {
            url: WebUrl {
                host,
                port,
                tls,
                path: uri.path().to_owned(),
            },
            authority: authority.to_string(),
        })
    }
    pub async fn request(
        &self,
        token: &HeaderValue,
        method: Method,
        suffix: &str,
        body: Vec<u8>,
    ) -> Result<(StatusCode, Bytes), ArchiveError> {
        let connect_by = tokio::time::Instant::now() + Duration::from_secs(5);
        let mut url = self.url.clone();
        if !url.tls {
            let addresses = tokio::time::timeout_at(
                connect_by,
                tokio::net::lookup_host((url.host.as_str(), url.port)),
            )
            .await
            .map_err(|_| ArchiveError::Transport)?
            .map_err(|_| ArchiveError::Transport)?
            .collect::<Vec<_>>();
            if addresses.is_empty() || addresses.iter().any(|address| !private(address.ip())) {
                return Err(ArchiveError::Configuration);
            }
            // Pin this connection to the checked address, preserving the declared Host.
            url.host = addresses[0].ip().to_string();
        }
        let path = format!("{}{}", url.path.trim_end_matches('/'), suffix);
        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header(http::header::HOST, &self.authority)
            .header(http::header::AUTHORIZATION, token.clone());
        if !body.is_empty() {
            builder = builder
                .header(http::header::CONTENT_ENCODING, "gzip")
                .header(http::header::CONTENT_TYPE, "application/x-ndjson");
        }
        let request = builder
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| ArchiveError::Configuration)?;
        let response = moli_net::web_bounded(
            &url,
            request,
            WebLimits {
                connect: connect_by.saturating_duration_since(tokio::time::Instant::now()),
                exchange: Duration::from_secs(30),
                max_body: 8 * 1024,
            },
        )
        .await
        .map_err(|_| ArchiveError::Transport)?;
        if response.0.is_redirection() {
            return Err(ArchiveError::Redirect);
        }
        Ok(response)
    }
}
