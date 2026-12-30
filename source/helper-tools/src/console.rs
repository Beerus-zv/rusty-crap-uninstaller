//! UTF-16LE console output matching the C# helpers after
//! `HelperTools.SetupEncoding()` sets `Console.OutputEncoding = Encoding.Unicode`.
//!
//! .NET writes UTF-16LE to a redirected stdout; the engine's helper reader
//! decodes raw UTF-16LE units, so no BOM is emitted here.

use std::io::{self, Write};

/// Encode `text` as UTF-16LE bytes and write them to stdout without a newline.
pub fn write(text: &str) {
    let mut bytes = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let mut out = io::stdout().lock();
    let _ = out.write_all(&bytes);
    let _ = out.flush();
}

/// Write `text` followed by `\r\n` (matching `Console.WriteLine`).
pub fn write_line(text: &str) {
    let mut bytes = Vec::with_capacity(text.len() * 2 + 2);
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes.extend_from_slice(&[b'\r', 0, b'\n', 0]);
    let mut out = io::stdout().lock();
    let _ = out.write_all(&bytes);
    let _ = out.flush();
}

/// Write an empty line.
pub fn write_empty_line() {
    write_line("");
}

/// `Console.WriteLine(format, args)` equivalent.
pub fn write_line_fmt(args: std::fmt::Arguments<'_>) {
    write_line(&args.to_string());
}
