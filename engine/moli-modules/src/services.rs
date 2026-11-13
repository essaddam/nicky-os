//! Private services: in-process calls or authenticated loopback RPC, never MQTT.
use crate::adapter::BoxFuture;
pub use crate::service_pool::{Progress, ServicePool, ServiceWorker};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::JoinSet,
};
use tokio_util::sync::CancellationToken;
const MAX_RPC: usize = 65536;
const LIMIT: Duration = Duration::from_secs(5);

/// Only passed through the private stdin bootstrap. Debug never reveals tokens.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceBoot {
    pub port: u16,
    pub tokens: BTreeMap<String, String>,
}
impl std::fmt::Debug for ServiceBoot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceBoot")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Secret {
        name: String,
    },
    StoreSecret {
        name: String,
        value: String,
    },
    ForgetSecret {
        name: String,
    },
    /// A single non-retried HTTP request. Response body is bounded to 32 KiB.
    Http {
        url: String,
        method: String,
        headers: BTreeMap<String, String>,
        #[serde(with = "payload")]
        body: Vec<u8>,
        timeout_ms: u64,
        expires_ms: u64,
        #[serde(default)]
        command: Option<String>,
    },
    Waiting {
        code: String,
    },
    Ready,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Response {
    Secret {
        value: Option<String>,
    },
    Ack,
    Busy,
    Http {
        status: u16,
        #[serde(with = "payload")]
        body: Vec<u8>,
    },
    /// The service exposes no upstream error text (it can contain credentials).
    Failed {
        after_send: bool,
    },
}
impl Request {
    fn valid(&self) -> bool {
        let shape = match self {
            Self::Secret { name } | Self::ForgetSecret { name } => moli_courtier::identifier(name),
            Self::StoreSecret { name, value } => {
                moli_courtier::identifier(name) && value.len() <= 4096
            }
            Self::Http {
                url,
                method,
                headers,
                body,
                timeout_ms,
                expires_ms,
                command,
            } => {
                command
                    .as_ref()
                    .is_none_or(|id| moli_courtier::identifier(id))
                    && url.len() <= 2048
                    && method.len() <= 16
                    && headers.len() <= 32
                    && headers
                        .iter()
                        .all(|(k, v)| k.len() <= 128 && v.len() <= 4096)
                    && body.len() <= 16384
                    && (1..=4000).contains(timeout_ms)
                    && *expires_ms > moli_core::now_ms()
                    && expires_ms.saturating_sub(moli_core::now_ms()) <= 5000
            }
            Self::Waiting { code } => moli_courtier::identifier(code),
            Self::Ready => true,
        };
        shape && serde_json::to_vec(self).is_ok_and(|bytes| bytes.len() <= MAX_RPC - 1024)
    }
}
/// Trusted host provider. `module` is bound by the private capability, never by MQTT.
pub trait Provider: Send + Sync + 'static {
    fn call<'a>(&'a self, module: &'a str, request: Request) -> BoxFuture<'a, Result<Response>>;
}
#[derive(Clone)]
pub struct Services {
    module: String,
    backend: Backend,
}
#[derive(Clone)]
enum Backend {
    Local(ServicePool),
    Remote(Arc<Remote>),
    Unavailable,
}

