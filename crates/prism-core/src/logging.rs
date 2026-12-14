use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Error = 1,
    Warn = 2,
    Info = 3,
    Debug = 4,
}

impl LogLevel {
    fn label(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN ",
            Self::Info => "INFO ",
            Self::Debug => "DEBUG",
        }
    }
}

struct LoggerState {
    component: String,
    min_level: LogLevel,
    file: Option<File>,
}

static LOGGER: OnceLock<Mutex<LoggerState>> = OnceLock::new();

/// Initializes bounded file + stderr logging under `%LOCALAPPDATA%\PRISM\logs`.
pub fn init_logger(component: &str, log_dir: Option<PathBuf>, min_level: LogLevel) {
    let file = log_dir.and_then(|dir| {
        if fs::create_dir_all(&dir).is_err() {
            return None;
        }
        let path = dir.join(format!("{component}.log"));
        // Rotate if previous log exceeds 2 MiB to keep disk usage bounded.
        if let Ok(meta) = fs::metadata(&path) {
            if meta.len() > 2 * 1024 * 1024 {
                let backup = dir.join(format!("{component}.prev.log"));
                let _ = fs::remove_file(&backup);
                let _ = fs::rename(&path, &backup);
            }
        }
        OpenOptions::new().create(true).append(true).open(path).ok()
    });

    let _ = LOGGER.set(Mutex::new(LoggerState {
        component: component.to_string(),
        min_level,
        file,
    }));
}

pub fn log(level: LogLevel, message: &str) {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    if let Some(lock) = LOGGER.get() {
        if let Ok(mut guard) = lock.lock() {
            if level > guard.min_level {
                return;
            }
            let line = format!("[{ts}][{}][{}] {message}\n", guard.component, level.label());
            if let Some(f) = guard.file.as_mut() {
                let _ = f.write_all(line.as_bytes());
            }
            #[cfg(debug_assertions)]
            {
                let _ = std::io::stderr().write_all(line.as_bytes());
            }
            return;
        }
    }

    #[cfg(debug_assertions)]
    {
        let _ = std::io::stderr()
            .write_all(format!("[{ts}][{}] {message}\n", level.label()).as_bytes());
    }
}

#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => {
        $crate::logging::log($crate::logging::LogLevel::Error, &format!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => {
        $crate::logging::log($crate::logging::LogLevel::Warn, &format!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => {
        $crate::logging::log($crate::logging::LogLevel::Info, &format!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => {
        $crate::logging::log($crate::logging::LogLevel::Debug, &format!($($arg)*))
    };
}
