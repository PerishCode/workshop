use workshop_store::*;

#[test]
fn singleton() {
    let dir = tempfile::tempdir().unwrap();
    let lock = InstanceLock::acquire(dir.path()).unwrap();
    assert!(InstanceLock::acquire(dir.path()).is_err());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("daemon.lock"))
            .unwrap()
            .trim(),
        std::process::id().to_string()
    );
    drop(lock);
    InstanceLock::acquire(dir.path()).unwrap();
}

#[test]
fn wal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state");
    let _db = Store::open(&path).unwrap();
    let mode: String = rusqlite::Connection::open(&path)
        .unwrap()
        .query_row("PRAGMA journal_mode", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
}
