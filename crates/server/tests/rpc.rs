use std::time::Duration;

use connectrpc::ErrorCode;
use connectrpc::client::{ClientConfig, HttpClient};
use island_core::Game;
use ochre_server::SaveStore;
use ochre_server::rpc::proto::ochre::save::v1::{GetRequest, PutRequest, SavesServiceClient};

#[tokio::test]
async fn real_http_round_trip_and_rejected_overwrite() {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let config = ClientConfig::new(
        format!("http://{}", listener.local_addr().unwrap())
            .parse()
            .unwrap(),
    )
    .with_default_timeout(Duration::from_secs(5));
    let app = ochre_server::rpc::router(SaveStore::open(":memory:").unwrap());
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = SavesServiceClient::new(HttpClient::plaintext(), config);
    let get = || GetRequest {
        slot: "test".into(),
        ..Default::default()
    };
    let put = |snapshot: Vec<u8>| PutRequest {
        slot: "test".into(),
        snapshot,
        ..Default::default()
    };

    assert_eq!(
        client.get(get()).await.unwrap_err().code,
        ErrorCode::NotFound
    );
    let bytes = Game::new(42).save();
    client.put(put(bytes.clone())).await.unwrap();
    assert_eq!(
        client.put(put(vec![0; 7])).await.unwrap_err().code,
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        client.put(put(vec![0; 100_000])).await.unwrap_err().code,
        ErrorCode::ResourceExhausted
    );
    let result = client.get(get()).await.unwrap();
    assert_eq!(result.into_owned().snapshot.as_slice(), bytes.as_slice());
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
}
