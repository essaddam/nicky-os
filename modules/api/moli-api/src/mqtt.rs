//! Narrow synthetic MQTT/WS surface. Principal and revocation are server-owned.
use crate::{caller::Caller, people::People, session::Sessions};
use axum::{
    Extension, Json, Router,
    extract::{
        State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use bytes::BytesMut;
use futures::SinkExt as _;
use moli_courtier::mqttbytes::{
    Error as DecodeError, QoS,
    v4::{ConnAck, ConnectReturnCode, Packet, Publish, SubAck, SubscribeReasonCode},
};
use moli_runtime::{
    CommandPermit, Hub,
    mqtt::{Gateway, ObserverContext},
};
use std::{collections::BTreeSet, sync::Arc, time::Duration};
#[derive(Clone)]
struct FixtureGateway(Option<Gateway>);
pub(crate) fn routes(gateway: Option<Gateway>) -> Router<Hub> {
    Router::new()
        .route("/api/modules-fixture", get(status))
        .route("/api/modules-fixture/mqtt", get(upgrade))
        .layer(Extension(FixtureGateway(gateway)))
}
async fn status(
    Extension(gate): Extension<FixtureGateway>,
    caller: Caller,
    headers: HeaderMap,
    Extension(humans): Extension<Arc<Sessions>>,
    Extension(people): Extension<Arc<People>>,
) -> Response {
    if !crate::people_api::is_owner(&caller, &humans, &people, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    Json(serde_json::json!({"enabled":gate.0.as_ref().is_some_and(Gateway::enabled),"modules":gate.0.as_ref().map(Gateway::modules).unwrap_or_default(),"ownership":gate.0.as_ref().map(Gateway::owners).unwrap_or_default(),"execution":"simulation"})).into_response()
}
async fn upgrade(
    ws: WebSocketUpgrade,
    State(_hub): State<Hub>,
    Extension(gate): Extension<FixtureGateway>,
    caller: Caller,
    headers: HeaderMap,
    Extension(humans): Extension<Arc<Sessions>>,
    Extension(people): Extension<Arc<People>>,
) -> Response {
    let Some(gateway) = gate.0.filter(Gateway::enabled) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !humans.is_human(&headers, &caller.key)
        || !crate::people_api::is_owner(&caller, &humans, &people, &headers)
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let host = headers
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let origin = headers
        .get("origin")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if origin != format!("http://{host}") && origin != format!("https://{host}") {
        return StatusCode::FORBIDDEN.into_response();
    }
    let offered = headers
        .get("sec-websocket-protocol")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|p| p.trim() == "mqtt"));
    if !offered {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let identity = caller.key.clone();
    let actor = caller.describe();
    let session_headers = headers.clone();
    let sessions = humans.clone();
    let principal = caller.clone();
    let household = people.clone();
    let live = Arc::new(move || {
        sessions.is_human(&session_headers, &identity)
            && crate::people_api::is_owner(&principal, &sessions, &household, &session_headers)
    });
    let permit_live = live.clone();
    let context = ObserverContext {
        origin: moli_core::Origin::Ui,
        actor,
        permit: CommandPermit::new(move |_| permit_live()),
    };
    let Ok(session) = gateway.open(context) else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    ws.protocols(["mqtt"])
        .max_frame_size(4096)
        .max_message_size(4096)
        .on_upgrade(move |socket| run(socket, session, live))
        .into_response()
}
async fn send(socket: &mut WebSocket, packet: Packet) -> Result<(), ()> {
    let bytes = moli_courtier::tcp_encode(&packet).map_err(|_| ())?;
    tokio::time::timeout(
        Duration::from_secs(1),
        socket.send(Message::Binary(bytes.into())),
    )
    .await
    .map_err(|_| ())?
    .map_err(|_| ())
}
async fn run(
    mut socket: WebSocket,
    mut session: moli_runtime::mqtt::ObserverSession,
    live: Arc<dyn Fn() -> bool + Send + Sync>,
) {
    let mut buffer = BytesMut::new();
    let mut connected = false;
    let mut subscriptions = BTreeSet::new();
    let mut pulse = tokio::time::interval(Duration::from_millis(100));
    let lifetime = tokio::time::sleep(Duration::from_secs(1800));
    tokio::pin!(lifetime);
    let result=async {
        loop {tokio::select!{biased;
            ()=&mut lifetime=>return Err(()),
            _=pulse.tick()=>{if !live(){return Err(());}},
            incoming=socket.recv()=>{
                if !live(){return Err(());}
                let Some(Ok(Message::Binary(bytes)))=incoming else{return Err(())};
                if buffer.len()+bytes.len()>8192{return Err(());}buffer.extend_from_slice(&bytes);
                loop {
                    let packet=match Packet::read(&mut buffer,4096){Ok(packet)=>packet,Err(DecodeError::InsufficientBytes(_))=>{if buffer.len()>4096{return Err(());}break},Err(_)=>return Err(())};
                    match packet {
                        Packet::Connect(connect) if !connected&&connect.clean_session&&connect.last_will.is_none()=>{connected=true;send(&mut socket,Packet::ConnAck(ConnAck::new(ConnectReturnCode::Success,false))).await?;
                            // Request topic is server-assigned; never trust a
                            // role/origin/client namespace supplied in CONNECT.
                            let body=serde_json::json!({"v":1,"session":session.id,"epoch":session.epoch,"req":session.request_topic()}).to_string();send(&mut socket,Packet::Publish(Publish::new("moli/v1/session",QoS::AtMostOnce,body))).await?;
                        }
                        Packet::Subscribe(request) if connected=>{if subscriptions.len()+request.filters.len()>65{return Err(());}for filter in &request.filters{if filter.qos!=QoS::AtMostOnce||!session.accepts_subscription(&filter.path){return Err(());}subscriptions.insert(filter.path.clone());}send(&mut socket,Packet::SubAck(SubAck::new(request.pkid,vec![SubscribeReasonCode::Success(QoS::AtMostOnce);request.filters.len()]))).await?;}
                        Packet::Publish(publication) if connected=>{if publication.retain||publication.dup||publication.qos!=QoS::AtMostOnce{return Err(());}session.publish(&publication.topic,&publication.payload,false).map_err(|_|())?;}
                        Packet::PingReq if connected=>send(&mut socket,Packet::PingResp).await?,
                        Packet::Disconnect=>return Ok(()),
                        _=>return Err(()),
                    }
                }
            }
            event=session.recv()=>{let event=event.map_err(|_|())?;if subscriptions.contains(&event.topic)&&session.deliver(&event).map_err(|_|())?{send(&mut socket,Packet::Publish(Publish::new(event.topic,QoS::AtMostOnce,event.body))).await?;}}
        }}
    }.await;
    let _ = result;
    // A slow peer cannot hold the socket/session credit during final close.
    // The Hub still owns any admitted command/result independently.
    let _ = tokio::time::timeout(Duration::from_secs(1), socket.close()).await;
}
