//! Explicit connection and exchange limits for service clients.
use crate::WebUrl;
use anyhow::Context as _;
use http::{Request, StatusCode};
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::Bytes;
use std::time::Duration;
#[derive(Clone, Copy, Debug)]
pub struct WebLimits {
    pub connect: Duration,
    pub exchange: Duration,
    pub max_body: usize,
}
#[derive(Debug)]
pub struct ConnectTimeout;
impl std::fmt::Display for ConnectTimeout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HTTP connection timed out")
    }
}
impl std::error::Error for ConnectTimeout {}
pub async fn web_bounded(
    url: &WebUrl,
    request: Request<Full<Bytes>>,
    limits: WebLimits,
) -> anyhow::Result<(StatusCode, Bytes)> {
    let exchange = async {
        let response = crate::web_response_if(
            &url.host,
            url.port,
            url.tls,
            request,
            limits.exchange,
            None,
            Some(limits.connect),
        )
        .await?;
        let status = response.status();
        let body = Limited::new(response.into_body(), limits.max_body)
            .collect()
            .await
            .map_err(|error| anyhow::anyhow!("HTTP response: {error}"))?
            .to_bytes();
        anyhow::Ok((status, body))
    };
    tokio::time::timeout(limits.exchange, exchange)
        .await
        .context("HTTP exchange timed out")?
}
