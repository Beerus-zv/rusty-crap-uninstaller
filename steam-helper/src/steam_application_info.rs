//! Port of `SteamHelper.SteamApplicationInfo` (`SteamApplicationInfo.cs`).

use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;
use std::sync::OnceLock;

use crate::steam_installation::SteamInstallation;

pub struct SteamApplicationInfo {
    pub app_id: i32,
    pub name: Option<String>,
    pub size_on_disk: Option<String>,
    pub uninstall_string: String,
    pub manifest_path: String,
    pub install_directory: Option<String>,
    pub download_directory: Option<String>,
    pub workshop_manifest_path: Option<String>,
    pub workshop_directory: Option<String>,
}

fn manifest_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"appmanifest_(\d+)\.acf").expect("static regex"))
}

fn combine(base: &str, part: &str) -> String {
    Path::new(base).join(part).to_string_lossy().into_owned()
}

fn manifest_matches(file_name: &str) -> bool {
    let lower = file_name.to_lowercase();
    lower.starts_with("appmanifest_") && lower.ends_with(".acf")
}

/// Sorted mirror of `Directory.GetFiles(dir, "appmanifest_*.acf")`.
fn get_manifest_files(dir: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if manifest_matches(name) {
            out.push(p);
        }
    }
    out.sort_by(|a, b| {
        let an = a.file_name().and_then(|n| n.to_str()).unwrap_or("").to_uppercase();
        let bn = b.file_name().and_then(|n| n.to_str()).unwrap_or("").to_uppercase();
        an.cmp(&bn)
    });
    out
}

fn get_matching_directories(dir: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        if p.file_name().and_then(|n| n.to_str()).map_or(false, |n| n.eq_ignore_ascii_case(name)) {
            out.push(p.to_string_lossy().into_owned());
        }
    }
    out.sort();
    out
}

fn single_or_default(v: Vec<String>) -> Result<Option<String>, String> {
    match v.len() {
        0 => Ok(None),
        1 => Ok(Some(v.into_iter().next().unwrap())),
        _ => Err("Sequence contains more than one matching element".to_string()),
    }
}

impl SteamApplicationInfo {
    /// `SteamApplicationInfo.FromAppManifest`
    pub fn from_app_manifest(manifest_file: &Path, containing_apps_dir: &str) -> Result<Option<Self>, String> {
        let Some(file_name) = manifest_file.file_name().and_then(|n| n.to_str()) else {
            return Ok(None);
        };
        let Some(caps) = manifest_regex().captures(file_name) else {
            return Ok(None);
        };
        let id_str = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        if id_str.is_empty() {
            return Ok(None);
        }
        let app_id: i32 = id_str
            .parse()
            .map_err(|_| format!("FormatException: {id_str}"))?;
        let manifest_full = manifest_file.to_string_lossy().into_owned();
        Ok(Some(Self::from_params(app_id, &manifest_full, containing_apps_dir)?))
    }

