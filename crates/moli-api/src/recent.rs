//! Process-owned recent database: diagnostics and strictly local maintenance calls.
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use moli_storage::{HotStore, archive::ArchiveHealth, journal::Journal};
use serde::Deserialize;
use serde_json::{Value as JsonValue, json};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct Recent {
    pub selected: bool,
    pub store: Option<Arc<HotStore>>,
    pub error: Option<String>,
    pub archive: Option<ArchiveHealth>,
}
impl Recent {
    /// No database access on the health endpoint.
    pub(crate) fn health(&self) -> JsonValue {
        json!({"selected":self.selected,"available":self.store.is_some(),"error":self.error,
            "archive":self.archive.as_ref().map(ArchiveHealth::snapshot)})
    }
    pub(crate) async fn facts(&self) -> JsonValue {
        let mut facts = self.health();
        if let Some(hot) = &self.store {
            let hot = hot.clone();
            match tokio::task::spawn_blocking(move || Journal::new(hot).stats()).await {
                Ok(Ok(counters)) => facts["export"] = json!(counters),
                _ => {
                    facts["diagnostic_error"] = json!(moli_i18n::tr!("serveur.archive.diagnostic"));
                }
            }
        }
        facts
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SnapshotRequest {
    database: PathBuf,
    target: PathBuf,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ImportRequest {
    database: PathBuf,
    rows: Vec<moli_energy::PricedHour>,
}

pub(crate) async fn snapshot(
    caller: crate::caller::Caller,
    Extension(recent): Extension<Recent>,
    Json(request): Json<SnapshotRequest>,
) -> Response {
    if !caller.is_local_machine() {
        return error(
            StatusCode::FORBIDDEN,
            &moli_i18n::tr!("serveur.archive.local_only"),
        );
    }
    let Some(hot) = recent.store else {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            &moli_i18n::tr!("serveur.archive.unavailable"),
        );
    };
    if request.database != hot.path() {
        return error(
            StatusCode::CONFLICT,
            &moli_i18n::tr!("serveur.archive.source_mismatch"),
        );
    }
    if !request.target.is_absolute()
        || request.target.as_os_str().len() > 4096
        || request
            .target
            .file_name()
            .is_none_or(|name| name != "moli.db")
    {
        return error(
            StatusCode::BAD_REQUEST,
            &moli_i18n::tr!("serveur.archive.configuration"),
        );
    }
    match tokio::task::spawn_blocking(move || hot.snapshot(&request.target)).await {
        Ok(Ok(())) => Json(json!({"saved":true})).into_response(),
        _ => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            &moli_i18n::tr!("serveur.archive.snapshot_failed"),
        ),
    }
}

pub(crate) async fn import(
    caller: crate::caller::Caller,
    Extension(crate::rest::Metered(energy)): Extension<crate::rest::Metered>,
    Extension(recent): Extension<Recent>,
    Json(request): Json<ImportRequest>,
) -> Response {
    if !caller.is_local_machine() {
        return error(
            StatusCode::FORBIDDEN,
            &moli_i18n::tr!("serveur.archive.local_only"),
        );
    }
    let Some(energy) = energy else {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            &moli_i18n::tr!("serveur.archive.unavailable"),
        );
    };
    if recent
        .store
        .as_ref()
        .is_none_or(|hot| hot.path() != request.database)
    {
        return error(
            StatusCode::CONFLICT,
            &moli_i18n::tr!("serveur.archive.source_mismatch"),
        );
    }
    let rows = request.rows;
    if rows.len() > 500 {
        return error(
            StatusCode::BAD_REQUEST,
            &moli_i18n::tr!("serveur.archive.limite"),
        );
    }
    match energy.import_priced(rows).await {
        Ok(report) => Json(json!(report)).into_response(),
        Err(cause) => error(StatusCode::INTERNAL_SERVER_ERROR, &cause.to_string()),
    }
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({"error":message}))).into_response()
}

pub(crate) fn routes() -> axum::Router<moli_runtime::Hub> {
    axum::Router::new()
        .route("/api/storage/snapshot", axum::routing::post(snapshot))
        .route(
            "/api/storage/energy-import",
            axum::routing::post(import).layer(axum::extract::DefaultBodyLimit::max(1024 * 1024)),
        )
}
