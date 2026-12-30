//! Port of `Klocman.LogWriter` (`LogWriter.cs`).
//!
//! The C# implementation redirects `Console.Out`, `Console.Error` and trace
//! listeners at the process level. A library crate cannot replace Rust's
//! process stdout hooks, so this port exposes the file writer and the global
//! current logger; callers write messages through `write_message_to_log`.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::extensions::ExceptionInfo;

const LOG_SIZE_LIMIT: u64 = 1024 * 100;
const SEPARATOR: &str = "--------------------------------------------------";
const NEWLINE: &str = "\r\n";

struct LogState {
    file: Option<File>,
    disposed: bool,
}

/// Thread-safe, cloneable handle to a log file. Clones share the same file and
/// disposal flag, mirroring the reference semantics of the C# class.
#[derive(Clone)]
pub struct LogWriter {
    path: PathBuf,
    state: Arc<Mutex<LogState>>,
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn utc_hms() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let seconds_of_day = seconds % 86_400;
    let hours = seconds_of_day / 3600;
    let minutes = (seconds_of_day % 3600) / 60;
    let seconds = seconds_of_day % 60;
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

impl LogWriter {
    /// Opens or creates `path` in append mode as UTF-8 without writing a BOM.
    pub fn new(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        Ok(Self {
            path,
            state: Arc::new(Mutex::new(LogState {
                file: Some(file),
                disposed: false,
            })),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_disposed(&self) -> bool {
        lock_unpoisoned(&self.state).disposed
    }

    /// Writes the 50-dash separator line without a timestamp, like `WriteSeparator`.
    pub fn write_separator(&self) -> io::Result<()> {
        let mut state = lock_unpoisoned(&self.state);
        if state.disposed {
            return Ok(());
        }
        let Some(file) = state.file.as_mut() else {
            return Ok(());
        };
        file.write_all(SEPARATOR.as_bytes())?;
        file.write_all(NEWLINE.as_bytes())
    }

    /// Writes a UTC-timestamped line (`HH:MM:SS - value`) and flushes it.
    pub fn write_line(&self, value: &str) -> io::Result<()> {
        let mut state = lock_unpoisoned(&self.state);
        if state.disposed {
            return Ok(());
        }
        let Some(file) = state.file.as_mut() else {
            return Ok(());
        };
        let line = format!("{} - {}{}", utc_hms(), value, NEWLINE);
        file.write_all(line.as_bytes())?;
        file.flush()
    }

    /// Mirrors `Dispose`: marks the writer disposed and closes the file.
    pub fn dispose(&self) {
        let mut state = lock_unpoisoned(&self.state);
        if !state.disposed {
            state.disposed = true;
            state.file.take();
        }
    }

    /// Starts logging to `path`, rotating files larger than 100 KB, writes the
    /// separator and `Application startup`, and installs the global logger.
    pub fn start_logging(path: impl AsRef<Path>) -> io::Result<LogWriter> {
        let path = path.as_ref();

        // C# disposes the previous logger before attempting to start the new one.
        let previous = {
            let mut current = lock_unpoisoned(current_logger_slot());
            current.take()
        };
        if let Some(previous) = previous {
            previous.dispose();
        }

        match fs::metadata(path) {
            Ok(metadata) => {
                if metadata.is_file() && metadata.len() > LOG_SIZE_LIMIT {
                    fs::remove_file(path)?;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }

        let writer = LogWriter::new(path)?;
        writer.write_separator()?;
        writer.write_line("Application startup")?;

        {
            let mut current = lock_unpoisoned(current_logger_slot());
            *current = Some(writer.clone());
        }

        Ok(writer)
    }

    /// Writes a message through the current global logger. If logging has not
    /// been started, there is no assembly-derived fallback path in Rust, so the
    /// call succeeds without touching disk.
    pub fn write_message_to_log(message: &str) -> io::Result<()> {
        let logger = {
            let current = lock_unpoisoned(current_logger_slot());
            current.clone()
        };
        if let Some(logger) = logger {
            logger.write_line(message)
        } else {
            Ok(())
        }
    }

    /// Writes `exception.ToDotNetString()` through the global logger.
    pub fn write_exception_to_log(exception: &ExceptionInfo) -> io::Result<()> {
        Self::write_message_to_log(&exception.to_dotnet_string())
    }

    /// Returns a clone of the global logger, if logging is active.
    pub fn current_logger() -> Option<LogWriter> {
        lock_unpoisoned(current_logger_slot()).clone()
    }

    /// Disposes and clears the global logger.
    pub fn stop_logging() {
        let previous = {
            let mut current = lock_unpoisoned(current_logger_slot());
            current.take()
        };
        if let Some(previous) = previous {
            previous.dispose();
        }
    }
}

static CURRENT_LOGGER: Mutex<Option<LogWriter>> = Mutex::new(None);

fn current_logger_slot() -> &'static Mutex<Option<LogWriter>> {
    &CURRENT_LOGGER
}

/// Free-function aliases matching the C# static methods on `LogWriter`.
pub fn start_logging(path: impl AsRef<Path>) -> io::Result<LogWriter> {
    LogWriter::start_logging(path)
}

pub fn write_message_to_log(message: &str) -> io::Result<()> {
    LogWriter::write_message_to_log(message)
}

pub fn write_exception_to_log(exception: &ExceptionInfo) -> io::Result<()> {
    LogWriter::write_exception_to_log(exception)
}

pub fn stop_logging() {
    LogWriter::stop_logging()
}

/// Builds `<assembly location without .exe/.dll>.log`, matching
/// `CreateLogFilenameForAssembly` for callers that have a binary path.
pub fn log_filename_for_binary(binary_path: impl AsRef<Path>) -> PathBuf {
    let path = binary_path.as_ref();
    let text = path.to_string_lossy();
    let lowered = text.to_ascii_lowercase();
    let stem = if lowered.ends_with(".exe") || lowered.ends_with(".dll") {
        &text[..text.len() - 4]
    } else {
        &text[..]
    };
    PathBuf::from(format!("{stem}.log"))
}
