use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::Serialize;

#[derive(Default)]
struct TraceSink {
    path: Option<PathBuf>,
}

static TRACE_SINK: OnceLock<Mutex<TraceSink>> = OnceLock::new();

fn sink() -> &'static Mutex<TraceSink> {
    TRACE_SINK.get_or_init(|| Mutex::new(TraceSink::default()))
}

pub fn is_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("PODSPAL_DEBUG_BLE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

pub fn init_trace_file(config_dir: &Path) -> Option<PathBuf> {
    if !is_enabled() {
        return None;
    }
    let _ = fs::create_dir_all(config_dir);
    let path = config_dir.join("ble_trace.jsonl");
    // Rotate previous trace > 2 MB so file stays crisp for inspection.
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 2 * 1024 * 1024 {
            let backup = config_dir.join("ble_trace.prev.jsonl");
            let _ = fs::rename(&path, backup);
        }
    }
    if let Ok(mut guard) = sink().lock() {
        guard.path = Some(path.clone());
    }
    Some(path)
}

pub fn record<T: Serialize>(event: &T) {
    if !is_enabled() {
        return;
    }
    let Ok(line) = serde_json::to_string(event) else {
        return;
    };
    let Ok(guard) = sink().lock() else {
        return;
    };
    let Some(path) = guard.path.as_ref() else {
        return;
    };
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

pub fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02X}");
    }
    s
}
