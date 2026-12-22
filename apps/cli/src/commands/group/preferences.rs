use super::*;

#[derive(Subcommand)]
pub enum Preferences {
    Show,
    Set {
        #[arg(long, value_enum)]
        theme: Theme,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
#[value(rename_all = "lowercase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

pub async fn execute(c: &Client, command: &Preferences) -> Result {
    match command {
        Preferences::Show => c.get("preferences").await,
        Preferences::Set { theme } => {
            c.patch(
                "preferences",
                json!({"theme": format!("{theme:?}").to_lowercase()}),
            )
            .await
        }
    }
}
