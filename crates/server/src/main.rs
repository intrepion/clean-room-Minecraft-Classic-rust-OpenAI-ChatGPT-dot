use std::net::Ipv4Addr;
use std::path::PathBuf;

use ochre_server::{SaveStore, rpc};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(args.next().ok_or("usage: ochre-server <database> [port]")?);
    let port = match args.next() {
        Some(value) => value
            .into_string()
            .map_err(|_| "invalid port")?
            .parse::<u16>()?,
        None => 8080,
    };
    if args.next().is_some() {
        return Err("usage: ochre-server <database> [port]".into());
    }
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
    let app = rpc::router(SaveStore::open(path)?);
    eprintln!(
        "Ochre Reach save server listening at http://{}",
        listener.local_addr()?
    );
    axum::serve(listener, app).await?;
    Ok(())
}
