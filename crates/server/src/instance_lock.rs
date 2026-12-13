//! Process-owned exclusive lock (released automatically on crash).

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

use fs2::FileExt;

pub struct InstanceLock {
    file: std::fs::File,
    path: PathBuf,
}

impl InstanceLock {
    pub fn acquire(data_dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
        let path = data_dir.join("optiondesk.lock");
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| format!("cannot open instance lock {path:?}: {e}"))?;
        file.try_lock_exclusive()
            .map_err(|_| {
                format!(
                    "Another OptionDesk AI instance is already running (lock {}). \
                     If you are sure no other process is alive, delete the lock after confirming via Task Manager.",
                    path.display()
                )
            })?;
        let _ = std::fs::write(
            data_dir.join("optiondesk.pid"),
            format!("{}\n", std::process::id()),
        );
        Ok(Self { file, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
        // Do not delete lock file — next process reuses and try_locks.
        // PID file is advisory only.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusive_lock_blocks_second() {
        let dir = tempfile::tempdir().unwrap();
        let a = InstanceLock::acquire(dir.path()).unwrap();
        let b = InstanceLock::acquire(dir.path());
        assert!(b.is_err());
        drop(a);
        let c = InstanceLock::acquire(dir.path());
        assert!(c.is_ok());
    }
}
