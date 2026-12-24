mod client;
mod commands;
mod daemon;
mod gc;
mod publish;
mod system;
mod workspace;

use clap::{Args, Parser, Subcommand, ValueEnum};
use commands::*;
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};
use uuid::Uuid;
use workshop_tls::{CaConfig, CertPaths};

type Result<T = Value> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[arg(long, global = true, env = "WORKSHOP_STATE_DIR")]
    state_dir: Option<PathBuf>,
    #[arg(
        long,
        global = true,
        env = "WORKSHOP_API_URL",
        default_value = "https://workshop.perish"
    )]
    api_url: String,
    #[arg(
        long,
        global = true,
        env = "WORKSHOP_LEASE_TOKEN",
        hide_env_values = true
    )]
    token: Option<String>,
    #[arg(long, global = true, env = "WORKSHOP_CA_CERT")]
    ca_cert: Option<PathBuf>,
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Action,
}
#[derive(Subcommand)]
enum Action {
    Health,
    Setup {
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        codesign_only: bool,
    },
    Teardown {
        #[arg(long)]
        dry_run: bool,
    },
    #[command(subcommand)]
    Ca(system::Ca),
    #[command(subcommand)]
    Daemon(daemon::Daemon),
    Open {
        #[arg(long, alias = "print")]
        no_open: bool,
    },
    #[command(subcommand)]
    Harness(Harness),
    #[command(subcommand)]
    Provider(Provider),
    #[command(subcommand)]
    Template(Template),
    #[command(subcommand)]
    Group(Group),
    #[command(subcommand)]
    People(commands::group::people::People),
    #[command(subcommand)]
    Alert(commands::group::alert::Alert),
    Org,
    Identity,
    #[command(subcommand)]
    Charter(Charter),
    #[command(subcommand)]
    Secretary(Secretary),
    #[command(subcommand)]
    Agent(Agent),
    #[command(subcommand)]
    Board(Board),
    Report(Report),
    #[command(subcommand)]
    Signal(Signal),
    #[command(subcommand)]
    Interact(Interact),
    Browser {
        #[arg(long, global = true)]
        profile: Option<String>,
        #[arg(long, global = true)]
        hijack_operator_browser: bool,
        #[command(subcommand)]
        command: Browser,
    },
    Gui {
        #[arg(long)]
        platform: Option<String>,
        #[arg(long)]
        session: Option<String>,
        #[command(subcommand)]
        command: commands::gui::Command,
    },
    #[command(subcommand)]
    Channel(Channel),
    #[command(subcommand)]
    Task(Task),
    #[command(subcommand)]
    Material(Material),
    #[command(subcommand)]
    Project(Project),
    Scout(commands::project::Scout),
    #[command(subcommand)]
    Item(Item),
    #[command(subcommand)]
    Checkout(Checkout),
    Dispatch(project::Dispatch),
    Settle(project::Settle),
    Integrate(project::Integrate),
    Dashboard {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Option<Uuid>,
        #[arg(long, value_enum)]
        window: Option<Window>,
        #[arg(long)]
        global: bool,
    },
    Quota {
        #[arg(long)]
        refresh: bool,
        #[arg(long)]
        history: bool,
        #[arg(long, default_value = "50")]
        limit: usize,
        #[arg(long)]
        since: Option<String>,
    },
    Telemetry {
        #[arg(long, value_enum, default_value = "7d")]
        window: Window,
        #[arg(long)]
        surface: Option<String>,
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Option<Uuid>,
    },
    #[command(subcommand)]
    Preferences(commands::group::preferences::Preferences),
    #[command(subcommand)]
    Timer(commands::group::timer::Timer),
    #[command(subcommand)]
    Workspace(workspace::Workspace),
    #[command(subcommand)]
    Hook(Hook),
    Publish(publish::Publish),
}
#[derive(Clone, Copy, ValueEnum)]
enum Window {
    #[value(name = "24h")]
    Day,
    #[value(name = "7d")]
    Week,
    #[value(name = "30d")]
    Month,
    #[value(name = "all")]
    All,
}
impl Window {
    fn as_str(self) -> &'static str {
        match self {
            Window::Day => "24h",
            Window::Week => "7d",
            Window::Month => "30d",
            Window::All => "all",
        }
    }
}
#[derive(Subcommand)]
enum Hook {
    DenyDelegation,
}

