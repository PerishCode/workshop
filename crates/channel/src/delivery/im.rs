use crate::{ChannelError, Result};

pub fn validate_upload(bytes: &[u8]) -> Result<()> {
    if bytes.len() > 10 * 1024 * 1024 {
        return Err(ChannelError::Protocol("media exceeds 10 MiB".into()));
    }
    Ok(())
}
