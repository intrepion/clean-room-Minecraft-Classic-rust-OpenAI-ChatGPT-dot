# Optional server foundation

This crate is not linked by any client and is excluded from default workspace
builds. This first increment is a storage library only: no listener, cloud
service, accounts, or credentials.

```sh
cargo test --locked -p ochre-server
cargo tree --locked -p ochre-server -e normal
```

A slot is a short ASCII label, never a file path or user identity. A single
SQLite statement atomically inserts or replaces an exact Rust snapshot after
the shared engine validates it. Restore runs the same validation. SQLite is
bundled through [rusqlite](https://docs.rs/rusqlite/0.44.0/rusqlite/) so a
server builder need not install a separate SQLite library; no client gains
that dependency. The later ConnectRPC and Axum layer must keep storage work
off the async request executor and bind to loopback for the local milestone.
