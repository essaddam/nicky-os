//! MQTT4 loopback ingress; upstream TCP servers and retained sessions stay disabled.
use crate::generation::{Admission, Generation};
use crate::{MAX_PACKET, MqttBus, Role};
use anyhow::{Result, anyhow, ensure};
use bytes::BytesMut;
use rumqttc::mqttbytes::{
    Error as DecodeError, QoS,
    v4::{ConnAck, ConnectReturnCode, Packet, Publish, SubAck, SubscribeReasonCode},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    task::JoinSet,
};
use tokio_util::sync::CancellationToken;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credentials {
    pub client_id: String,
    pub token: String,
}
impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Peer {
    pub credentials: Credentials,
    pub role: Role,
    pub generation: String,
}
pub async fn read_packet(stream: &mut TcpStream, buffer: &mut BytesMut) -> Result<Packet> {
    loop {
        match Packet::read(buffer, MAX_PACKET) {
            Ok(packet) => return Ok(packet),
            Err(DecodeError::InsufficientBytes(_)) => {}
            Err(_) => return Err(anyhow!("invalid MQTT framing")),
        }
        ensure!(buffer.len() < MAX_PACKET, "MQTT buffer bound");
        let mut bytes = [0u8; 1024];
        let n = stream.read(&mut bytes).await?;
        ensure!(n != 0, "MQTT closed");
        buffer.extend_from_slice(&bytes[..n]);
        ensure!(buffer.len() <= MAX_PACKET + 1024, "MQTT buffer bound");
    }
}
pub fn encode(packet: &Packet) -> Result<Vec<u8>> {
    let mut bytes = BytesMut::new();
    packet.write(&mut bytes, MAX_PACKET)?;
    Ok(bytes.to_vec())
}
async fn write(stream: &mut TcpStream, packet: Packet) -> Result<()> {
    let bytes = encode(&packet)?;
    tokio::time::timeout(Duration::from_secs(1), stream.write_all(&bytes)).await??;
    Ok(())
}
async fn serve_peer(
    mut stream: TcpStream,
    bus: MqttBus,
    peers: Arc<Vec<Peer>>,
    active: Arc<std::sync::Mutex<BTreeSet<String>>>,
    stop: CancellationToken,
) -> Result<()> {
    let mut buffer = BytesMut::new();
    let Packet::Connect(connect) = tokio::time::timeout(
        Duration::from_secs(2),
        read_packet(&mut stream, &mut buffer),
    )
    .await??
    else {
        return Err(anyhow!("CONNECT required"));
    };
    ensure!(
        connect.clean_session && connect.last_will.is_none(),
        "persistent session/will refused"
    );
    let login = connect
        .login
        .ok_or_else(|| anyhow!("credentials required"))?;
    let peer = peers
        .iter()
        .find(|p| {
            p.credentials.client_id == connect.client_id
                && login.username == p.credentials.client_id
                && bool::from(
                    login
                        .password
                        .as_bytes()
                        .ct_eq(p.credentials.token.as_bytes()),
                )
        })
        .ok_or_else(|| anyhow!("peer refused"))?
        .clone();
    // Own one connection per capability. Never displace a live owner.
    {
        let mut live = active
            .lock()
            .map_err(|_| anyhow!("peer registry poisoned"))?;
        ensure!(
            live.insert(connect.client_id.clone()),
            "peer already active"
        );
    }
    let outcome=async {
        let mut link=bus.link(peer.role.clone())?;let publish=link.publisher();
        write(&mut stream,Packet::ConnAck(ConnAck::new(ConnectReturnCode::Success,false))).await?;
        let mut generations=BTreeMap::<String,Generation>::new();
        let result=async {
            loop {
                let deadline=generations.values().filter_map(Generation::deadline).min().map(tokio::time::Instant::from_std);
                tokio::select!{biased;
                ()=stop.cancelled()=>break,
                ()=tokio::time::sleep_until(deadline.unwrap_or_else(||tokio::time::Instant::now()+Duration::from_secs(3600))), if deadline.is_some()=>return Err(anyhow!("generation transition expired")),
                packet=read_packet(&mut stream,&mut buffer)=>match packet? {
                    Packet::Publish(p)=>{ensure!(!p.retain&&!p.dup&&p.qos==QoS::AtMostOnce,"retained/replayed/QoS packet refused");
                        if let Role::Module{ids}=&peer.role
                            && let Some(id)=p.topic.strip_prefix("moli/v1/in/") {
                                ensure!(ids.iter().any(|known|known==id),"foreign source");
                                let frame:serde_json::Value=serde_json::from_slice(&p.payload)?;
                                let generation=frame["generation"].as_str().ok_or_else(||anyhow!("generation missing"))?;
                                ensure!(crate::identifier(generation),"invalid generation");
                                let state=generations.entry(id.into()).or_insert_with(||Generation::new(generation));
                                match state.admit(id,&frame)? {
                                    Admission::Ignore=>continue,
                                    Admission::Forward=>{},
                                    Admission::ForwardThenClose=>{publish.publish_ready(&p.topic,&p.payload,&stop).await?;return Err(anyhow!("live frame during generation transition"));}
                                }
                            }
                        publish.publish_ready(&p.topic,&p.payload,&stop).await?;}
                    Packet::Subscribe(p)=>{
                        ensure!(p.filters.len()<=8,"subscription bound");
                        for filter in &p.filters {ensure!(filter.qos==QoS::AtMostOnce,"QoS refused");link.subscribe_ready(&filter.path).await?;}
                        write(&mut stream,Packet::SubAck(SubAck::new(p.pkid,vec![SubscribeReasonCode::Success(QoS::AtMostOnce);p.filters.len()]))).await?;
                    }
                    Packet::PingReq=>write(&mut stream,Packet::PingResp).await?,
                    Packet::Disconnect=>break,
                    _=>return Err(anyhow!("MQTT packet refused")),
                },
                frame=link.recv()=>{let frame=frame?;write(&mut stream,Packet::Publish(Publish::new(frame.topic,QoS::AtMostOnce,frame.body))).await?;}
            }}
            Ok(())
        }.await;
        if let Role::Module{ids}=&peer.role {
            for id in ids {if let Some(state)=generations.get(id){let generation=state.last_announced();let bytes=serde_json::to_vec(&serde_json::json!({"v":1,"kind":"lost","module":id,"generation":generation}))?;let _=publish.publish(&format!("moli/v1/in/{id}"),&bytes,false);}}
        }
        result
    }.await;
    active
        .lock()
        .map_err(|_| anyhow!("peer registry poisoned"))?
        .remove(&connect.client_id);
    outcome
}
pub async fn serve_tcp(
    listener: TcpListener,
    bus: MqttBus,
    peers: Vec<Peer>,
    stop: CancellationToken,
) -> Result<()> {
    ensure!(
        listener.local_addr()?.ip().is_loopback() && peers.len() <= 40,
        "loopback peer bound"
    );
    let mut names = BTreeSet::new();
    for peer in &peers {
        ensure!(
            crate::identifier(&peer.credentials.client_id)
                && peer.credentials.token.len() == 32
                && names.insert(peer.credentials.client_id.clone()),
            "invalid/duplicate peer"
        );
        if let Role::Module { ids } = &peer.role {
            ensure!(
                !ids.is_empty() && ids.len() <= 32 && ids.iter().all(|id| crate::identifier(id)),
                "peer scope bound"
            );
        }
    }
    let peers = Arc::new(peers);
    let active = Arc::new(std::sync::Mutex::new(BTreeSet::new()));
    let mut tasks = JoinSet::<Result<()>>::new();
    let mut failed = None;
    loop {
        tokio::select! {biased;
            ()=stop.cancelled()=>break,
            joined=tasks.join_next(),if !tasks.is_empty()=>{match joined {
                Some(Err(_))=>{failed=Some(anyhow!("owned peer task panicked"));stop.cancel();},
                Some(Ok(Err(error)))=>{let reason=if matches!(error.downcast_ref::<rumqttd::local::LinkError>(),Some(rumqttd::local::LinkError::BoundedIngress)){"backpressure"}else{"peer_error"};eprintln!("MOLI_V7_PEER_FAILURE {}",serde_json::json!({"reason":reason}));},
                _=>{},
            }},
            accepted=listener.accept()=>{let (stream,addr)=match accepted{Ok(peer)=>peer,Err(error)=>{failed=Some(anyhow!(error));stop.cancel();break;}};if !addr.ip().is_loopback()||tasks.len()>=40{drop(stream);continue;}
                tasks.spawn(serve_peer(stream,bus.clone(),peers.clone(),active.clone(),stop.clone()));}
        }
    }
    while tasks.join_next().await.is_some() {}
    if let Some(error) = failed {
        return Err(error);
    }
    Ok(())
}