impl std::fmt::Debug for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Services")
            .field("module", &self.module)
            .finish_non_exhaustive()
    }
}
impl Services {
    pub fn local(module: &str, pool: ServicePool) -> Self {
        Self {
            module: module.to_owned(),
            backend: Backend::Local(pool),
        }
    }
    pub fn remote(module: &str, boot: &ServiceBoot) -> Result<Self> {
        let token = boot
            .tokens
            .get(module)
            .ok_or_else(|| anyhow::anyhow!("service capability absent"))?
            .clone();
        Ok(Self {
            module: module.to_owned(),
            backend: Backend::Remote(Arc::new(Remote {
                port: boot.port,
                token,
            })),
        })
    }
    pub fn unavailable(module: &str) -> Self {
        Self {
            module: module.to_owned(),
            backend: Backend::Unavailable,
        }
    }
    pub fn module(&self) -> &str {
        &self.module
    }
    pub async fn call(&self, request: Request) -> Result<Response> {
        ensure!(
            moli_courtier::identifier(&self.module) && request.valid(),
            "service request refused"
        );
        tokio::time::timeout(LIMIT, async {
            match &self.backend {
                Backend::Local(pool) => pool.call(&self.module, request).await,
                Backend::Remote(remote) => remote.call(&self.module, request).await,
                Backend::Unavailable => Ok(Response::Failed { after_send: false }),
            }
        })
        .await
        .map_err(|_| anyhow::anyhow!("service response timeout"))?
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    module: String,
    token: String,
    request: Request,
}
struct Remote {
    port: u16,
    token: String,
}
impl Provider for Remote {
    fn call<'a>(&'a self, module: &'a str, request: Request) -> BoxFuture<'a, Result<Response>> {
        Box::pin(async move {
            let mut stream = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, self.port)).await?;
            write(
                &mut stream,
                &Envelope {
                    module: module.to_owned(),
                    token: self.token.clone(),
                    request,
                },
            )
            .await?;
            read(&mut stream).await
        })
    }
}
async fn read<T: serde::de::DeserializeOwned>(stream: &mut TcpStream) -> Result<T> {
    let len = usize::try_from(stream.read_u32().await?)?;
    ensure!(len <= MAX_RPC, "service frame bound");
    let mut bytes = vec![0; len];
    stream.read_exact(&mut bytes).await?;
    Ok(serde_json::from_slice(&bytes)?)
}
async fn write(stream: &mut TcpStream, value: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(value)?;
    ensure!(bytes.len() <= MAX_RPC, "service frame bound");
    stream.write_u32(u32::try_from(bytes.len())?).await?;
    stream.write_all(&bytes).await?;
    Ok(())
}
/// One request per connection, at most 64 calls, each bounded to five seconds.
/// The core owns the listener and vault; children only receive their capabilities.
pub async fn serve(
    listener: TcpListener,
    boot: ServiceBoot,
    pool: ServicePool,
    stop: CancellationToken,
) -> Result<()> {
    ensure!(
        listener.local_addr()?.ip().is_loopback(),
        "services must be local"
    );
    let boot = Arc::new(boot);
    let mut tasks = JoinSet::new();
    loop {
        tokio::select! { biased;
            () = stop.cancelled() => break,
            _ = tasks.join_next(), if !tasks.is_empty() => {},
            accepted = listener.accept(), if tasks.len() < 128 => {
                let (mut stream, address) = accepted?;
                ensure!(address.ip().is_loopback(), "non-local service client");
                let boot = boot.clone(); let pool = pool.clone();
                tasks.spawn(async move {
                    let _ = tokio::time::timeout(LIMIT, async {
                        let envelope: Envelope = read(&mut stream).await?;
                        ensure!(boot.tokens.get(&envelope.module) == Some(&envelope.token) && envelope.request.valid(), "service capability refused");
                        let response = pool.call(&envelope.module, envelope.request).await.unwrap_or(Response::Failed { after_send: true });
                        write(&mut stream, &response).await
                    }).await;
                });
            }
        }
    }
    while tasks.join_next().await.is_some() {}
    Ok(())
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Request { <private> }")
    }
}
impl std::fmt::Debug for Response {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Response { <private> }")
    }
}

mod payload {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer, de::Error as _};
    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.len() > 32768usize.div_ceil(3) * 4 {
            return Err(D::Error::custom("service body bound"));
        }
        let bytes = STANDARD.decode(text).map_err(D::Error::custom)?;
        if bytes.len() > 32768 {
            return Err(D::Error::custom("service body bound"));
        }
        Ok(bytes)
    }
}
