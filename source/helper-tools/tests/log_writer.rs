use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use helper_tools::{
    ExceptionInfo, ExceptionKind, LogWriter, start_logging, stop_logging, write_exception_to_log,
    write_message_to_log,
};
use regex::Regex;

// The current logger is process-global, so tests in this file must not overlap.
static TEST_LOCK: Mutex<()> = Mutex::new(());
static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

fn lock() -> MutexGuard<'static, ()> {
    TEST_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn temp_dir(name: &str) -> PathBuf {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let count = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "helper-tools-log-{}-{}-{}-{}",
        std::process::id(),
        name,
        count,
        now
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn read_text(path: &Path) -> String {
    String::from_utf8(fs::read(path).unwrap()).unwrap()
}

fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

const SEPARATOR: &str = "--------------------------------------------------";

#[test]
fn start_logging_writes_header_without_bom_and_timestamps() {
    let _guard = lock();
    let dir = temp_dir("header");
    let path = dir.join("app.log");

    let writer = start_logging(&path).unwrap();
    assert_eq!(writer.path(), path);
    assert!(LogWriter::current_logger().is_some());
    assert!(!writer.is_disposed());

    let bytes = fs::read(&path).unwrap();
    assert!(
        !bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
        "log file must be UTF-8 without BOM"
    );
    let text = String::from_utf8(bytes).unwrap();

    let stamp = Regex::new(r"^\d{2}:\d{2}:\d{2} - Application startup$").unwrap();
    let mut lines = text.split("\r\n");
    let first = lines.next().unwrap();
    assert_eq!(first, SEPARATOR);
    assert_eq!(first.len(), 50);
    let second = lines.next().unwrap();
    assert!(stamp.is_match(second), "unexpected startup line: {second:?}");
    assert_eq!(text.matches("\r\n").count(), 2, "text was {text:?}");

    let line_stamp = Regex::new(r"^\d{2}:\d{2}:\d{2} - ").unwrap();
    write_message_to_log("hello world").unwrap();
    writer.write_line("direct line").unwrap();
    write_exception_to_log(&ExceptionInfo {
        kind: ExceptionKind::FileNotFound,
        message: Some("missing".to_owned()),
        hresult: 0x8007_0002u32 as i32,
    })
    .unwrap();

    let text = read_text(&path);
    let lines: Vec<&str> = text.split("\r\n").collect();
    // Five entries plus the trailing empty piece after the final CRLF.
    assert_eq!(lines.len(), 6, "text was {text:?}");
    assert_eq!(lines[0], SEPARATOR);
    assert!(stamp.is_match(lines[1]));
    assert!(lines[2].ends_with(" - hello world"));
    assert!(line_stamp.is_match(lines[2]));
    assert!(lines[3].ends_with(" - direct line"));
    assert!(line_stamp.is_match(lines[3]));
    assert!(lines[4].ends_with(" - System.IO.FileNotFoundException: missing"));
    assert!(line_stamp.is_match(lines[4]));
    assert_eq!(lines[5], "");

    stop_logging();
    assert!(LogWriter::current_logger().is_none());
    assert!(writer.is_disposed());

    // With no global logger, writing is a no-op that reports success.
    assert!(write_message_to_log("after stop").is_ok());
    assert_eq!(fs::read_to_string(&path).unwrap(), text);

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn logging_rotates_only_when_file_exceeds_100_kb() {
    let _guard = lock();

    // Exactly 102400 bytes is not over the limit; the file is kept and appended.
    let dir = temp_dir("exact-limit");
    let path = dir.join("exact.log");
    fs::write(&path, vec![b'x'; 1024 * 100]).unwrap();
    let writer = start_logging(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert_eq!(bytes[0], b'x');
    let tail = String::from_utf8(bytes[1024 * 100..].to_vec()).unwrap();
    assert!(tail.starts_with(&format!("{SEPARATOR}\r\n")));
    assert!(tail.contains(" - Application startup\r\n"));
    writer.dispose();
    stop_logging();
    fs::remove_dir_all(&dir).unwrap();

    // One byte over the limit is deleted and recreated fresh.
    let dir = temp_dir("over-limit");
    let path = dir.join("over.log");
    fs::write(&path, vec![b'y'; 1024 * 100 + 1]).unwrap();
    let writer = start_logging(&path).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(!bytes.starts_with(b"y"));
    assert_eq!(strip_bom(&bytes), bytes.as_slice());
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.starts_with(&format!("{SEPARATOR}\r\n")));
    assert!(text.contains(" - Application startup\r\n"));
    assert!(text.len() < 200);
    writer.dispose();
    stop_logging();
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn dispose_stops_all_further_writes_and_global_restart_disposes_previous() {
    let _guard = lock();
    let dir = temp_dir("dispose");
    let path = dir.join("manual.log");

    let writer = LogWriter::new(&path).unwrap();
    writer.write_line("first").unwrap();
    assert!(!writer.is_disposed());
    writer.dispose();
    assert!(writer.is_disposed());
    writer.write_line("second").unwrap();
    writer.write_separator().unwrap();
    let text = read_text(&path);
    assert!(text.ends_with(" - first\r\n"));
    assert!(!text.contains("second"));
    assert!(!text.contains(SEPARATOR));

    // Disposing again is harmless.
    writer.dispose();

    let first_path = dir.join("first.log");
    let second_path = dir.join("second.log");
    let first = start_logging(&first_path).unwrap();
    assert!(!first.is_disposed());
    let second = start_logging(&second_path).unwrap();
    assert!(first.is_disposed(), "starting a new logger disposes the old one");
    assert!(!second.is_disposed());
    assert_eq!(
        LogWriter::current_logger().map(|logger| logger.path().to_path_buf()),
        Some(second_path.clone())
    );

    write_message_to_log("routed to second").unwrap();
    let second_text = read_text(&second_path);
    assert!(second_text.contains(" - routed to second\r\n"));
    assert!(!read_text(&first_path).contains("routed to second"));

    stop_logging();
    assert!(second.is_disposed());
    assert!(LogWriter::current_logger().is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn new_appends_to_existing_file_utf8() {
    let dir = temp_dir("append");
    let path = dir.join("existing.log");
    fs::write(&path, "old line\r\n").unwrap();

    let writer = LogWriter::new(&path).unwrap();
    writer.write_line("naïve café – 日本語").unwrap();
    writer.dispose();

    let text = read_text(&path);
    assert!(text.starts_with("old line\r\n"));
    let last_line = text.strip_prefix("old line\r\n").unwrap();
    assert!(last_line.ends_with(" - naïve café – 日本語\r\n"));
    assert!(!text.as_bytes().starts_with(&[0xEF, 0xBB, 0xBF]));

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn log_filename_for_binary_matches_assembly_rule() {
    use helper_tools::log_filename_for_binary;

    assert_eq!(
        log_filename_for_binary("/tmp/app.exe"),
        PathBuf::from("/tmp/app.log")
    );
    assert_eq!(
        log_filename_for_binary("C:\\Tools\\Thing.DLL"),
        PathBuf::from("C:\\Tools\\Thing.log")
    );
    assert_eq!(
        log_filename_for_binary("C:\\Tools\\x.EXE"),
        PathBuf::from("C:\\Tools\\x.log")
    );
    assert_eq!(
        log_filename_for_binary("C:\\Tools\\noext"),
        PathBuf::from("C:\\Tools\\noext.log")
    );
    assert_eq!(
        log_filename_for_binary("C:\\Tools\\archive.log"),
        PathBuf::from("C:\\Tools\\archive.log.log")
    );
}
