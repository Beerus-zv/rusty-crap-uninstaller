//! Port of `SteamHelper.SteamInstallation` (`SteamInstallation.cs`).

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;

use crate::misc;

pub struct SteamInstallation {
    installation_directory: Option<String>,
    steam_apps_locations: Option<Vec<String>>,
    main_executable_filename: Option<String>,
}

impl SteamInstallation {
    /// `SteamInstallation.Instance` — lazily constructed, never errors on its own.
    pub fn instance() -> Self {
        let installation_directory = find_steam_installation_location();
        let main_executable_filename = installation_directory.as_ref().map(|dir| {
            Path::new(dir)
                .join("Steam.exe")
                .to_string_lossy()
                .into_owned()
        });
        Self {
            installation_directory,
            steam_apps_locations: None,
            main_executable_filename,
        }
    }

    pub fn installation_directory(&self) -> Option<&str> {
        self.installation_directory.as_deref()
    }

    pub fn main_executable_filename(&self) -> Option<&str> {
        self.main_executable_filename.as_deref()
    }

    /// `SteamAppsLocations`: lazily computed on first access.
    pub fn steam_apps_locations(&mut self) -> Vec<String> {
        if self.steam_apps_locations.is_none() {
            let dir = self.installation_directory.clone().unwrap_or_default();
            self.steam_apps_locations = Some(find_steam_apps_locations(&dir));
        }
        self.steam_apps_locations.clone().unwrap_or_default()
    }
}

fn find_steam_apps_locations(installation_directory: &str) -> Vec<String> {
    let base = Path::new(installation_directory);
    let mut locations: Vec<String> = vec![base.join("SteamApps").to_string_lossy().into_owned()];

    for rel in ["config\\libraryfolders.vdf", "SteamApps\\libraryfolders.vdf"] {
        let vdf_path = base.join(rel);
        if !vdf_path.is_file() {
            continue;
        }
        let Ok(text) = fs::read_to_string(&vdf_path) else {
            continue;
        };
        for line in text.lines() {
            let pieces: Vec<&str> = line
                .split('"')
                .filter(|p| !p.trim().is_empty())
                .collect();
            if pieces.len() != 2 {
                continue;
            }
            if pieces[0] == "path" {
                let escaped = pieces[1].replace("\\\\", "\\");
                let path = Path::new(&escaped).join("steamapps");
                locations.push(path.to_string_lossy().into_owned());
            }
        }
    }

    // Distinct(CurrentCultureIgnoreCase) then Where(Directory.Exists).
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for loc in locations {
        let key = loc.to_lowercase();
        if seen.insert(key) && Path::new(&loc).is_dir() {
            out.push(loc);
        }
    }
    out
}

fn read_string_value(key_path: &str, value_name: Option<&str>) -> Option<String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm.open_subkey_with_flags(key_path, KEY_READ).ok()?;
    let name = value_name.unwrap_or("");
    let raw = key.get_raw_value(name).ok()?;
    let reg_type = raw.vtype;
    // RegistryValueKind.String (1) / ExpandString (2)
    let v = if reg_type == winreg::enums::REG_SZ || reg_type == winreg::enums::REG_EXPAND_SZ {
        let mut units: Vec<u16> = raw
            .bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        while units.last() == Some(&0) {
            units.pop();
        }
        String::from_utf16_lossy(&units)
    } else {
        return None;
    };
    Some(v)
}

fn find_steam_installation_location() -> Option<String> {
    for key_path in [
        "SOFTWARE\\Valve\\Steam",
        "SOFTWARE\\WOW6432Node\\Valve\\Steam",
    ] {
        if let Some(path) = read_string_value(key_path, Some("InstallPath")) {
            if Path::new(&path).is_dir() {
                return Some(path);
            }
        }
    }

    // Fallback via the steam:// protocol handler.
    if let Some(command) = read_string_value("SOFTWARE\\Classes\\steam\\Shell\\Open\\Command", None) {
        if let Ok((file, _args)) = misc::separate_args_from_command(Some(&command)) {
            if let Some(parent) = Path::new(&file).parent() {
                let path = parent.to_string_lossy().into_owned();
                if !path.is_empty() && Path::new(&path).is_dir() {
                    return Some(path);
                }
            }
        }
    }
    None
}

