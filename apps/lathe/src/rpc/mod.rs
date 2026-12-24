mod args;
mod protocol;

pub use args::{Args, CliAction, load_config, parse_args, parse_tokens};
pub use protocol::serve_stdio;

pub const VERSION: &str = concat!("lathe ", env!("CARGO_PKG_VERSION"));

pub async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    match parse_args(&raw)? {
        CliAction::Version => {
            println!("{VERSION}");
            Ok(())
        }
        CliAction::Help => {
            println!(
                "Usage: lathe [--mode rpc | --rpc] [--agent-dir DIR] [--session-dir DIR] [--session FILE] [--provider NAME] [--model ID] [--thinking LEVEL] [--append-system-prompt FILE|TEXT] [--version]"
            );
            Ok(())
        }
        CliAction::Rpc(args) => {
            let config = load_config(&args)?;
            serve_stdio(config).await?;
            Ok(())
        }
    }
}
