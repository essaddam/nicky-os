//! The HTTP emission boundary stays beside its live Hub capability.
use moli_modules::BoxFuture;
use moli_modules::services::Response;
use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};
pub(super) struct HttpRequest {
    pub url: String,
    pub method: String,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
    pub timeout_ms: u64,
    pub expires_ms: u64,
}
pub(super) type Allowed = Arc<dyn Fn() -> bool + Send + Sync>;
pub(super) trait HttpTransport: Send + Sync + 'static {
    fn send(&self, request: HttpRequest, allowed: Allowed) -> BoxFuture<'_, Response>;
}
pub(super) struct Network;
impl HttpTransport for Network {
    fn send(&self, input: HttpRequest, allowed: Allowed) -> BoxFuture<'_, Response> {
        Box::pin(async move {
            let Ok(url) = moli_net::WebUrl::parse(&input.url) else {
                return Response::Failed { after_send: false };
            };
            let mut request = http::Request::builder()
                .method(input.method.as_str())
                .uri(&url.path);
            for (key, value) in input.headers {
                request = request.header(key, value);
            }
            let Ok(request) =
                request.body(http_body_util::Full::new(bytes::Bytes::from(input.body)))
            else {
                return Response::Failed { after_send: false };
            };
            let remaining = input.expires_ms.saturating_sub(moli_core::now_ms());
            if remaining == 0 {
                return Response::Failed { after_send: false };
            }
            let limit = Duration::from_millis(input.timeout_ms.min(remaining));
            let deadline = Instant::now() + limit;
            match moli_net::web_once_guarded(
                &url.host,
                url.port,
                url.tls,
                request,
                limit,
                32768,
                || Instant::now() < deadline && allowed(),
            )
            .await
            {
                Ok((status, _, body)) => Response::Http {
                    status: status.as_u16(),
                    body: body.to_vec(),
                },
                Err(error) => Response::Failed {
                    after_send: error == moli_net::OnceError::AfterSend,
                },
            }
        })
    }
}
