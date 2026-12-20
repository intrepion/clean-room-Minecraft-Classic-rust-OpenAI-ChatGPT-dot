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

struct TestDatabase(std::path::PathBuf);

impl TestDatabase {
    fn new() -> Self {
        use std::time::{SystemTime, UNIX_EPOCH};
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("ochre-rpc-restart-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> std::path::PathBuf {
        self.0.join("test worlds.sqlite")
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct SaveProcess(std::process::Child);

impl SaveProcess {
    fn start(database: &std::path::Path) -> (Self, ClientConfig) {
        use std::io::{BufRead, BufReader};
        use std::net::{Ipv4Addr, SocketAddrV4};
        use std::process::{Command, Stdio};

        let mut server = Self(
            Command::new(env!("CARGO_BIN_EXE_ochre-server"))
                .arg(database)
                .arg("0")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let stderr = server.0.stderr.take().unwrap();
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        let reader = std::thread::spawn(move || {
            let line = BufReader::new(stderr).lines().next().transpose();
            let _ = send.send(line);
        });
        let line = receive
            .recv_timeout(Duration::from_secs(10))
            .expect("save server did not report startup")
            .unwrap()
            .expect("save server exited before reporting its address");
        reader.join().unwrap();
        let address: SocketAddrV4 = line
            .strip_prefix("Ochre Reach save server listening at http://")
            .unwrap_or_else(|| panic!("unexpected save server startup: {line}"))
            .parse()
            .unwrap();
        assert_eq!(*address.ip(), Ipv4Addr::LOCALHOST);
        assert_ne!(address.port(), 0);
        let config = ClientConfig::new(format!("http://{address}").parse().unwrap())
            .with_default_timeout(Duration::from_secs(5));
        (server, config)
    }
}

impl Drop for SaveProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
async fn two_slots_survive_a_save_server_process_restart() {
    let database = TestDatabase::new();
    let mut island = Game::new(42);
    let west = island.save();
    let east = Game::new(87).save();
    assert_ne!(west, east);
    let put = |slot: &str, snapshot: &[u8]| PutRequest {
        slot: slot.into(),
        snapshot: snapshot.to_vec(),
        ..Default::default()
    };
    let get = |slot: &str| GetRequest {
        slot: slot.into(),
        ..Default::default()
    };

    {
        let (_server, config) = SaveProcess::start(&database.path());
        let client = SavesServiceClient::new(HttpClient::plaintext(), config);
        client.put(put("west", &west)).await.unwrap();
        client.put(put("east", &east)).await.unwrap();
    } // The first server process is killed and reaped before the second starts.

    let (_server, config) = SaveProcess::start(&database.path());
    let client = SavesServiceClient::new(HttpClient::plaintext(), config);
    for (slot, expected) in [("west", west.as_slice()), ("east", east.as_slice())] {
        let actual = client.get(get(slot)).await.unwrap();
        assert_eq!(actual.into_owned().snapshot, expected);
    }
    assert_eq!(
        client.get(get("unset")).await.unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(
        client.put(put("east", b"invalid")).await.unwrap_err().code,
        ErrorCode::InvalidArgument
    );
    island.look(11, -5);
    let updated_west = island.save();
    client.put(put("west", &updated_west)).await.unwrap();
    for (slot, expected) in [("west", updated_west.as_slice()), ("east", east.as_slice())] {
        let actual = client.get(get(slot)).await.unwrap();
        assert_eq!(actual.into_owned().snapshot, expected);
    }
}
