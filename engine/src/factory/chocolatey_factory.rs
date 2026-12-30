//! Port of `UninstallTools/Factory/ChocolateyFactory.cs`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::junk::confidence::ConfidenceRecords;
use app_model::junk::containers::{NullJunkCreator, RunProcessJunk};
use app_model::localisation;
use app_model::progress::ListGenerationCallback;
use app_model::uninstaller_type::UninstallerType;
use kloc_tools::tools::path_tools;
use kloc_tools::tools::process_start_command::ProcessStartCommand;
use kloc_tools::tools::windows_tools;
use regex::Regex;

use super::application_entry_tools::cleanup_display_version;
use super::factory_tools::{decode_ansi, run_and_capture_stdout};
use super::i_uninstaller_factory::{IIndependantUninstallerFactory, IUninstallerFactory};

pub struct ChocolateyFactory;

/// `StartProcessAndReadOutput`: stdout only, ANSI (`Encoding.Default`).
fn start_process_and_read_output(filename: &str, args: &str) -> String {
    match run_and_capture_stdout(filename, args) {
        Some((bytes, _)) => decode_ansi(&bytes),
        None => String::new(),
    }
}

fn get_choco_info() -> Option<String> {
    let choco_path = path_tools::get_full_path_of_executable("choco.exe")?;
    if choco_path.is_empty() {
        return None;
    }
    let result = start_process_and_read_output(&choco_path, "");
    if result.starts_with("Chocolatey") {
        Some(choco_path)
    } else {
        None
    }
}

fn get_choco_install_location(choco_full_filename: &str) -> String {
    match Path::new(choco_full_filename).parent() {
        Some(dir) => {
            let s = dir.to_string_lossy();
            if s.to_lowercase().ends_with("\\bin") {
                s[..s.len() - 4].to_string()
            } else {
                s.into_owned()
            }
        }
        None => String::new(),
    }
}

/// `ExtractPackageInformation`: parses the indented `Key: Value | Key: Value`
/// lines of one `choco list --detail` block.
pub fn extract_package_information(result: &str) -> HashMap<String, String> {
    let lines = result
        .split(['\r', '\n'])
        .filter(|x| !x.is_empty())
        .filter(|x| {
            x.len() > 2
                && x.starts_with(' ')
                && !x[1..].starts_with(' ')
                && x.contains(": ")
        })
        .map(|x| x.trim_start())
        .flat_map(|x| x.split(" | "));

    let mut kvps = HashMap::new();
    for line in lines {
        let Some(i) = line.find(": ") else {
            continue;
        };
        if i == 0 {
            continue;
        }
        let key = &line[..i];
        let val = &line[i + 2..];
        if key.is_empty() || val.is_empty() {
            continue;
        }
        kvps.insert(key.to_string(), val.to_string());
    }
    kvps
}

fn add_info(
    target: &mut ApplicationUninstallerEntry,
    source: &HashMap<String, String>,
    key: &str,
    setter: impl FnOnce(&mut ApplicationUninstallerEntry, &str),
) {
    if let Some(val) = source.get(key) {
        setter(target, val);
    }
}

