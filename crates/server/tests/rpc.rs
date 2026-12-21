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

#[tokio::test]
async fn local_storage_failures_preserve_the_previous_save_and_allow_retry() {
    let database = TestDatabase::new();
    let mut store = SaveStore::open(database.path()).unwrap();
    let old = Game::new(42).save();
    let new = Game::new(87).save();
    assert_ne!(old, new);
    store.put("valid", &old).unwrap();

    // Simulate stale/corrupt data and a disk-layer write failure entirely in
    // the disposable test database, not through a client request.
    let fixture = rusqlite::Connection::open(database.path()).unwrap();
    fixture
        .execute_batch(
            "PRAGMA ignore_check_constraints = ON;
             INSERT INTO island_saves(slot, snapshot) VALUES ('short', x'00');
             PRAGMA ignore_check_constraints = OFF;
             CREATE TRIGGER fail_save BEFORE UPDATE ON island_saves
             WHEN NEW.slot = 'valid'
             BEGIN SELECT RAISE(ABORT, 'fixture: write blocked'); END;",
        )
        .unwrap();
    let mut corrupt = old.clone();
    corrupt[0] = 0;
    fixture
        .execute(
            "INSERT INTO island_saves(slot, snapshot) VALUES ('corrupt', ?1)",
            [&corrupt],
        )
        .unwrap();

    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let config = ClientConfig::new(
        format!("http://{}", listener.local_addr().unwrap())
            .parse()
            .unwrap(),
    )
    .with_default_timeout(Duration::from_secs(5));
    let app = ochre_server::rpc::router(store);
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = SavesServiceClient::new(HttpClient::plaintext(), config);
    let get = |slot: &str| GetRequest {
        slot: slot.into(),
        ..Default::default()
    };
    let put = || PutRequest {
        slot: "valid".into(),
        snapshot: new.clone(),
        ..Default::default()
    };
    let internal = |error: connectrpc::ConnectError| {
        assert_eq!(error.code, ErrorCode::Internal);
        assert_eq!(error.message.as_deref(), Some("save store unavailable"));
    };

    for slot in ["short", "corrupt"] {
        internal(client.get(get(slot)).await.unwrap_err());
    }
    assert_eq!(
        client.get(get("invalid slot")).await.unwrap_err().code,
        ErrorCode::InvalidArgument
    );
    internal(client.put(put()).await.unwrap_err());
    assert_eq!(
        client
            .get(get("valid"))
            .await
            .unwrap()
            .into_owned()
            .snapshot,
        old
    );
    fixture.execute_batch("DROP TRIGGER fail_save").unwrap();
    client.put(put()).await.unwrap();
    assert_eq!(
        client
            .get(get("valid"))
            .await
            .unwrap()
            .into_owned()
            .snapshot,
        new
    );
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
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

fn rejected_startup(args: &[&std::ffi::OsStr]) -> String {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    let mut command = Command::new(env!("CARGO_BIN_EXE_ochre-server"));
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let profiles =
        std::env::var_os("OCHRE_SERVER_STARTUP_PROFILE_DIR").map(std::path::PathBuf::from);
    if let Some(directory) = &profiles {
        command.env("LLVM_PROFILE_FILE", directory.join("startup-%p.profraw"));
    }
    let mut server = SaveProcess(command.spawn().unwrap());
    let pid = server.0.id();
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(status) = server.0.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "invalid startup failed to exit");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(!status.success());
    let mut stderr = String::new();
    server
        .0
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    if let Some(directory) = profiles {
        assert!(
            std::fs::metadata(directory.join(format!("startup-{pid}.profraw")))
                .is_ok_and(|file| file.is_file() && file.len() > 0),
            "no coverage profile from rejected startup process {pid}"
        );
    }
    assert!(!stderr.contains("save server listening"));
    stderr
}

#[test]
fn invalid_startup_arguments_do_not_create_a_database() {
    let database = TestDatabase::new();
    let path = database.path();
    assert!(rejected_startup(&[]).contains("usage: ochre-server"));
    for port in ["not-a-port", "65536"] {
        let error = rejected_startup(&[path.as_os_str(), port.as_ref()]);
        assert!(error.contains("ParseIntError"), "{error}");
        assert!(!path.exists());
    }
    let error = rejected_startup(&[path.as_os_str(), "0".as_ref(), "extra".as_ref()]);
    assert!(error.contains("usage: ochre-server"), "{error}");
    assert!(!path.exists());
}

