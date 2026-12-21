use super::*;
use connectrpc::ErrorCode;
use island_core::Game;
use std::time::Duration;

#[tokio::test]
async fn overlapping_save_returns_busy_and_retry_persists_exact_bytes() {
    let service = Arc::new(LocalSaves {
        store: Arc::new(Mutex::new(SaveStore::open(":memory:").unwrap())),
        available: Arc::new(Semaphore::new(1)),
    });
    let first_bytes = Game::new(42).save();
    let retry_bytes = Game::new(87).save();
    let expected_first = first_bytes.clone();
    assert_ne!(first_bytes, retry_bytes);
    let (started, in_progress) = tokio::sync::oneshot::channel();
    let (finish, resume) = std::sync::mpsc::channel();
    let first_service = Arc::clone(&service);
    let first = tokio::spawn(async move {
        first_service
            .run(move |store| {
                started.send(()).unwrap();
                // Bound the wait so an accidentally queued second call fails
                // the test rather than hanging the executor.
                resume.recv_timeout(Duration::from_secs(5)).unwrap();
                store.put("first", &first_bytes).unwrap();
                Response::ok(PutResponse::default())
            })
            .await
    });
    in_progress.await.unwrap();

    let denied_bytes = retry_bytes.clone();
    let busy = service
        .run(move |store| {
            store.put("second", &denied_bytes).unwrap();
            Response::ok(PutResponse::default())
        })
        .await
        .unwrap_err();
    assert_eq!(busy.code, ErrorCode::ResourceExhausted);
    assert_eq!(busy.message.as_deref(), Some("save store is busy; retry"));

    finish.send(()).unwrap();
    first.await.unwrap().unwrap();
    service
        .run(move |store| {
            assert_eq!(store.get("first").unwrap(), Some(expected_first));
            assert_eq!(store.get("second").unwrap(), None);
            store.put("second", &retry_bytes).unwrap();
            assert_eq!(store.get("second").unwrap(), Some(retry_bytes));
            Response::ok(PutResponse::default())
        })
        .await
        .unwrap();
}
