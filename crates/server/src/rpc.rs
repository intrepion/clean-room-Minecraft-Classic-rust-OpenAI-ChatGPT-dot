//! Binary ConnectRPC adapter for a single-user loopback process.
use std::sync::{Arc, Mutex};

use connectrpc::{
    ConnectError, Encodable, Limits, RequestContext, Response, ServiceRequest, ServiceResult,
};
use tokio::sync::Semaphore;

use crate::{SaveStore, StoreError};
use proto::ochre::save::v1::{GetRequest, GetResponse, PutRequest, PutResponse, SavesService};

pub mod proto {
    connectrpc::include_generated!();
}

const BODY_LIMIT: usize = 64 * 1024;

struct LocalSaves {
    store: Arc<Mutex<SaveStore>>,
    available: Arc<Semaphore>,
}

impl LocalSaves {
    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut SaveStore) -> ServiceResult<T> + Send + 'static,
    ) -> ServiceResult<T> {
        let lease = self
            .available
            .clone()
            .try_acquire_owned()
            .map_err(|_| ConnectError::resource_exhausted("save store is busy; retry"))?;
        let store = Arc::clone(&self.store);
        tokio::task::spawn_blocking(move || {
            let _lease = lease;
            let mut store = store.lock().map_err(|_| unavailable())?;
            work(&mut store)
        })
        .await
        .map_err(|_| unavailable())?
    }
}

fn unavailable() -> ConnectError {
    ConnectError::internal("save store unavailable")
}

impl SavesService for LocalSaves {
    async fn put<'a>(
        &'a self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, PutRequest>,
    ) -> ServiceResult<impl Encodable<PutResponse> + Send + use<'a>> {
        let request = request.to_owned_message();
        self.run(move |store| {
            store
                .put(&request.slot, &request.snapshot)
                .map_err(|error| match error {
                    StoreError::InvalidSlot | StoreError::InvalidSnapshot => {
                        ConnectError::invalid_argument(error.to_string())
                    }
                    StoreError::Database(_) => unavailable(),
                })?;
            Response::ok(PutResponse::default())
        })
        .await
    }

    async fn get<'a>(
        &'a self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, GetRequest>,
    ) -> ServiceResult<impl Encodable<GetResponse> + Send + use<'a>> {
        let slot = request.slot.to_owned();
        self.run(move |store| {
            let snapshot = store
                .get(&slot)
                .map_err(|error| match error {
                    StoreError::InvalidSlot => ConnectError::invalid_argument(error.to_string()),
                    StoreError::InvalidSnapshot | StoreError::Database(_) => unavailable(),
                })?
                .ok_or_else(|| ConnectError::not_found("slot is empty"))?;
            Response::ok(GetResponse {
                snapshot,
                ..Default::default()
            })
        })
        .await
    }
}

/// Mounts the local, unauthenticated protocol. Do not expose it beyond loopback.
pub fn router(store: SaveStore) -> axum::Router {
    let limits = || {
        Limits::default()
            .with_max_request_body_size(BODY_LIMIT)
            .with_max_message_size(BODY_LIMIT)
    };
    let connect = connectrpc::Router::new()
        .add_service(Arc::new(LocalSaves {
            store: Arc::new(Mutex::new(store)),
            available: Arc::new(Semaphore::new(1)),
        }))
        .with_route_limits("ochre.save.v1.SavesService/Put", limits())
        .with_route_limits("ochre.save.v1.SavesService/Get", limits());
    axum::Router::new().fallback_service(connect.into_axum_service())
}

#[cfg(test)]
#[path = "../tests/unit/rpc_busy.rs"]
mod tests;
