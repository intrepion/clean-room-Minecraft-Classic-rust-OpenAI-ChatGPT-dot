use island_core::Game;
use ochre_server::{SaveStore, StoreError};

#[test]
fn saves_are_exact_and_can_replace_one_slot() {
    let mut store = SaveStore::open(":memory:").unwrap();
    let mut world = Game::new(87);
    let original = world.save();
    assert_eq!(store.get("island-1").unwrap(), None);
    store.put("island-1", &original).unwrap();
    store.put("other", &original).unwrap();

    world.look(0, 60);
    let updated = world.save();
    store.put("island-1", &updated).unwrap();
    assert_ne!(original, updated);
    assert_eq!(
        store.get("island-1").unwrap().as_deref(),
        Some(updated.as_slice())
    );
    assert_eq!(
        store.get("other").unwrap().as_deref(),
        Some(original.as_slice())
    );
}

#[test]
fn invalid_requests_do_not_overwrite_a_save() {
    let mut store = SaveStore::open(":memory:").unwrap();
    let good = Game::new(87).save();
    store.put("island", &good).unwrap();
    let mut corrupt = good.clone();
    corrupt[0] = 0;
    for bad in [&corrupt, &good[..good.len() - 1]] {
        assert!(matches!(
            store.put("island", bad),
            Err(StoreError::InvalidSnapshot)
        ));
    }
    for name in [
        "",
        "../x",
        "naïve",
        "a b",
        "island'--",
        "x".repeat(49).as_str(),
    ] {
        assert!(matches!(
            store.put(name, &good),
            Err(StoreError::InvalidSlot)
        ));
        assert!(matches!(store.get(name), Err(StoreError::InvalidSlot)));
    }
    assert_eq!(
        store.get("island").unwrap().as_deref(),
        Some(good.as_slice())
    );
}

#[test]
fn reopening_the_database_preserves_exact_bytes() {
    use std::fs::OpenOptions;
    use std::time::{SystemTime, UNIX_EPOCH};
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path =
        std::env::temp_dir().join(format!("ochre-store-{}-{stamp}.sqlite", std::process::id()));
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _cleanup = Cleanup(path.clone());
    let bytes = Game::new(20261219).save();
    SaveStore::open(&path)
        .unwrap()
        .put("island", &bytes)
        .unwrap();
    assert_eq!(
        SaveStore::open(&path).unwrap().get("island").unwrap(),
        Some(bytes)
    );
}