    /// `SteamApplicationInfo.FromAppId`
    pub fn from_app_id(app_id: i32) -> Result<Self, String> {
        let app_id_str = app_id.to_string();
        let mut installation = SteamInstallation::instance();
        let locations = installation.steam_apps_locations();

        let mut found: Option<(String, String)> = None;
        for loc in &locations {
            for manifest in get_manifest_files(loc) {
                let name = manifest
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                let stem = match name.rfind('.') {
                    Some(i) => &name[..i],
                    None => name,
                };
                let rest: String = stem.chars().skip(12).collect();
                if rest == app_id_str {
                    found = Some((
                        manifest.to_string_lossy().into_owned(),
                        loc.clone(),
                    ));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let Some((manifest_file, dir)) = found else {
            return Err(format!("Could not find Steam App with the ID {app_id_str}"));
        };
        Ok(Self::from_params(app_id, &manifest_file, &dir)?)
    }

    fn from_params(app_id: i32, manifest_path: &str, containing_apps_dir: &str) -> Result<Self, String> {
        let app_id_str = app_id.to_string();
        let installation = SteamInstallation::instance();
        let main_exe = installation.main_executable_filename().unwrap_or("").to_string();
        let uninstall_string = format!("\"{main_exe}\" steam://uninstall/{app_id_str}");

        let text = fs::read_to_string(manifest_path).map_err(|e| e.to_string())?;
        let lines: Vec<&str> = text.lines().collect();

        let mut name = get_manifest_value(&lines, "name");
        let size_on_disk = get_manifest_value(&lines, "SizeOnDisk");
        let install_dir_name = get_manifest_value(&lines, "installdir");
        let mut install_directory = None;
        if let Some(dir_name) = install_dir_name.as_deref() {
            if !dir_name.is_empty() {
                let common = combine(containing_apps_dir, "common");
                let path = combine(&common, dir_name);
                if Path::new(&path).is_dir() {
                    install_directory = Some(path);
                }
                if name.is_none() {
                    name = Some(dir_name.to_string());
                }
            }
        }

        let downloading = single_or_default(get_matching_directories(containing_apps_dir, "downloading"))?;
        let download_directory = match downloading {
            Some(d) => single_or_default(get_matching_directories(&d, &app_id_str))?,
            None => None,
        };

        let mut workshop_manifest_path = None;
        let mut workshop_directory = None;
        let workshop = single_or_default(get_matching_directories(containing_apps_dir, "workshop"))?;
        if let Some(workshop_dir) = workshop {
            // GetFiles("appworkshop_{id}.acf").SingleOrDefault()
            let manifest_name = format!("appworkshop_{app_id_str}.acf");
            let mut matches = Vec::new();
            if let Ok(rd) = fs::read_dir(&workshop_dir) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if p.is_file()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .map_or(false, |n| n.eq_ignore_ascii_case(&manifest_name))
                    {
                        matches.push(p.to_string_lossy().into_owned());
                    }
                }
            }
            matches.sort();
            workshop_manifest_path = single_or_default(matches)?;

            let content = single_or_default(get_matching_directories(&workshop_dir, "content"))?;
            if let Some(content_dir) = content {
                workshop_directory = single_or_default(get_matching_directories(&content_dir, &app_id_str))?;
            }
        }

        Ok(Self {
            app_id,
            name,
            size_on_disk,
            uninstall_string,
            manifest_path: manifest_path.to_string(),
            install_directory,
            download_directory,
            workshop_manifest_path,
            workshop_directory,
        })
    }

    /// Property order mirrors `typeof(SteamApplicationInfo).GetProperties(...)`
    /// (declaration order in the C# source).
    pub fn properties(&self) -> Vec<(&'static str, Option<String>)> {
        vec![
            ("AppId", Some(self.app_id.to_string())),
            ("Name", self.name.clone()),
            ("SizeOnDisk", self.size_on_disk.clone()),
            ("UninstallString", Some(self.uninstall_string.clone())),
            ("ManifestPath", Some(self.manifest_path.clone())),
            ("InstallDirectory", self.install_directory.clone()),
            ("DownloadDirectory", self.download_directory.clone()),
            ("WorkshopManifestPath", self.workshop_manifest_path.clone()),
            ("WorkshopDirectory", self.workshop_directory.clone()),
        ]
    }
}

/// `GetManifestValue`
pub fn get_manifest_value(manifest_lines: &[&str], key_name: &str) -> Option<String> {
    let needle = format!("\"{}\"", key_name.trim().trim_matches('"'));
    let target = manifest_lines
        .iter()
        .find(|l| contains_invariant_ignore_case(l, &needle))?;
    if target.is_empty() {
        return None;
    }
    target
        .split('"')
        .map(|x| x.trim())
        .filter(|x| !x.is_empty())
        .last()
        .map(|s| s.to_string())
}

fn contains_invariant_ignore_case(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let h = haystack.to_lowercase();
    let n = needle.to_lowercase();
    h.contains(&n)
}
