#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Unsafe(&'static str),
    #[error("{0}")]
    Message(String),
    #[error("{0} failed with status {1}")]
    Command(String, std::process::ExitStatus),
}
pub type Result<T> = std::result::Result<T, WorkspaceError>;
pub(crate) fn ensure(ok: bool, message: &'static str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(WorkspaceError::Unsafe(message))
    }
}
