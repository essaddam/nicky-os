use moli_storage::journal::ArchiveStatus;
use std::io::Read;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::{JoinHandle, JoinSet};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct Remote {
    pub status: ArchiveStatus,
    pub gets: usize,
    pub posts: usize,
    pub lose: bool,
    /// The next refusals, each a 503 with this code.
    pub refusals: Vec<&'static str>,
    pub conflict: bool,
    pub bodies: Vec<Vec<u8>>,
}
pub struct Server {
    pub url: String,
    pub state: Arc<Mutex<Remote>>,
    cancel: CancellationToken,
    task: JoinHandle<()>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.cancel.cancel();
        self.task.abort();
    }
}
impl Server {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(Remote {
            status: ArchiveStatus {
                generation: 1,
                durable_upto: 0,
                published_upto: 0,
            },
            gets: 0,
            posts: 0,
            lose: false,
            refusals: Vec::new(),
            conflict: false,
            bodies: Vec::new(),
        }));
        let cancel = CancellationToken::new();
        let task = tokio::spawn(listen(listener, state.clone(), cancel.clone()));
        Self {
            url,
            state,
            cancel,
            task,
        }
    }
}
async fn listen(listener: TcpListener, state: Arc<Mutex<Remote>>, cancel: CancellationToken) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            ()=cancel.cancelled()=>break,
            accepted=listener.accept()=>{
                let (tcp,_)=accepted.unwrap();
                connections.spawn(handle(tcp,state.clone()));
            }
            result=connections.join_next(),if !connections.is_empty()=>{result.unwrap().unwrap();}
        }
    }
}
async fn request(tcp: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut bytes = Vec::new();
    let header_end = loop {
        let mut buffer = [0; 4096];
        let n = tcp.read(&mut buffer).await.unwrap();
        if n == 0 {
            return None;
        }
        bytes.extend_from_slice(&buffer[..n]);
        assert!(bytes.len() <= 1024 * 1024 + 16384);
        if let Some(at) = bytes.windows(4).position(|value| value == b"\r\n\r\n") {
            break at + 4;
        }
    };
    let headers = std::str::from_utf8(&bytes[..header_end])
        .unwrap()
        .to_owned();
    let length = headers
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|value| value.trim().parse::<usize>().unwrap())
        })
        .unwrap_or(0);
    // Drain the declared request before replying: do not manufacture a TCP reset fixture.
    while bytes.len() < header_end + length {
        let mut buffer = [0; 4096];
        let n = tcp.read(&mut buffer).await.unwrap();
        if n == 0 {
            return None;
        }
        bytes.extend_from_slice(&buffer[..n]);
        assert!(bytes.len() <= 1024 * 1024 + 16384);
    }
    Some((headers, bytes[header_end..header_end + length].to_vec()))
}
fn receive(remote: &mut Remote, path: &str, compressed: &[u8]) -> (u16, Vec<u8>, bool) {
    remote.posts += 1;
    if remote.conflict {
        return (409, serde_json::to_vec(&remote.status).unwrap(), false);
    }
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(compressed)
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut raw)
        .unwrap();
    assert!(raw.len() <= 8 * 1024 * 1024);
    let lines: Vec<serde_json::Value> = std::str::from_utf8(&raw)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert!(!lines.is_empty());
    assert!(lines.len() <= 5000);
    let first = lines[0]["seq"].as_i64().unwrap();
    let last = lines.last().unwrap()["seq"].as_i64().unwrap();
    assert_eq!(first, remote.status.durable_upto + 1);
    assert!(path.ends_with(&format!("/batches/{first}-{last}")));
    for (offset, line) in lines.iter().enumerate() {
        assert_eq!(
            line["seq"].as_i64().unwrap(),
            first + i64::try_from(offset).unwrap()
        );
    }
    remote.status.durable_upto = last;
    remote.bodies.push(raw);
    let lose = std::mem::take(&mut remote.lose);
    (200, serde_json::to_vec(&remote.status).unwrap(), lose)
}
async fn handle(mut tcp: TcpStream, state: Arc<Mutex<Remote>>) {
    let Some((headers, compressed)) = request(&mut tcp).await else {
        return;
    };
    let authorization = headers
        .lines()
        .find_map(|line| {
            line.split_once(':')
                .filter(|(name, _)| name.eq_ignore_ascii_case("authorization"))
                .map(|(_, value)| value.trim())
        })
        .unwrap();
    assert_eq!(authorization, format!("Bearer {}", "x".repeat(32)));
    let mut fields = headers.lines().next().unwrap().split_whitespace();
    let method = fields.next().unwrap();
    let path = fields.next().unwrap();
    let installation = path
        .strip_prefix("/v1/installations/")
        .unwrap()
        .split('/')
        .next()
        .unwrap();
    assert_eq!(installation.len(), 32);
    assert!(installation.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let (status, body, lose) = {
        let mut remote = state.lock().unwrap();
        if let Some(code) = remote.refusals.pop() {
            let body = serde_json::json!({ "error": code, "message": "fixture" });
            (503, body.to_string().into_bytes(), false)
        } else if method == "GET" {
            assert!(path.ends_with("/status"));
            remote.gets += 1;
            (200, serde_json::to_vec(&remote.status).unwrap(), false)
        } else {
            assert_eq!(method, "POST");
            receive(&mut remote, path, &compressed)
        }
    };
    if lose {
        return;
    }
    let head = format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    tcp.write_all(head.as_bytes()).await.unwrap();
    tcp.write_all(&body).await.unwrap();
    tcp.shutdown().await.unwrap();
}
