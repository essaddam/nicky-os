//! One-connection, bounded MQTT test relay. Never a replacement product broker.
use anyhow::{Result, ensure};
use bytes::BytesMut;
use moli_courtier::mqttbytes::{Error as DecodeError, v4::Packet};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Notify,
    task::{JoinHandle, JoinSet},
};
use tokio_util::sync::CancellationToken;
#[derive(Debug)]
pub struct Gates {
    pub entered: Notify,
    pub cancelled: Notify,
    pub released: Notify,
    pub replied: Notify,
    pub expires: Mutex<Option<u64>>,
    pub reply: Mutex<Option<serde_json::Value>>,
}
pub struct Relay {
    pub port: u16,
    pub gates: Arc<Gates>,
    stop: CancellationToken,
    task: JoinHandle<Result<()>>,
}
impl Relay {
    pub async fn start(upstream: u16) -> Result<Self> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let stop = CancellationToken::new();
        let child = stop.clone();
        let gates = Arc::new(Gates {
            entered: Notify::new(),
            cancelled: Notify::new(),
            released: Notify::new(),
            replied: Notify::new(),
            expires: Mutex::new(None),
            reply: Mutex::new(None),
        });
        let signals = gates.clone();
        let task = tokio::spawn(async move {
            let downstream = tokio::select! {() = child.cancelled()=>return Ok(()),accepted=listener.accept()=>accepted?.0};
            let upstream = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, upstream)).await?;
            let (host_read, host_write) = downstream.into_split();
            let (broker_read, broker_write) = upstream.into_split();
            let relay = child.child_token();
            let mut pumps = JoinSet::new();
            pumps.spawn(up(host_read, broker_write, signals.clone(), relay.clone()));
            pumps.spawn(down(broker_read, host_write, signals, relay.clone()));
            let first = pumps.join_next().await;
            relay.cancel();
            while pumps.join_next().await.is_some() {}
            match first {
                Some(Ok(result)) => result,
                Some(Err(error)) => Err(error.into()),
                None => Ok(()),
            }
        });
        Ok(Self {
            port,
            gates,
            stop,
            task,
        })
    }
    pub async fn stop(self) -> Result<()> {
        self.stop.cancel();
        self.gates.released.notify_one();
        self.task.await?
    }
}
async fn packet<R: AsyncRead + Unpin>(
    stream: &mut R,
    buffer: &mut BytesMut,
) -> Result<Option<Packet>> {
    loop {
        match Packet::read(buffer, 4096) {
            Ok(packet) => return Ok(Some(packet)),
            Err(DecodeError::InsufficientBytes(_)) => {}
            Err(error) => return Err(anyhow::anyhow!("relay framing: {error:?}")),
        }
        ensure!(buffer.len() < 4096, "relay buffer bound");
        let mut data = [0u8; 1024];
        let size = stream.read(&mut data).await?;
        if size == 0 {
            return Ok(None);
        }
        buffer.extend_from_slice(&data[..size]);
    }
}
async fn send<W: AsyncWrite + Unpin>(stream: &mut W, packet: Packet) -> Result<()> {
    let bytes = moli_courtier::tcp_encode(&packet)?;
    tokio::time::timeout(Duration::from_secs(2), stream.write_all(&bytes)).await??;
    Ok(())
}
async fn up<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    mut source: R,
    mut target: W,
    gates: Arc<Gates>,
    stop: CancellationToken,
) -> Result<()> {
    let mut bytes = BytesMut::new();
    loop {
        let Some(packet) = (tokio::select! {() = stop.cancelled()=>return Ok(()),packet=packet(&mut source,&mut bytes)=>packet?})
        else {
            return Ok(());
        };
        let disconnect = matches!(packet, Packet::Disconnect);
        if let Packet::Publish(publication) = &packet
            && publication.topic.starts_with("moli/v1/res/")
        {
            let value: serde_json::Value = serde_json::from_slice(&publication.payload)?;
            *gates.reply.lock().unwrap() = Some(value);
            gates.replied.notify_one();
        }
        send(&mut target, packet).await?;
        if disconnect {
            return Ok(());
        }
    }
}
async fn down<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    mut source: R,
    mut target: W,
    gates: Arc<Gates>,
    stop: CancellationToken,
) -> Result<()> {
    let mut bytes = BytesMut::new();
    let mut held = None;
    let mut identity = None;
    loop {
        tokio::select! {biased;
            ()=stop.cancelled()=>return Ok(()),
            ()=gates.released.notified(),if held.is_some()=>{send(&mut target,held.take().unwrap()).await?;},
            packet=packet(&mut source,&mut bytes)=>{
                let Some(packet)=packet? else{return Ok(())};
                if let Packet::Publish(publication)=&packet{
                    if publication.topic.starts_with("moli/v1/cmd/"){
                        ensure!(held.is_none(),"only one held transit command");let value:serde_json::Value=serde_json::from_slice(&publication.payload)?;identity=Some(value["id"].clone());*gates.expires.lock().unwrap()=value["expires_ms"].as_u64();held=Some(packet);gates.entered.notify_one();continue;
                    }
                    if publication.topic.starts_with("moli/v1/control/"){
                        let value:serde_json::Value=serde_json::from_slice(&publication.payload)?;let matches=value["kind"]=="cancel"&&identity.as_ref()==Some(&value["id"]);send(&mut target,packet).await?;if matches{gates.cancelled.notify_one();}continue;
                    }
                }
                send(&mut target,packet).await?;
            }
        }
    }
}

impl std::fmt::Debug for Relay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Relay").finish_non_exhaustive()
    }
}
