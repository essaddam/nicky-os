//! Host-side private services; only this provider opens the core vault.
use super::http_services::{HttpRequest, HttpTransport, Network};
use crate::Hub;
use anyhow::Result;
use moli_core::{DriverStatus, InstanceId};
use moli_modules::{
    BoxFuture,
    services::{Provider, Request, Response},
};
use std::sync::Arc;
#[derive(Clone)]
pub struct HubServices {
    hub: Hub,
    http: Arc<dyn HttpTransport>,
}
impl HubServices {
    pub fn new(hub: Hub) -> Self {
        Self {
            hub,
            http: Arc::new(Network),
        }
    }
    #[cfg(test)]
    pub(super) fn with_http(hub: Hub, http: Arc<dyn HttpTransport>) -> Self {
        Self { hub, http }
    }
}
impl std::fmt::Debug for HubServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HubServices").finish_non_exhaustive()
    }
}
impl Provider for HubServices {
    fn call<'a>(&'a self, module: &'a str, request: Request) -> BoxFuture<'a, Result<Response>> {
        Box::pin(async move {
            let instance = InstanceId::from(module);
            Ok(match request {
                Request::Secret { name } => Response::Secret {
                    value: self.hub.secret(&instance, &name),
                },
                Request::StoreSecret { name, value } => {
                    if self
                        .hub
                        .store_secret(&instance, &name, &value)
                        .await
                        .is_ok()
                    {
                        Response::Ack
                    } else {
                        Response::Failed { after_send: false }
                    }
                }
                Request::ForgetSecret { name } => {
                    if self.hub.forget_secret(&instance, &name).await.is_ok() {
                        Response::Ack
                    } else {
                        Response::Failed { after_send: false }
                    }
                }
                Request::Waiting { code } => {
                    self.hub
                        .set_driver_status(&instance, DriverStatus::Waiting { reason: code });
                    Response::Ack
                }
                Request::Ready => {
                    self.hub.set_driver_status(&instance, DriverStatus::Running);
                    Response::Ack
                }
                Request::Http {
                    url,
                    method,
                    headers,
                    body,
                    timeout_ms,
                    expires_ms,
                    command,
                } => {
                    let (guard, _collection) = match command {
                        Some(id) => match self.hub.module_http_permit(module, &id) {
                            Some((guard, collection)) => (Some(guard), Some(collection)),
                            None => return Ok(Response::Failed { after_send: false }),
                        },
                        None => (None, None),
                    };
                    self.http
                        .send(
                            HttpRequest {
                                url,
                                method,
                                headers,
                                body,
                                timeout_ms,
                                expires_ms,
                            },
                            Arc::new(move || {
                                guard
                                    .as_ref()
                                    .is_none_or(crate::hub::ModuleHttpPermit::begin_send)
                            }),
                        )
                        .await
                }
            })
        })
    }
}
#[cfg(test)]
#[path = "services_tests.rs"]
mod tests;
