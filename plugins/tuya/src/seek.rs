//! Address discovery shares socket ownership with the device actors.
use crate::device::Address;
use crate::orders::Endpoints;
use crate::protocol::{Codec, Frame, Version, cmd};
use serde_json::json;
use std::collections::HashSet;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpStream, tcp::OwnedReadHalf};
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::timeout;
const PORT: u16 = 6668;
const KNOCK: Duration = Duration::from_millis(800);
const ATTEMPT: Duration = Duration::from_secs(3);
const AGAIN: Duration = Duration::from_secs(15 * 60);
const KNOCKS_AT_ONCE: usize = 64;
const QUESTIONS_AT_ONCE: usize = 16;
#[derive(Clone)]
pub struct Wanted {
    pub id: String,
    pub name: String,
    pub key: [u8; 16],
    pub address: Arc<watch::Sender<Address>>,
}
impl std::fmt::Debug for Wanted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wanted")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}
#[must_use]
pub fn neighbours(ip: Ipv4Addr) -> Vec<Ipv4Addr> {
    let [a, b, c, _] = ip.octets();
    (1..=254).map(|d| Ipv4Addr::new(a, b, c, d)).collect()
}
async fn stopped(stop: &mut watch::Receiver<bool>) {
    while !*stop.borrow() {
        if stop.changed().await.is_err() {
            break;
        }
    }
}
pub async fn seek(
    network: Vec<Ipv4Addr>,
    wanted: Vec<Wanted>,
    taken: HashSet<Ipv4Addr>,
    endpoints: Arc<Endpoints>,
    mut stop: watch::Receiver<bool>,
) {
    let mut tried = HashSet::new();
    loop {
        if *stop.borrow() {
            return;
        }
        let missing: Vec<_> = wanted
            .iter()
            .filter(|w| w.address.borrow().endpoint.is_none())
            .cloned()
            .collect();
        let mut busy = taken.clone();
        busy.extend(wanted.iter().filter_map(|w| {
            w.address
                .borrow()
                .endpoint
                .as_ref()
                .and_then(|(ip, _)| ip.parse::<Ipv4Addr>().ok())
        }));
        if !missing.is_empty() {
            round(&network, &missing, &busy, &mut tried, &endpoints, &stop).await;
        }
        tokio::select! {()=stopped(&mut stop)=>return,()=tokio::time::sleep(AGAIN)=>{}}
    }
}
async fn listeners(
    network: &[Ipv4Addr],
    busy: &HashSet<Ipv4Addr>,
    endpoints: &Arc<Endpoints>,
    stop: &watch::Receiver<bool>,
) -> Vec<Ipv4Addr> {
    let mut tasks = JoinSet::new();
    let mut queue = network.iter().filter(|ip| !busy.contains(ip)).copied();
    let mut open = Vec::new();
    let mut stopping = stop.clone();
    loop {
        while tasks.len() < KNOCKS_AT_ONCE {
            let Some(ip) = queue.next() else {
                break;
            };
            let endpoints = Arc::clone(endpoints);
            let mut stop = stop.clone();
            tasks.spawn(async move {
                let attempt=async{let(lease,mut cancel)=endpoints.probe((ip,PORT).into()).await?;
                    let connected=tokio::select!{stream=TcpStream::connect((ip,PORT))=>stream.ok(),_=cancel.changed()=>None};
                    let accepted=connected.is_some();drop(connected);drop(lease);accepted.then_some(ip)};
                tokio::select!{value=timeout(KNOCK,attempt)=>value.ok().flatten(),()=stopped(&mut stop)=>None}
            });
        }
        if tasks.is_empty() {
            break;
        }
        tokio::select! {
            result=tasks.join_next()=>{if let Some(Ok(Some(ip)))=result{open.push(ip);}},
            ()=stopped(&mut stopping)=>{tasks.abort_all();while tasks.join_next().await.is_some(){}return open;}
        }
    }
    open.sort_unstable();
    open
}
async fn round(
    network: &[Ipv4Addr],
    missing: &[Wanted],
    busy: &HashSet<Ipv4Addr>,
    tried: &mut HashSet<(Ipv4Addr, String)>,
    endpoints: &Arc<Endpoints>,
    stop: &watch::Receiver<bool>,
) {
    let listening = listeners(network, busy, endpoints, stop).await;
    if *stop.borrow() {
        return;
    }
    let mut queue = listening.into_iter();
    let mut questions = JoinSet::new();
    let mut stopping = stop.clone();
    let mut claimed = HashSet::new();
    loop {
        while questions.len() < QUESTIONS_AT_ONCE {
            let Some(ip) = queue.next() else {
                break;
            };
            let candidates: Vec<_> = missing
                .iter()
                .filter(|w| {
                    w.address.borrow().endpoint.is_none() && !tried.contains(&(ip, w.id.clone()))
                })
                .cloned()
                .collect();
            let endpoints = Arc::clone(endpoints);
            let stop = stop.clone();
            questions.spawn(question(ip, candidates, endpoints, stop));
        }
        if questions.is_empty() {
            break;
        }
        tokio::select! {
            result=questions.join_next()=>if let Some(Ok((ip,asked,matched)))=result{
                for id in asked{tried.insert((ip,id));}
                if let Some((w,version))=matched && claimed.insert(w.id.clone()){
                    tracing::info!(device=w.name, %ip, ?version, "tuya device found by its key");
                    w.address.send_if_modified(|current|if current.endpoint.is_none(){current.set(Some((ip.to_string(),version)))}else{false});
                }
            },
            ()=stopped(&mut stopping)=>{questions.abort_all();while questions.join_next().await.is_some(){}return;}
        }
    }
}
async fn question(
    ip: Ipv4Addr,
    candidates: Vec<Wanted>,
    endpoints: Arc<Endpoints>,
    stop: watch::Receiver<bool>,
) -> (Ipv4Addr, Vec<String>, Option<(Wanted, Version)>) {
    let mut asked = Vec::new();
    for w in candidates {
        if w.address.borrow().endpoint.is_some() || *stop.borrow() {
            break;
        }
        for version in [Version::V33, Version::V34, Version::V35] {
            let probe = Probe {
                endpoints: Arc::clone(&endpoints),
                address: Some(w.address.subscribe()),
                stop: Some(stop.clone()),
                #[cfg(test)]
                wire: None,
            };
            match inspect((ip, PORT).into(), &w.id, w.key, version, &probe).await {
                ProbeResult::Match => return (ip, asked, Some((w, version))),
                ProbeResult::Cancelled => return (ip, asked, None),
                ProbeResult::No => {}
            }
        }
        asked.push(w.id);
    }
    (ip, asked, None)
}
#[derive(Default)]
struct Probe {
    endpoints: Arc<Endpoints>,
    address: Option<watch::Receiver<Address>>,
    stop: Option<watch::Receiver<bool>>,
    #[cfg(test)]
    wire: Option<Arc<crate::order_tests::Node>>,
}
impl Probe {
    #[cfg(test)]
    fn endpoint(&self, at: SocketAddr) -> Option<SocketAddr> {
        #[cfg(test)]
        {
            if let Some(wire) = &self.wire {
                return Some(wire.at);
            }
            if !at.ip().is_loopback() || at.port() == PORT {
                return None;
            }
        }
        Some(at)
    }
    fn current(&self) -> bool {
        self.address
            .as_ref()
            .is_none_or(|a| a.borrow().endpoint.is_none())
            && self.stop.as_ref().is_none_or(|s| !*s.borrow())
    }
    async fn changed(&self) {
        let address = async {
            if let Some(mut address) = self.address.clone() {
                loop {
                    if address.borrow().endpoint.is_some() || address.changed().await.is_err() {
                        return;
                    }
                }
            }
            std::future::pending::<()>().await;
        };
        let stop = async {
            if let Some(mut stop) = self.stop.clone() {
                stopped(&mut stop).await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        tokio::select! {()=address=>{},()=stop=>{}}
    }
}
enum ProbeResult {
    Match,
    No,
    Cancelled,
}
async fn inspect(
    at: SocketAddr,
    id: &str,
    key: [u8; 16],
    version: Version,
    probe: &Probe,
) -> ProbeResult {
    #[cfg(test)]
    let Some(at) = probe.endpoint(at) else {
        return ProbeResult::No;
    };
    if !probe.current() {
        return ProbeResult::Cancelled;
    }
    let acquired = tokio::select! {lease=probe.endpoints.probe(at)=>lease,()=probe.changed()=>return ProbeResult::Cancelled};
    let Some((lease, mut cancelled)) = acquired else {
        return ProbeResult::Cancelled;
    };
    if !probe.current() {
        return ProbeResult::Cancelled;
    }
    let attempt = async {
        let stream = TcpStream::connect(at).await.ok()?;
        #[cfg(test)]
        if let Some(wire) = &probe.wire {
            wire.probe_connected.add_permits(1);
        }
        #[cfg(test)]
        let _socket_lifetime = probe.wire.as_ref().map(crate::order_tests::Node::socket);
        let (mut reader, mut writer) = stream.into_split();
        let mut codec = Codec::new(version, key);
        let mut buffer = Vec::with_capacity(512);
        if version.negotiates() {
            let (start, local) = codec.session_start();
            #[cfg(test)]
            if let Some(wire) = &probe.wire {
                wire.handshake_local(local);
            }
            writer.write_all(&start).await.ok()?;
            let answer = next_frame(&codec, &mut reader, &mut buffer).await?;
            return Some(codec.session_finish(local, &answer).is_ok());
        }
        let t = (moli_core::now_ms() / 1000).to_string();
        writer
            .write_all(
                &codec.encode(
                    cmd::DP_QUERY,
                    json!({"gwId":id,"devId":id,"uid":id,"t":t})
                        .to_string()
                        .as_bytes(),
                ),
            )
            .await
            .ok()?;
        loop {
            let frame = next_frame(&codec, &mut reader, &mut buffer).await?;
            match codec.open_json(&frame.payload) {
                Ok(Some(json)) => return Some(json.get("dps").is_some()),
                Ok(None) => {}
                Err(_) => return Some(false),
            }
        }
    };
    let answer = tokio::select! {answer=timeout(ATTEMPT,attempt)=>if answer.ok().flatten()==Some(true){ProbeResult::Match}else{ProbeResult::No},_=cancelled.changed()=>ProbeResult::Cancelled,()=probe.changed()=>ProbeResult::Cancelled};
    drop(lease);
    answer
}
async fn next_frame(
    codec: &Codec,
    reader: &mut OwnedReadHalf,
    buffer: &mut Vec<u8>,
) -> Option<Frame> {
    loop {
        if let Some(frame) = codec.decode(buffer).ok()? {
            return Some(frame);
        }
        let mut chunk = [0; 1024];
        let n = reader.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..n]);
    }
}
#[cfg(test)]
async fn identify(at: SocketAddr, id: &str, key: [u8; 16], version: Version) -> bool {
    matches!(
        inspect(at, id, key, version, &Probe::default()).await,
        ProbeResult::Match
    )
}
#[cfg(test)]
pub(super) async fn probe_fixture(
    at: SocketAddr,
    id: &str,
    key: [u8; 16],
    version: Version,
    wire: Arc<crate::order_tests::Node>,
) -> bool {
    let endpoints = wire.endpoints();
    let probe = Probe {
        endpoints,
        address: None,
        stop: None,
        wire: Some(wire),
    };
    matches!(
        inspect(at, id, key, version, &probe).await,
        ProbeResult::Match
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn the_home_network_is_a_slash_24() {
        let n = neighbours(Ipv4Addr::new(192, 168, 0, 17));
        assert_eq!(n.len(), 254);
        assert_eq!(n[0], Ipv4Addr::new(192, 168, 0, 1));
        assert_eq!(n[253], Ipv4Addr::new(192, 168, 0, 254));
    }

    /// A fake 3.3 device on loopback: answers a DP query with its status,
    /// encrypted with its own key (as a real one does).
    async fn fake_device(key: [u8; 16]) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    return;
                };
                let mut chunk = [0u8; 1024];
                let _ = stream.read(&mut chunk).await;
                let mut codec = Codec::new(Version::V33, key);
                let mut reply =
                    codec.encode(cmd::DP_QUERY, br#"{"devId":"bf01","dps":{"1":true}}"#);
                // A device's answer carries a return code after the header.
                reply.splice(16..16, [0, 0, 0, 0]);
                let total = reply.len();
                let len = u32::try_from(total - 16).unwrap().to_be_bytes();
                reply[12..16].copy_from_slice(&len);
                let crc = crc32fast::hash(&reply[..total - 8]).to_be_bytes();
                reply[total - 8..total - 4].copy_from_slice(&crc);
                let _ = stream.write_all(&reply).await;
            }
        });
        port
    }

    #[tokio::test]
    async fn only_the_right_key_identifies_a_device() {
        let key = *b"0123456789abcdef";
        let port = fake_device(key).await;
        let at: SocketAddr = ([127, 0, 0, 1], port).into();
        assert!(
            identify(at, "bf01", key, Version::V33).await,
            "its own key opens it"
        );
        assert!(
            !identify(at, "bf01", *b"fedcba9876543210", Version::V33).await,
            "another key does not"
        );
        // A 3.4 handshake to a device that does not speak it: no answer.
        assert!(!identify(at, "bf01", key, Version::V34).await);
    }
}
