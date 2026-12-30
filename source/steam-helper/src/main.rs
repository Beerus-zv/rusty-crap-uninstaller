//! Port of `SteamHelper.Program` (`Program.cs`).

mod misc;
mod steam_application_info;
mod steam_installation;
mod steam_uninstaller;

use helper_tools::console;
use helper_tools::result_win32::ResultWin32;
use steam_application_info::SteamApplicationInfo;
use steam_installation::SteamInstallation;
use steam_uninstaller::{uninstall_steam_app, UninstallError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QueryType {
    None,
    Uninstall,
    GetInfo,
    List,
    SteamDir,
}

struct Args {
    query_type: QueryType,
    silent_switch: bool,
    info_switch: bool,
    app_id: i32,
}

fn process_commandline_arguments<I: IntoIterator<Item = String>>(args: I) -> Result<Args, String> {
    let mut out = Args {
        query_type: QueryType::None,
        silent_switch: false,
        info_switch: false,
        app_id: 0,
    };
    for arg in args {
        match arg.to_lowercase().as_str() {
            "u" | "uninstall" => {
                if out.query_type != QueryType::None {
                    return Err("Multiple commands specified".into());
                }
                out.query_type = QueryType::Uninstall;
            }
            "i" | "info" => {
                if out.query_type != QueryType::None {
                    return Err("Multiple commands specified".into());
                }
                out.query_type = QueryType::GetInfo;
            }
            "/i" | "/info" => {
                if out.query_type != QueryType::List {
                    return Err("/info must follow the list command".into());
                }
                out.info_switch = true;
            }
            "/s" | "/silent" => {
                if out.query_type != QueryType::Uninstall {
                    return Err("/silent must follow the uninstall command".into());
                }
                out.silent_switch = true;
            }
            "l" | "list" => {
                if out.query_type != QueryType::None {
                    return Err("Multiple commands specified".into());
                }
                out.query_type = QueryType::List;
            }
            "steam" => {
                if out.query_type != QueryType::None {
                    return Err("Multiple commands specified".into());
                }
                out.query_type = QueryType::SteamDir;
            }
            _ => {
                if out.app_id != 0 {
                    return Err("Multiple AppIDs specified".into());
                }
                match arg.trim().parse::<i32>() {
                    Ok(v) => out.app_id = v,
                    Err(_) => return Err(format!("Unknown argument: {arg}")),
                }
            }
        }
    }

    if out.query_type == QueryType::None {
        return Err("No commands specified".into());
    }
    if out.query_type != QueryType::List
        && out.query_type != QueryType::SteamDir
        && out.app_id == 0
    {
        return Err("No AppID specified".into());
    }
    Ok(out)
}

fn run(args: &Args) -> Result<(), UninstallError> {
    match args.query_type {
        QueryType::GetInfo => {
            let app_info = SteamApplicationInfo::from_app_id(args.app_id)
                .map_err(UninstallError::Other)?;
            for (name, value) in app_info.properties() {
                let display = value.unwrap_or_else(|| "N/A".to_string());
                console::write_line(&format!("{name} - {display}"));
            }
        }
        QueryType::Uninstall => {
            let app_info = SteamApplicationInfo::from_app_id(args.app_id)
                .map_err(UninstallError::Other)?;
            uninstall_steam_app(&app_info, args.silent_switch)?;
        }
        QueryType::List => {
            let mut installation = SteamInstallation::instance();
            let locations = installation.steam_apps_locations();
            if !args.info_switch {
                let mut ids: Vec<i32> = Vec::new();
                for loc in &locations {
                    for file in manifest_files(loc)? {
                        let stem = file
                            .file_name()
                            .and_then(|n| n.to_str())
                            .map(|n| match n.rfind('.') {
                                Some(i) => &n[..i],
                                None => n,
                            })
                            .unwrap_or("");
                        let rest: String = stem.chars().skip(12).collect();
                        if let Ok(num) = rest.parse::<i32>() {
                            ids.push(num);
                        }
                    }
                }
                ids.sort();
                ids.dedup();
                for id in ids {
                    console::write_line(&id.to_string());
                }
            } else {
                let mut infos: Vec<SteamApplicationInfo> = Vec::new();
                for loc in &locations {
                    for file in manifest_files(loc)? {
                        if let Some(info) = SteamApplicationInfo::from_app_manifest(&file, loc)
                            .map_err(UninstallError::Other)?
                        {
                            infos.push(info);
                        }
                    }
                }
                infos.sort_by_key(|i| i.app_id);
                for info in &infos {
                    let out = console_output(info);
                    console::write_line(&out);
                }
            }
        }
        QueryType::SteamDir => {
            let installation = SteamInstallation::instance();
            console::write_line(installation.installation_directory().unwrap_or(""));
        }
        QueryType::None => unreachable!("validated during argument parsing"),
    }
    Ok(())
}

fn manifest_files(dir: &str) -> Result<Vec<std::path::PathBuf>, UninstallError> {
    use std::fs;
    let rd = fs::read_dir(dir).map_err(|e| UninstallError::Other(e.to_string()))?;
    let mut out = Vec::new();
    for entry in rd {
        let entry = entry.map_err(|e| UninstallError::Other(e.to_string()))?;
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let lower = name.to_lowercase();
        if lower.starts_with("appmanifest_") && lower.ends_with(".acf") {
            out.push(p);
        }
    }
    out.sort_by(|a, b| {
        let an = a.file_name().and_then(|n| n.to_str()).unwrap_or("").to_uppercase();
        let bn = b.file_name().and_then(|n| n.to_str()).unwrap_or("").to_uppercase();
        an.cmp(&bn)
    });
    Ok(out)
}

/// `HelperTools.ObjectToConsoleOutput(applicationInfo)` over the C# property order.
fn console_output(info: &SteamApplicationInfo) -> String {
    let pairs: Vec<(String, helper_tools::ConsoleValue)> = info
        .properties()
        .into_iter()
        .map(|(k, v)| {
            (
                k.to_string(),
                match v {
                    Some(s) => helper_tools::ConsoleValue::String(s),
                    None => helper_tools::ConsoleValue::Null,
                },
            )
        })
        .collect();
    helper_tools::key_value_list_to_console_output(&pairs).unwrap_or_default()
}

fn log_exception(message: &str) {
    let _ = helper_tools::log_writer::write_message_to_log(message);
}

fn main() {
    helper_tools::setup_encoding();
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let code = match process_commandline_arguments(raw_args) {
        Err(msg) => {
            log_exception(&format!("System.FormatException: {msg}"));
            ResultWin32::ERROR_BAD_ARGUMENTS.0
        }
        Ok(args) => match run(&args) {
            Ok(()) => ResultWin32::ERROR_SUCCESS.0,
            Err(UninstallError::Canceled) => ResultWin32::ERROR_CANCELLED.0,
            Err(UninstallError::Other(msg)) => {
                log_exception(&format!("System.Exception: {msg}"));
                ResultWin32::ERROR_UNEXP_NET_ERR.0
            }
        },
    };
    std::process::exit(code);
}