fn main() {
    let cli = Cli::parse();
    if matches!(cli.cmd, Action::Hook(_)) {
        let (done, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
            let _ = done.send(());
        });
        let _ = wait.recv_timeout(std::time::Duration::from_millis(10));
        emit(
            r#"{"decision":"deny","reason":"Workshop coordinates through CLI only. Use workshop board post, workshop task, and workshop material, then end your turn when waiting on a reply."}"#,
        );
        return;
    }
    match run(&cli) {
        Ok(value) if cli.json => emit(&format!("{value}")),
        Ok(value) => {
            if let Some(s) = value.as_str() {
                emit(s)
            } else {
                emit(&format!("{value:#}"))
            }
        }
        Err(e) => {
            if cli.json {
                eprintln!("{}", json!({"error":e.to_string()}))
            } else {
                eprintln!("{e}")
            }
            std::process::exit(1)
        }
    }
}
fn emit(text: &str) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let done = out
        .write_all(text.as_bytes())
        .and_then(|_| out.write_all(b"\n"))
        .and_then(|_| out.flush());
    if let Err(err) = done {
        if err.kind() == std::io::ErrorKind::BrokenPipe {
            std::process::exit(0)
        }
        eprintln!("{err}");
        std::process::exit(1)
    }
}
#[tokio::main(flavor = "current_thread")]
async fn run(cli: &Cli) -> Result {
    use Action::*;
    let dir = cli
        .state_dir
        .clone()
        .or_else(|| env::home_dir().map(|p| p.join(".local/state/workshop")))
        .ok_or("missing state directory")?;
    let dir = std::path::absolute(dir)?;
    match &cli.cmd {
        Health => Ok(json!("ready")),
        Setup {
            dry_run,
            codesign_only,
        } => system::configure(&dir, true, *dry_run, *codesign_only),
        Teardown { dry_run } => system::configure(&dir, false, *dry_run, false),
        Ca(action) => system::ca(&dir, action),
        Daemon(action) => daemon::execute(cli, &dir, action).await,
        Workspace(action) => workspace::execute(action),
        Publish(action) => publish::execute(action).await,
        Open { no_open } => open_browser(cli, *no_open),
        Browser {
            profile: None,
            hijack_operator_browser: _,
            command: commands::Browser::Setup { no_open },
        } => commands::browser::setup(&dir, &cli.api_url, *no_open),
        Browser {
            profile: None,
            hijack_operator_browser: _,
            command: commands::Browser::Profile(profile),
        } => commands::browser::profile(&dir, profile),
        Browser {
            profile: Some(name),
            hijack_operator_browser,
            command,
        } => execute_profiled_browser(cli, &dir, name, command, *hijack_operator_browser).await,
        Browser {
            profile: None,
            hijack_operator_browser,
            command,
        } => execute_browser(cli, &dir, command, None, *hijack_operator_browser).await,
        Dispatch(args) => project::execute_dispatch(&client::Client::new(cli, &dir)?, args).await,
        Settle(args) => project::execute_settle(&client::Client::new(cli, &dir)?, args).await,
        Integrate(args) => project::execute_integrate(&client::Client::new(cli, &dir)?, args).await,
        Org => commands::group::org::execute_org(&client::Client::new(cli, &dir)?, cli.json).await,
        Identity => {
            commands::group::org::execute_identity(&client::Client::new(cli, &dir)?, cli.json).await
        }
        _ => commands::execute(&client::Client::new(cli, &dir)?, &cli.cmd).await,
    }
}
fn setup_browser(dir: &Path, url: &str, no_open: bool) -> Result {
    commands::browser::setup(dir, url, no_open)
}
async fn execute_browser(
    cli: &Cli,
    dir: &Path,
    command: &commands::Browser,
    profile: Option<&str>,
    hijack_operator_browser: bool,
) -> Result {
    let agent = cli.token.as_deref().is_some_and(|token| !token.is_empty());
    commands::browser::execute_guarded(
        &client::Client::new(cli, dir)?,
        command,
        profile,
        hijack_operator_browser,
        agent,
    )
    .await
}
async fn execute_profiled_browser(
    cli: &Cli,
    dir: &Path,
    name: &str,
    command: &commands::Browser,
    hijack_operator_browser: bool,
) -> Result {
    commands::browser::preflight(dir, name)?;
    match command {
        commands::Browser::Setup { no_open } => setup_browser(dir, &cli.api_url, *no_open),
        commands::Browser::Profile(profile) => commands::browser::profile(dir, profile),
        command => execute_browser(cli, dir, command, Some(name), hijack_operator_browser).await,
    }
}
fn open_browser(cli: &Cli, no_open: bool) -> Result {
    let url = cli.api_url.trim_end_matches('/');
    if !no_open && !cli.json {
        let ok = Command::new("/usr/bin/open").arg(url).status()?.success();
        if !ok {
            eprintln!("Could not open browser");
        }
    }
    if cli.json {
        Ok(json!({"url": url}))
    } else {
        Ok(json!(url))
    }
}

#[cfg(test)]
mod markdown_args_tests {
    use super::Cli;
    use clap::Parser;

    #[test]
    fn accepts_markdown_values_starting_with_hyphens() {
        let id = "00000000-0000-0000-0000-000000000001";
        for args in [
            vec![
                "workshop",
                "group",
                "update",
                "--group",
                id,
                "--bylaws",
                "- item 1\n- item 2",
                "--scope",
                "- scope",
                "--goal",
                "- goal",
            ],
            vec!["workshop", "charter", "set", "--body", "- rule 1\n- rule 2"],
            vec![
                "workshop",
                "secretary",
                "dispatch",
                "--to",
                id,
                "--summary",
                "- summary",
                "--body",
                "- body 1\n- body 2",
            ],
            vec![
                "workshop",
                "board",
                "post",
                "--group",
                id,
                "--body",
                "- note 1\n- note 2",
            ],
            vec!["workshop", "org"],
            vec!["workshop", "org", "--json"],
            vec!["workshop", "identity"],
            vec!["workshop", "identity", "--json"],
            vec![
                "workshop", "alert", "list", "--state", "firing", "--limit", "10",
            ],
            vec!["workshop", "alert", "show", id],
            vec!["workshop", "alert", "resolve", id, "--reason", "- resolved"],
        ] {
            Cli::try_parse_from(args).unwrap();
        }
    }
}
