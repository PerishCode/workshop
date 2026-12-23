use super::*;
mod auth;
pub use auth::Auth;

#[derive(Subcommand)]
pub enum Feishu {
    #[command(subcommand)]
    Auth(Auth),
    #[command(subcommand)]
    Im(im::FeishuIm),
    #[command(subcommand)]
    Docs(office::Docs),
    #[command(subcommand)]
    Wiki(office::Wiki),
    #[command(subcommand)]
    Drive(office::Drive),
    #[command(subcommand)]
    Contact(office::Contact),
    #[command(subcommand)]
    Sheets(office::Sheets),
    #[command(subcommand)]
    Bitable(office::Bitable),
    #[command(subcommand)]
    Calendar(office::Calendar),
    #[command(subcommand)]
    Task(office::Task),
    #[command(subcommand)]
    Approval(office::Approval),
    Api(office::Api),
}

pub async fn execute(c: &Client, cmd: &Feishu) -> Result {
    match cmd {
        Feishu::Auth(a) => auth::execute(c, a).await,
        Feishu::Im(i) => im::execute_feishu(c, i).await,
        Feishu::Docs(d) => office::exec_docs(c, d).await,
        Feishu::Wiki(w) => office::exec_wiki(c, w).await,
        Feishu::Drive(d) => office::exec_drive(c, d).await,
        Feishu::Contact(x) => office::exec_contact(c, x).await,
        Feishu::Sheets(x) => office::exec_sheets(c, x).await,
        Feishu::Bitable(x) => office::exec_bitable(c, x).await,
        Feishu::Calendar(x) => office::exec_calendar(c, x).await,
        Feishu::Task(x) => office::exec_task(c, x).await,
        Feishu::Approval(x) => office::exec_approval(c, x).await,
        Feishu::Api(a) => office::exec_api(c, a).await,
    }
}
