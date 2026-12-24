#[tokio::main]
async fn main() {
    if let Err(err) = lathe::rpc::main().await {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
