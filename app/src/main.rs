mod console;
#[allow(dead_code)]
mod original;

use std::ffi::OsString;

fn main() {
    original::report_fallbacks();
    let argv: Vec<OsString> = std::env::args_os().collect();
    let args: Vec<String> = argv
        .iter()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    std::process::exit(console::run(&args));
}
