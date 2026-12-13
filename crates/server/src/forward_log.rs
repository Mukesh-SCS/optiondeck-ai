//! Persistent forward-testing decision log (append-only JSONL).

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{Datelike, Utc};
use parking_lot::Mutex;
use serde_json::{json, Value};
use tracing::warn;

pub struct ForwardTestLog {
    dir: PathBuf,
    guard: Mutex<()>,
}

impl ForwardTestLog {
    pub fn open(data_dir: &Path) -> Self {
        let dir = data_dir.join("forward_test");
        let _ = std::fs::create_dir_all(&dir);
        Self {
            dir,
            guard: Mutex::new(()),
        }
    }

    fn path_today(&self) -> PathBuf {
        let now = Utc::now();
        self.dir.join(format!(
            "session-{}-{:02}-{:02}.jsonl",
            now.year(),
            now.month(),
            now.day()
        ))
    }

    pub fn append(&self, event_type: &str, payload: Value) {
        let _g = self.guard.lock();
        let path = self.path_today();
        let line = json!({
            "ts": Utc::now().to_rfc3339(),
            "type": event_type,
            "payload": payload,
        });
        match OpenOptions::new().create(true).append(true).open(&path) {
            Ok(mut f) => {
                if let Err(e) = writeln!(f, "{line}") {
                    warn!(error = %e, "forward_test log write failed");
                }
            }
            Err(e) => warn!(error = %e, path = %path.display(), "forward_test log open failed"),
        }
    }

    pub fn path_hint(&self) -> String {
        self.path_today().display().to_string()
    }
}

/// Touch helper so File type stays available for future rotation hooks.
#[allow(dead_code)]
fn _ensure_file(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}
