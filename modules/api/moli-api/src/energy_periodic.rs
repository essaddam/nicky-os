//! A single owner-only application resource, never a device command or MCP writer.
use std::sync::Arc;

use axum::extract::{
    DefaultBodyLimit, Path, Query, Request,
    rejection::{JsonRejection, QueryRejection},
};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json, Router, middleware, routing::get};
use moli_energy::{EnergyError, periodic::Rejected, periodic_operations::OperationRequest};
use moli_runtime::Hub;
use serde::Deserialize;
use serde_json::json;

use crate::{
    caller::{Caller, Via},
    people::People,
    rest::Metered,
    session::Sessions,
};

pub(crate) fn routes() -> Router<Hub> {
    Router::new()
        .route(
            "/api/energy/periodic/{id}",
            get(control)
                .post(operation)
                .layer(DefaultBodyLimit::max(8192)),
        )
        .route_layer(middleware::from_fn(owner_first))
}

fn error(status: StatusCode, message: &str, code: &str) -> Response {
    (status, Json(json!({"error":message,"code":code}))).into_response()
}

async fn owner_first(
    Extension(humans): Extension<Arc<Sessions>>,
    Extension(persons): Extension<Arc<People>>,
    caller: Caller,
    request: Request,
    next: Next,
) -> Response {
    if matches!(&caller.via, Via::Outside | Via::Visitor | Via::Phone)
        || caller
            .person
            .as_ref()
            .is_some_and(crate::people::PersonRef::is_guest)
        || !crate::people_api::is_owner(&caller, &humans, &persons, request.headers())
    {
        return error(
            StatusCode::FORBIDDEN,
            &moli_i18n::tr!("serveur.energie.periodique.proprietaire"),
            "owner_required",
        );
    }
    next.run(request).await
}

fn refused(error: &EnergyError) -> Response {
    let code = error.to_string();
    let (status, message) = match error {
        EnergyError::Periodic(Rejected::Busy) => (
            StatusCode::SERVICE_UNAVAILABLE,
            moli_i18n::tr!("serveur.energie.periodique.occupe"),
        ),
        EnergyError::Periodic(Rejected::SequenceGap) => (
            StatusCode::CONFLICT,
            moli_i18n::tr!("serveur.energie.periodique.sequence_manquante"),
        ),
        EnergyError::Periodic(Rejected::SequenceConflict | Rejected::OutOfOrder) => (
            StatusCode::CONFLICT,
            moli_i18n::tr!("serveur.energie.periodique.conflit"),
        ),
        EnergyError::Periodic(Rejected::DefinitionChanged) => (
            StatusCode::CONFLICT,
            moli_i18n::tr!("serveur.energie.periodique.liaison_changee"),
        ),
        EnergyError::Periodic(Rejected::UnsupportedStorage) => (
            StatusCode::CONFLICT,
            moli_i18n::tr!("serveur.energie.periodique.stockage_recent"),
        ),
        EnergyError::Invalid(c) if c == "periodic.unknown_counter" => (
            StatusCode::NOT_FOUND,
            moli_i18n::tr!("serveur.energie.periodique.inconnu"),
        ),
        EnergyError::Invalid(c)
            if c == "periodic.awaiting_first_observation" || c == "periodic.not_activated" =>
        {
            (
                StatusCode::CONFLICT,
                moli_i18n::tr!("serveur.energie.periodique.operation_perimee"),
            )
        }
        EnergyError::Invalid(c) if c == "periodic.currency_mismatch" => (
            StatusCode::UNPROCESSABLE_ENTITY,
            moli_i18n::tr!("serveur.energie.periodique.monnaie_incompatible"),
        ),
        EnergyError::Periodic(_) | EnergyError::Invalid(_) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            moli_i18n::tr!("serveur.energie.periodique.entree_invalide"),
        ),
        EnergyError::Sql(_) | EnergyError::Recent(_) | EnergyError::Internal(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            moli_i18n::tr!("serveur.energie.periodique.ecriture_incertaine"),
        ),
    };
    // Do not disclose raw SQLite/internal messages or submitted personal data.
    let safe_code = if status == StatusCode::INTERNAL_SERVER_ERROR {
        "periodic.storage_uncertain"
    } else {
        code.as_str()
    };
    self::error(status, &message, safe_code)
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CycleQuery {
    cycle_start: Option<u64>,
}

async fn control(
    Extension(Metered(energy)): Extension<Metered>,
    Path(id): Path<String>,
    query: Result<Query<CycleQuery>, QueryRejection>,
) -> Response {
    let Some(energy) = energy else {
        return error(
            StatusCode::NOT_FOUND,
            &moli_i18n::tr!("serveur.energie.periodique.desactive"),
            "energy_disabled",
        );
    };
    let Ok(Query(query)) = query else {
        return error(
            StatusCode::BAD_REQUEST,
            &moli_i18n::tr!("serveur.energie.periodique.entree_invalide"),
            "invalid_query",
        );
    };
    match energy.periodic_control(id, query.cycle_start).await {
        Ok(view) => Json(view).into_response(),
        Err(error) => refused(&error),
    }
}

async fn operation(
    Extension(Metered(energy)): Extension<Metered>,
    Path(id): Path<String>,
    body: Result<Json<OperationRequest>, JsonRejection>,
) -> Response {
    let Some(energy) = energy else {
        return error(
            StatusCode::NOT_FOUND,
            &moli_i18n::tr!("serveur.energie.periodique.desactive"),
            "energy_disabled",
        );
    };
    let request = match body {
        Ok(Json(request)) => request,
        Err(rejection) => {
            return error(
                rejection.status(),
                &moli_i18n::tr!("serveur.energie.periodique.entree_invalide"),
                "invalid_body",
            );
        }
    };
    match energy.periodic_operation(id.clone(), request).await {
        Ok(receipt) => Json(receipt).into_response(),
        Err(EnergyError::Periodic(
            Rejected::SequenceGap | Rejected::SequenceConflict | Rejected::OutOfOrder,
        )) => {
            let next = energy.periodic_control(id, None).await.ok();
            (StatusCode::CONFLICT, Json(json!({
                "error":moli_i18n::tr!("serveur.energie.periodique.conflit"), "code":"periodic.sequence_conflict",
                "expected_delivery_sequence":next.as_ref().and_then(|v| v.next_delivery_sequence),
                "control_revision":next.as_ref().map(|v| v.control_revision),
            }))).into_response()
        }
        Err(error) => refused(&error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn storage_refusals_have_a_stable_code_and_no_internal_detail() {
        for (error, status, code) in [
            (
                Rejected::UnsupportedStorage.into(),
                StatusCode::CONFLICT,
                "periodic.unsupported_storage",
            ),
            (
                EnergyError::Recent(moli_storage::StorageError::Invalid(
                    "synthetic-detail".into(),
                )),
                StatusCode::INTERNAL_SERVER_ERROR,
                "periodic.storage_uncertain",
            ),
        ] {
            let response = refused(&error);
            assert_eq!(response.status(), status);
            let body = axum::body::to_bytes(response.into_body(), 4096)
                .await
                .unwrap();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["code"], code);
            assert!(!body.to_string().contains("synthetic-detail"));
        }
    }
}
