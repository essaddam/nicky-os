use anyhow::{Context as _, Result};
use moli_courtier::{Credentials, MqttBus, Peer, Role};
use moli_modules::{Mode, ModuleLink, wire::nonce};
use tokio_util::sync::CancellationToken;

pub struct Broker {
    task: Option<std::thread::JoinHandle<Result<()>>>,
    stop: CancellationToken,
}
impl Broker {
    pub fn collect(mut self) -> Result<()> {
        self.stop.cancel();
        if let Some(task) = self.task.take() {
            task.join()
                .map_err(|_| anyhow::anyhow!("broker thread panicked"))??;
        }
        Ok(())
    }
}

pub async fn links(
    bus: &MqttBus,
    ids: Vec<String>,
    mode: Mode,
) -> Result<(ModuleLink, ModuleLink, Broker)> {
    let role = Role::Module { ids };
    let stop = CancellationToken::new();
    if mode == Mode::Merged {
        return Ok((
            ModuleLink::Local(bus.link(Role::Hub)?),
            ModuleLink::Local(bus.link(role)?),
            Broker { task: None, stop },
        ));
    }
    let socket = std::net::TcpListener::bind("127.0.0.1:0")?;
    let port = socket.local_addr()?.port();
    socket.set_nonblocking(true)?;
    let hub = Credentials {
        client_id: "proof_hub".into(),
        token: nonce()?,
    };
    let native = Credentials {
        client_id: "proof_native".into(),
        token: nonce()?,
    };
    let peers = vec![
        Peer {
            credentials: hub.clone(),
            role: Role::Hub,
            generation: nonce()?,
        },
        Peer {
            credentials: native.clone(),
            role: role.clone(),
            generation: nonce()?,
        },
    ];
    let broker_bus = bus.clone();
    let broker_stop = stop.clone();
    let task = std::thread::Builder::new()
        .name("facade-proof-broker".into())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(async move {
                let listener = tokio::net::TcpListener::from_std(socket)?;
                moli_courtier::serve_tcp(listener, broker_bus, peers, broker_stop).await
            })
        })?;
    let connection = async {
        let input = ModuleLink::remote(port, &hub, Role::Hub)
            .await
            .context("Hub TCP link")?;
        let producer = ModuleLink::remote(port, &native, role)
            .await
            .context("facade TCP link")?;
        Ok::<_, anyhow::Error>((input, producer))
    }
    .await;
    match connection {
        Ok((input, producer)) => Ok((
            input,
            producer,
            Broker {
                task: Some(task),
                stop,
            },
        )),
        Err(error) => {
            stop.cancel();
            let _ = task.join();
            Err(error)
        }
    }
}
