use std::sync::{Arc,Mutex};
use std::io::Read;
use tokio::io::{AsyncReadExt,AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use moli_storage::journal::ArchiveStatus;
#[derive(Clone)]
pub struct Remote {
 pub status:ArchiveStatus,
 pub gets:usize,
 pub posts:usize,
 pub lose:bool,
 pub conflict:bool,
 pub bodies:Vec<Vec<u8>>,
}
pub struct Server {pub url:String,pub state:Arc<Mutex<Remote>>, cancel:CancellationToken}
impl Drop for Server {fn drop(&mut self){self.cancel.cancel();}}
impl Server {
 pub async fn start()->Self{
  let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();let url=format!("http://{}",listener.local_addr().unwrap());
  let state=Arc::new(Mutex::new(Remote{status:ArchiveStatus{generation:1,durable_upto:0,published_upto:0},gets:0,posts:0,lose:false,conflict:false,bodies:Vec::new()}));let cancel=CancellationToken::new();let stopping=cancel.clone();let shared=state.clone();
  tokio::spawn(async move {loop {let accepted=tokio::select!{()=stopping.cancelled()=>break,accepted=listener.accept()=>accepted};let (mut tcp,_)=accepted.unwrap();let shared=shared.clone();
   tokio::spawn(async move {
    let mut bytes=Vec::new();let header_end=loop{let mut buf=[0;4096];let n=tcp.read(&mut buf).await.unwrap();if n==0{return;}bytes.extend_from_slice(&buf[..n]);assert!(bytes.len()<=1024*1024+16384);if let Some(at)=bytes.windows(4).position(|s|s==b"\r\n\r\n"){break at+4;}};
    let headers=std::str::from_utf8(&bytes[..header_end]).unwrap().to_owned();let length=headers.lines().find_map(|l|l.to_ascii_lowercase().strip_prefix("content-length:").map(|v|v.trim().parse::<usize>().unwrap())).unwrap_or(0);
    while bytes.len()<header_end+length {let mut buf=[0;4096];let n=tcp.read(&mut buf).await.unwrap();if n==0{return;}bytes.extend_from_slice(&buf[..n]);assert!(bytes.len()<=1024*1024+16384);}
    let authorization=headers.lines().find_map(|line|line.split_once(':').filter(|(name,_)|name.eq_ignore_ascii_case("authorization")).map(|(_,value)|value.trim())).unwrap();
    assert_eq!(authorization,format!("Bearer {}","x".repeat(32)));
    let (status,body,lose)={let mut remote=shared.lock().unwrap();if headers.starts_with("GET "){remote.gets+=1;(200,serde_json::to_vec(&remote.status).unwrap(),false)}else{
      remote.posts+=1;
      if remote.conflict {(409,serde_json::to_vec(&remote.status).unwrap(),false)}else{
       let mut raw=Vec::new();flate2::read::GzDecoder::new(&bytes[header_end..header_end+length]).take(8*1024*1024+1).read_to_end(&mut raw).unwrap();assert!(raw.len()<=8*1024*1024);
       let lines:Vec<serde_json::Value>=std::str::from_utf8(&raw).unwrap().lines().map(|s|serde_json::from_str(s).unwrap()).collect();assert!(!lines.is_empty());assert!(lines.len()<=5000);
       let first=lines[0]["seq"].as_i64().unwrap();assert_eq!(first,remote.status.durable_upto+1);remote.status.durable_upto=lines.last().unwrap()["seq"].as_i64().unwrap();remote.bodies.push(raw);
       let lose=std::mem::take(&mut remote.lose);(200,serde_json::to_vec(&remote.status).unwrap(),lose)
      }
    }};
    if lose {return;}
    let head=format!("HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len());tcp.write_all(head.as_bytes()).await.unwrap();tcp.write_all(&body).await.unwrap();tcp.shutdown().await.unwrap();
   });
  }});
  Self{url,state,cancel}
 }
}