#[test]
fn occupied_port_leaves_existing_and_missing_databases_untouched() {
    let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let database = TestDatabase::new();
    let path = database.path();

    let error = rejected_startup(&[path.as_os_str(), port.as_ref()]);
    assert!(error.contains("AddrInUse"), "{error}");
    assert!(!path.exists());

    let world = Game::new(42).save();
    SaveStore::open(&path)
        .unwrap()
        .put("island", &world)
        .unwrap();
    let before = std::fs::read(&path).unwrap();
    let error = rejected_startup(&[path.as_os_str(), port.as_ref()]);
    assert!(error.contains("AddrInUse"), "{error}");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(
        SaveStore::open(&path).unwrap().get("island").unwrap(),
        Some(world)
    );
}

#[test]
fn unreadable_database_is_never_replaced_on_startup() {
    let database = TestDatabase::new();
    let path = database.path();
    let original = b"not a SQLite database";
    std::fs::write(&path, original).unwrap();

    let error = rejected_startup(&[path.as_os_str(), "0".as_ref()]);
    assert!(error.contains("NotADatabase"), "{error}");
    assert_eq!(std::fs::read(&path).unwrap(), original);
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

fn latency_percentiles_ns(samples: &mut [u128]) -> (u128, u128) {
    assert!(!samples.is_empty());
    samples.sort_unstable();
    let at = |percent: usize| samples[(samples.len() * percent).div_ceil(100) - 1];
    (at(50), at(95))
}

#[test]
fn latency_report_uses_nearest_ranks() {
    assert_eq!(latency_percentiles_ns(&mut [32]), (32, 32));
    let mut samples = std::array::from_fn::<_, 100, _>(|i| 100 - i as u128);
    assert_eq!(latency_percentiles_ns(&mut samples), (50, 95));
}

#[tokio::test]
#[ignore = "opt-in sequential loopback benchmark; run in release mode"]
async fn local_save_rpc_latency() {
    use std::time::Instant;

    const WARMUP_PAIRS: usize = 16;
    const PAIRS: usize = 100;
    let database = TestDatabase::new();
    let snapshots = [Game::new(42).save(), Game::new(87).save()];
    assert!(snapshots.iter().all(|bytes| bytes.len() == 55_324));
    assert_ne!(snapshots[0], snapshots[1]);
    let mut puts = [0; PAIRS];
    let mut gets = [0; PAIRS];
    {
        let (_server, config) = SaveProcess::start(&database.path());
        // Reuse the same HTTP client/pool after warmup. Every timed PUT
        // replaces a different valid world in an already populated slot.
        let client = SavesServiceClient::new(HttpClient::plaintext(), config);
        for i in 0..(WARMUP_PAIRS + PAIRS) {
            let expected = &snapshots[i % snapshots.len()];
            let put = PutRequest {
                slot: "benchmark".into(),
                snapshot: expected.clone(),
                ..Default::default()
            };
            let start = Instant::now();
            let written = client.put(put).await;
            let put_ns = start.elapsed().as_nanos();
            written.unwrap();

            let get = GetRequest {
                slot: "benchmark".into(),
                ..Default::default()
            };
            let start = Instant::now();
            let received = client.get(get).await;
            let get_ns = start.elapsed().as_nanos();
            assert_eq!(&received.unwrap().into_owned().snapshot, expected);
            if i >= WARMUP_PAIRS {
                puts[i - WARMUP_PAIRS] = put_ns;
                gets[i - WARMUP_PAIRS] = get_ns;
            }
        }
    }

    let path = database.path();
    let connection =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
    let journal: String = connection
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    let (put50, put95) = latency_percentiles_ns(&mut puts);
    let (get50, get95) = latency_percentiles_ns(&mut gets);
    println!(
        r#"{{"warmup_pairs":{WARMUP_PAIRS},"pairs":{PAIRS},"snapshot_bytes":55324,"journal_mode":"{journal}","put_p50_ns":{put50},"put_p95_ns":{put95},"get_p50_ns":{get50},"get_p95_ns":{get95}}}"#
    );
}