impl IUninstallerFactory for ChocolateyFactory {
    fn get_uninstaller_entries(
        &self,
        _progress_callback: Option<&ListGenerationCallback>,
    ) -> Vec<ApplicationUninstallerEntry> {
        let mut results: Vec<ApplicationUninstallerEntry> = Vec::new();

        let choco_full_filename = match get_choco_info() {
            Some(f) => f,
            None => return results,
        };
        let version_result = start_process_and_read_output(&choco_full_filename, "--version");
        if version_result.is_empty() {
            return results;
        }
        let version_string = version_result.trim();
        let Some(version) = windows_tools::parse_version(version_string) else {
            eprintln!("Failed to parse Chocolatey version: {version_string}");
            return results;
        };
        let result = if version >= (2, 0, 0, -1) {
            start_process_and_read_output(&choco_full_filename, "list -nocolor --detail")
        } else {
            start_process_and_read_output(&choco_full_filename, "list -lo -nocolor --detail")
        };
        if result.is_empty() {
            return results;
        }

        let re = Regex::new(r"\n\w.+\r\n Title:").expect("valid Chocolatey block regex");
        let Some(first) = re.find(&result) else {
            return results;
        };
        let mut last_end = first.end();
        let mut begin = first.start() + 1;

        loop {
            let Some(m) = re.find_at(&result, last_end) else {
                break;
            };
            let end = m.start() + 1;
            let next_end = m.end();
            let info = &result[begin..end];
            let i = info.find(' ').unwrap_or(0);
            let j = info.find("\r\n").unwrap_or(info.len());
            let name = &info[..i];
            let version = if i + 1 <= j {
                &info[i + 1..j]
            } else {
                ""
            };

            let kvps = extract_package_information(info);
            if kvps.is_empty() {
                last_end = next_end;
                begin = end;
                continue;
            }

            let mut entry = ApplicationUninstallerEntry::new();

            add_info(&mut entry, &kvps, "Title", |e, s| {
                e.set_raw_display_name(Some(s))
            });
            entry.display_version = cleanup_display_version(Some(version));
            entry.set_rating_id(Some(&format!("Choco {name}")));
            entry.uninstaller_kind = UninstallerType::Chocolatey;

            add_info(&mut entry, &kvps, "Summary", |e, s| {
                e.comment = Some(s.to_string())
            });
            if entry.comment.as_deref().map(str::is_empty).unwrap_or(true) {
                add_info(&mut entry, &kvps, "Description", |e, s| {
                    e.comment = Some(s.to_string())
                });
                if entry.comment.as_deref().map(str::is_empty).unwrap_or(true) {
                    add_info(&mut entry, &kvps, "Tags", |e, s| e.comment = Some(s.to_string()));
                }
            }

            add_info(&mut entry, &kvps, "Documentation", |e, s| {
                e.about_url = Some(s.to_string())
            });
            if entry.about_url.as_deref().map(str::is_empty).unwrap_or(true) {
                add_info(&mut entry, &kvps, "Software Site", |e, s| {
                    e.about_url = Some(s.to_string())
                });
                if entry.about_url.as_deref().map(str::is_empty).unwrap_or(true) {
                    add_info(&mut entry, &kvps, "Chocolatey Package Source", |e, s| {
                        e.about_url = Some(s.to_string())
                    });
                }
            }

            let mut psc = ProcessStartCommand::with_args(
                &choco_full_filename,
                format!("uninstall {name} -y -r"),
            );
            entry.set_uninstall_string(Some(&psc.to_string()));

            if entry.raw_display_name() == Some("Chocolatey") {
                let loc = get_choco_install_location(&choco_full_filename);
                entry.set_install_location(Some(&loc));
            }

            // The factory-level junk command skips the original uninstaller.
            psc.arguments.push_str(" -n --skipautouninstaller");
            let junk = RunProcessJunk::new(
                Some(Arc::new(entry.clone())),
                Arc::new(NullJunkCreator),
                psc,
                localisation::CHOCOLATEY_FACTORY_UNINSTALL_IN_CHOCOLATEY_JUNK_NAME,
            );
            junk.base
                .confidence
                .add_record(ConfidenceRecords::EXPLICIT_CONNECTION);
            junk.base.confidence.add(4);
            entry.additional_junk.push(Arc::new(junk));

            results.push(entry);
            last_end = next_end;
            begin = end;
        }

        results
    }
}

impl IIndependantUninstallerFactory for ChocolateyFactory {
    fn is_enabled(&self) -> bool {
        UninstallToolsGlobalConfig::scan_chocolatey()
    }

    fn display_name(&self) -> String {
        localisation::PROGRESS_APP_STORES_CHOCOLATEY.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_indented_kv_pairs_and_pipes() {
        let block = " choco-app 1.2.3\r\n Title: Choco App\r\n Summary: Fast | Tags: thing\r\n  double indent: ignored\r\n";
        let kvps = extract_package_information(block);
        assert_eq!(kvps.get("Title").map(String::as_str), Some("Choco App"));
        assert_eq!(kvps.get("Summary").map(String::as_str), Some("Fast"));
        assert_eq!(kvps.get("Tags").map(String::as_str), Some("thing"));
        assert!(!kvps.contains_key("double indent"));
    }

    #[test]
    fn choco_install_location_strips_bin() {
        assert_eq!(
            get_choco_install_location("C:\\ProgramData\\chocolatey\\bin\\choco.exe"),
            "C:\\ProgramData\\chocolatey"
        );
        assert_eq!(
            get_choco_install_location("C:\\ProgramData\\chocolatey\\choco.exe"),
            "C:\\ProgramData\\chocolatey"
        );
    }
}
