use crate::{ChannelError, Result};
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use uuid::Uuid;
use zeroize::Zeroizing;

pub fn ensure_private_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(dir)?;
    }
    Ok(())
}

pub fn verify_private_mode(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(path)?.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(ChannelError::Permission(format!(
                "insecure permissions {:o} on {}",
                mode,
                path.display()
            )));
        }
    }
    Ok(())
}

fn open_private_temp(path: &Path) -> Result<fs::File> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        Ok(OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?)
    }
    #[cfg(not(unix))]
    {
        Ok(OpenOptions::new().write(true).create_new(true).open(path)?)
    }
}

fn temp_sibling(path: &Path) -> Result<PathBuf> {
    let parent = path
        .parent()
        .ok_or_else(|| ChannelError::Protocol("path has no parent directory".into()))?;
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or_else(|| ChannelError::Protocol("path has no file name".into()))?;
    Ok(parent.join(format!(".{name}.tmp.{}", Uuid::now_v7())))
}

pub struct PrivateFile {
    path: PathBuf,
}

impl PrivateFile {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn write_atomic(&self, bytes: &[u8]) -> Result<()> {
        let parent = self
            .path
            .parent()
            .ok_or_else(|| ChannelError::Protocol("missing parent dir".into()))?;
        ensure_private_dir(parent)?;
        let tmp = temp_sibling(&self.path)?;
        let write_result = (|| -> Result<()> {
            let mut file = open_private_temp(&tmp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        if let Err(err) = fs::rename(&tmp, &self.path) {
            let _ = fs::remove_file(&tmp);
            return Err(err.into());
        }
        Ok(())
    }

    pub fn create_if_absent(&self, bytes: &[u8]) -> Result<bool> {
        let parent = self
            .path
            .parent()
            .ok_or_else(|| ChannelError::Protocol("missing parent dir".into()))?;
        ensure_private_dir(parent)?;
        let tmp = temp_sibling(&self.path)?;
        let write_result = (|| -> Result<()> {
            let mut file = open_private_temp(&tmp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        let linked = fs::hard_link(&tmp, &self.path);
        let _ = fs::remove_file(&tmp);
        match linked {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(err) => Err(err.into()),
        }
    }

    pub fn read(&self) -> Result<Zeroizing<Vec<u8>>> {
        verify_private_mode(&self.path)?;
        Ok(Zeroizing::new(fs::read(&self.path)?))
    }

    pub fn remove(&self) -> Result<()> {
        if !self.path.exists() {
            return Ok(());
        }
        if let Ok(meta) = fs::metadata(&self.path) {
            let zeros = vec![0u8; (meta.len() as usize).min(65_536)];
            if let Ok(mut file) = OpenOptions::new().write(true).open(&self.path) {
                let _ = file.write_all(&zeros);
                let _ = file.sync_all();
            }
        }
        fs::remove_file(&self.path)?;
        Ok(())
    }
}
