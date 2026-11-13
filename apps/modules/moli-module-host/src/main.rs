//! Synthetic broker/host roles. No Hub, StorageLease or encrypted store.
use anyhow::{Result, ensure};
use moli_modules::{ModuleLink, plan::Boot};
use tokio::{io::AsyncReadExt, net::TcpListener};
use tokio_util::sync::CancellationToken;
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut bytes = Vec::new();
    tokio::io::stdin()
        .take(65537)
        .read_to_end(&mut bytes)
        .await?;
    ensure!(bytes.len() <= 65536, "bootstrap bound");
    let boot: Boot = serde_json::from_slice(&bytes)?;
    let stop = CancellationToken::new();
    let cancel = stop.clone();
    #[cfg(unix)]
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    #[cfg(unix)]
    let mut interrupt = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
    let signal_stop = stop.clone();
    let signal = tokio::spawn(async move {
        #[cfg(unix)]
        tokio::select! {_ = terminate.recv()=>cancel.cancel(),_ = interrupt.recv()=>cancel.cancel(),() = signal_stop.cancelled()=>{}}
        #[cfg(not(unix))]
        tokio::select! {_ = tokio::signal::ctrl_c()=>cancel.cancel(),_ = signal_stop.cancelled()=>{}}
    });
    let result = async {
        match boot {
            Boot::Broker { port, peers } => {
                let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
                let bus = moli_courtier::MqttBus::start()?;
                println!("MOLI_V7_READY broker");
                let result =
                    moli_courtier::serve_tcp(listener, bus.clone(), peers, stop.clone()).await;
                let stopped = bus.stop();
                result.and(stopped)
            }
            Boot::Host {
                port,
                credentials,
                plan,
                language,
                services,
            } => {
                ensure!(
                    moli_i18n::set_language(&language),
                    "unsupported module language"
                );
                ensure!(
                    plan.modules.len() <= 32 && !plan.modules.is_empty(),
                    "host plan bound"
                );
                let role = moli_courtier::Role::Module {
                    ids: plan.modules.iter().map(|m| m.id.clone()).collect(),
                };
                let link = ModuleLink::remote(port, &credentials, role).await?;
                let modules = plan
                    .modules
                    .into_iter()
                    .map(|spec| {
                        let services = services.as_ref().map_or_else(
                            || Ok(moli_modules::services::Services::unavailable(&spec.id)),
                            |boot| moli_modules::services::Services::remote(&spec.id, boot),
                        )?;
                        moli_modules::fixtures::registry()?.create(
                            spec,
                            moli_modules::wire::nonce()?,
                            services,
                        )
                    })
                    .collect::<Result<Vec<_>>>()?;
                println!("MOLI_V7_READY host");
                moli_modules::host::run(link, modules, stop.clone()).await
            }
            Boot::Core { .. } => Err(anyhow::anyhow!("core role belongs to moli-os")),
        }
    }
    .await;
    stop.cancel();
    let _ = signal.await;
    result
}
