//! Port of `ScriptHelper.Tweaks` (`Tweaks.cs`).

use std::env;
use std::io;

use helper_tools::console;
use kloc_tools::extensions::string_ext::{remove_special_characters, to_pascal_case};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

use crate::registry::{delete_subkey_ignore_missing, get_value_optional, open_subkey_optional};

const CURRENT_USER: &str = "HKEY_CURRENT_USER";
const LOCAL_MACHINE: &str = "HKEY_LOCAL_MACHINE";

const KEYBOARD_STICKY_KEYS: &str = r"Control Panel\Accessibility\StickyKeys";
const KEYBOARD_RESPONSE: &str = r"Control Panel\Accessibility\Keyboard Response";
const KEYBOARD_TOGGLE_KEYS: &str = r"Control Panel\Accessibility\ToggleKeys";
const CONTENT_DELIVERY_MANAGER: &str =
    r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const CONTENT_DELIVERY_POLICY: &str = r"SOFTWARE\Policies\Microsoft\WindowsStore";
const CLOUD_CONTENT_POLICY: &str = r"SOFTWARE\Policies\Microsoft\Windows\CloudContent";
const DESKTOP_KEY: &str = r"Control Panel\Desktop";
const MOUSE_KEY: &str = r"Control Panel\Mouse";

const NAMESPACE_MY_COMPUTER: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\MyComputer\NameSpace";
const NAMESPACE_MY_COMPUTER_WOW: &str =
    r"SOFTWARE\Wow6432Node\Microsoft\Windows\CurrentVersion\Explorer\MyComputer\NameSpace";

const DESKTOP_GUID: &str = "{B4BFCC3A-DB2C-424C-B029-7FE99A87C641}";
const DOCUMENTS_GUID_1: &str = "{A8CDFF1C-4878-43be-B5FD-F8091C1C60D0}";
const DOCUMENTS_GUID_2: &str = "{d3162b92-9365-467a-956b-92703aca08af}";
const DOWNLOADS_GUID_1: &str = "{374DE290-123F-4565-9164-39C4925E467B}";
const DOWNLOADS_GUID_2: &str = "{088e3905-0323-4b02-9826-5d99428e115f}";
const MUSIC_GUID_1: &str = "{1CF1260C-4DD0-4ebb-811F-33C572699FDE}";
const MUSIC_GUID_2: &str = "{3dfdf296-dbec-4fb4-81d1-6a3438bcf4de}";
const PICTURES_GUID_1: &str = "{3ADD1653-EB32-4cb0-BBD7-DFA0ABB5ACCA}";
const PICTURES_GUID_2: &str = "{24ad3ad4-a569-4530-98e1-ab02f9417aa8}";
const VIDEOS_GUID_1: &str = "{A0953C92-50DC-43bf-BE83-3742FED03C9C}";
const VIDEOS_GUID_2: &str = "{f86fa3ab-70d2-4fc7-9c99-fcbf05467f3a}";
const OBJECTS3D_GUID: &str = "{0DB7E03F-FC29-4DC6-9020-FF41B59E513A}";

pub struct TweakEntry {
    pub display_name: &'static str,
    pub publisher: &'static str,
    #[allow(dead_code)]
    pub system_icon: &'static str,
    pub on_uninstall: fn() -> io::Result<()>,
    pub is_present: fn() -> io::Result<bool>,
}

impl TweakEntry {
    pub fn rating_id(&self) -> String {
        let pascal = to_pascal_case(self.display_name);
        format!("Tweak-{}", remove_special_characters(&pascal))
    }
}

fn open_hkcu(path: &str) -> io::Result<Option<RegKey>> {
    open_subkey_optional(&RegKey::predef(HKEY_CURRENT_USER), path)
}

fn open_hklm(path: &str) -> io::Result<Option<RegKey>> {
    open_subkey_optional(&RegKey::predef(HKEY_LOCAL_MACHINE), path)
}

fn value_string(key: &RegKey, name: &str) -> io::Result<Option<String>> {
    Ok(get_value_optional(key, name)?.map(|value| value.to_dotnet_string()))
}

/// `key.OpenSubKey(path)?.GetValue(name)?.ToString()`.
fn read_value_string(root: &str, path: &str, name: &str) -> io::Result<Option<String>> {
    let key = match root {
        CURRENT_USER => open_hkcu(path)?,
        LOCAL_MACHINE => open_hklm(path)?,
        _ => unreachable!("known registry root"),
    };
    match key {
        Some(key) => value_string(&key, name),
        None => Ok(None),
    }
}

fn set_string_if_open(key: &RegKey, name: &str, value: &str) -> io::Result<()> {
    key.set_value(name, &value.to_string())
}

fn set_dword_if_open(key: &RegKey, name: &str, value: u32) -> io::Result<()> {
    key.set_value(name, &value)
}

fn subkey_exists_hklm(path: &str) -> io::Result<bool> {
    Ok(open_hklm(path)?.is_some())
}

// ---- Easy Access Keyboard Shortcuts ----

fn easy_access_on_uninstall() -> io::Result<()> {
    if let Some(key) = open_hkcu(KEYBOARD_STICKY_KEYS)? {
        set_string_if_open(&key, "Flags", "506")?;
    }
    if let Some(key) = open_hkcu(KEYBOARD_RESPONSE)? {
        set_string_if_open(&key, "Flags", "122")?;
    }
    if let Some(key) = open_hkcu(KEYBOARD_TOGGLE_KEYS)? {
        set_string_if_open(&key, "Flags", "58")?;
    }
    Ok(())
}

fn easy_access_is_present() -> io::Result<bool> {
    if read_value_string(CURRENT_USER, KEYBOARD_STICKY_KEYS, "Flags")?.as_deref() != Some("506") {
        return Ok(true);
    }
    if read_value_string(CURRENT_USER, KEYBOARD_RESPONSE, "Flags")?.as_deref() != Some("122") {
        return Ok(true);
    }
    if read_value_string(CURRENT_USER, KEYBOARD_TOGGLE_KEYS, "Flags")?.as_deref() != Some("58") {
        return Ok(true);
    }
    Ok(false)
}

// ---- Subscribed content (Auto-install suggested apps) ----

fn subscribed_content_on_uninstall() -> io::Result<()> {
    console::write_line("Disabling automatic downloading and installing of subscribed content");

    if let Some(key) = open_hkcu(CONTENT_DELIVERY_MANAGER)? {
        for name in [
            "FeatureManagementEnabled",
            "OemPreInstalledAppsEnabled",
            "PreInstalledAppsEnabled",
            "SilentInstalledAppsEnabled",
            "ContentDeliveryAllowed",
            "PreInstalledAppsEverEnabled",
            "SubscribedContentEnabled",
            "SubscribedContent-338388Enabled",
            "SubscribedContent-338389Enabled",
            "SubscribedContent-314559Enabled",
            "SubscribedContent-338387Enabled",
            "SubscribedContent-338393Enabled",
            "SystemPaneSuggestionsEnabled",
        ] {
            set_dword_if_open(&key, name, 0)?;
        }
    }

    if let Some(key) = open_hklm(CONTENT_DELIVERY_POLICY)? {
        set_dword_if_open(&key, "AutoDownload", 2)?;
    }
    if let Some(key) = open_hklm(CLOUD_CONTENT_POLICY)? {
        set_dword_if_open(&key, "DisableWindowsConsumerFeatures", 1)?;
    }
    Ok(())
}

fn subscribed_content_is_present() -> io::Result<bool> {
    let Some(key) = open_hkcu(CONTENT_DELIVERY_MANAGER)? else {
        // If ContentDeliveryManager doesn't exist it's likely not supported by the OS.
        return Ok(false);
    };
    // If SubscribedContentEnabled doesn't exist assume it's turned on.
    let value = match value_string(&key, "SubscribedContentEnabled")? {
        Some(value) => value,
        None => "1".to_string(),
    };
    Ok(value != "0")
}

// ---- Decreased Wallpaper quality (high compression) ----

fn wallpaper_on_uninstall() -> io::Result<()> {
    if let Some(key) = open_hkcu(DESKTOP_KEY)? {
        set_dword_if_open(&key, "JPEGImportQuality", 100)?;
    }
    Ok(())
}

fn wallpaper_is_present() -> io::Result<bool> {
    let Some(key) = open_hkcu(DESKTOP_KEY)? else {
        return Ok(false);
    };
    let value = match get_value_optional(&key, "JPEGImportQuality")? {
        Some(data) => data.as_cast_int().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "Specified cast is not valid.",
            )
        })?,
        None => 0,
    };
    Ok(value < 100)
}

// ---- Mouse Acceleration ----

fn mouse_acceleration_on_uninstall() -> io::Result<()> {
    if let Some(key) = open_hkcu(MOUSE_KEY)? {
        console::write_line("Disabling mouse acceleration");
        set_string_if_open(&key, "MouseSensitivity", "10")?;
        set_string_if_open(&key, "MouseSpeed", "0")?;
        set_string_if_open(&key, "MouseThreshold1", "0")?;
        set_string_if_open(&key, "MouseThreshold2", "0")?;
    }
    Ok(())
}

fn mouse_acceleration_is_present() -> io::Result<bool> {
    let Some(key) = open_hkcu(MOUSE_KEY)? else {
        return Ok(false);
    };
    let value = match value_string(&key, "MouseSpeed")? {
        Some(value) => value,
        None => "0".to_string(),
    };
    Ok(value == "1")
}

// ---- "Showing X under This PC" entries ----

fn delete_hklm_paths(paths: &[String]) -> io::Result<()> {
    let root = RegKey::predef(HKEY_LOCAL_MACHINE);
    for path in paths {
        delete_subkey_ignore_missing(&root, path)?;
    }
    Ok(())
}

fn namespaced(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

fn desktop_namespace_paths() -> Vec<String> {
    namespaced(&[
        &format!(r"{NAMESPACE_MY_COMPUTER}\{DESKTOP_GUID}"),
        &format!(r"{NAMESPACE_MY_COMPUTER_WOW}\{DESKTOP_GUID}"),
    ])
}

fn documents_namespace_paths() -> Vec<String> {
    namespaced(&[
        &format!(r"{NAMESPACE_MY_COMPUTER}\{DOCUMENTS_GUID_1}"),
        &format!(r"{NAMESPACE_MY_COMPUTER}\{DOCUMENTS_GUID_2}"),
        &format!(r"{NAMESPACE_MY_COMPUTER_WOW}\{DOCUMENTS_GUID_1}"),
        &format!(r"{NAMESPACE_MY_COMPUTER_WOW}\{DOCUMENTS_GUID_2}"),
    ])
}

fn downloads_namespace_paths() -> Vec<String> {
    namespaced(&[
        &format!(r"{NAMESPACE_MY_COMPUTER}\{DOWNLOADS_GUID_1}"),
        &format!(r"{NAMESPACE_MY_COMPUTER}\{DOWNLOADS_GUID_2}"),
        &format!(r"{NAMESPACE_MY_COMPUTER_WOW}\{DOWNLOADS_GUID_1}"),
        &format!(r"{NAMESPACE_MY_COMPUTER_WOW}\{DOWNLOADS_GUID_2}"),
    ])
}

fn music_namespace_paths() -> Vec<String> {
    namespaced(&[
        &format!(r"{NAMESPACE_MY_COMPUTER}\{MUSIC_GUID_1}"),
        &format!(r"{NAMESPACE_MY_COMPUTER}\{MUSIC_GUID_2}"),
        &format!(r"{NAMESPACE_MY_COMPUTER_WOW}\{MUSIC_GUID_1}"),
        &format!(r"{NAMESPACE_MY_COMPUTER_WOW}\{MUSIC_GUID_2}"),
    ])
}

fn pictures_namespace_paths() -> Vec<String> {
    namespaced(&[
        &format!(r"{NAMESPACE_MY_COMPUTER}\{PICTURES_GUID_1}"),
        &format!(r"{NAMESPACE_MY_COMPUTER}\{PICTURES_GUID_2}"),
        &format!(r"{NAMESPACE_MY_COMPUTER_WOW}\{PICTURES_GUID_1}"),
        &format!(r"{NAMESPACE_MY_COMPUTER_WOW}\{PICTURES_GUID_2}"),
    ])
}

fn videos_namespace_paths() -> Vec<String> {
    namespaced(&[
        &format!(r"{NAMESPACE_MY_COMPUTER}\{VIDEOS_GUID_1}"),
        &format!(r"{NAMESPACE_MY_COMPUTER}\{VIDEOS_GUID_2}"),
        &format!(r"{NAMESPACE_MY_COMPUTER_WOW}\{VIDEOS_GUID_1}"),
        &format!(r"{NAMESPACE_MY_COMPUTER_WOW}\{VIDEOS_GUID_2}"),
    ])
}

fn objects3d_namespace_paths() -> Vec<String> {
    namespaced(&[
        &format!(r"{NAMESPACE_MY_COMPUTER}\{OBJECTS3D_GUID}"),
        &format!(r"{NAMESPACE_MY_COMPUTER_WOW}\{OBJECTS3D_GUID}"),
    ])
}

fn desktop_namespace_on_uninstall() -> io::Result<()> {
    delete_hklm_paths(&desktop_namespace_paths())
}
fn documents_namespace_on_uninstall() -> io::Result<()> {
    delete_hklm_paths(&documents_namespace_paths())
}
fn downloads_namespace_on_uninstall() -> io::Result<()> {
    delete_hklm_paths(&downloads_namespace_paths())
}
fn music_namespace_on_uninstall() -> io::Result<()> {
    delete_hklm_paths(&music_namespace_paths())
}
fn pictures_namespace_on_uninstall() -> io::Result<()> {
    delete_hklm_paths(&pictures_namespace_paths())
}
fn videos_namespace_on_uninstall() -> io::Result<()> {
    delete_hklm_paths(&videos_namespace_paths())
}
fn objects3d_namespace_on_uninstall() -> io::Result<()> {
    delete_hklm_paths(&objects3d_namespace_paths())
}

fn desktop_namespace_is_present() -> io::Result<bool> {
    subkey_exists_hklm(&format!(r"{NAMESPACE_MY_COMPUTER}\{DESKTOP_GUID}"))
}
fn documents_namespace_is_present() -> io::Result<bool> {
    subkey_exists_hklm(&format!(r"{NAMESPACE_MY_COMPUTER}\{DOCUMENTS_GUID_1}"))
}
fn downloads_namespace_is_present() -> io::Result<bool> {
    subkey_exists_hklm(&format!(r"{NAMESPACE_MY_COMPUTER}\{DOWNLOADS_GUID_1}"))
}
fn music_namespace_is_present() -> io::Result<bool> {
    subkey_exists_hklm(&format!(r"{NAMESPACE_MY_COMPUTER}\{MUSIC_GUID_1}"))
}
fn pictures_namespace_is_present() -> io::Result<bool> {
    subkey_exists_hklm(&format!(r"{NAMESPACE_MY_COMPUTER}\{PICTURES_GUID_1}"))
}
fn videos_namespace_is_present() -> io::Result<bool> {
    subkey_exists_hklm(&format!(r"{NAMESPACE_MY_COMPUTER}\{VIDEOS_GUID_1}"))
}
fn objects3d_namespace_is_present() -> io::Result<bool> {
    subkey_exists_hklm(&format!(r"{NAMESPACE_MY_COMPUTER}\{OBJECTS3D_GUID}"))
}

fn tweaks() -> Vec<TweakEntry> {
    vec![
        TweakEntry {
            display_name: "Easy Access Keyboard Shortcuts",
            publisher: "Microsoft Corporation",
            system_icon: "Shield",
            on_uninstall: easy_access_on_uninstall,
            is_present: easy_access_is_present,
        },
        TweakEntry {
            display_name: "Subscribed content (Auto-install suggested apps)",
            publisher: "Microsoft Corporation",
            system_icon: "Shield",
            on_uninstall: subscribed_content_on_uninstall,
            is_present: subscribed_content_is_present,
        },
        TweakEntry {
            display_name: "Decreased Wallpaper quality (high compression)",
            publisher: "Microsoft Corporation",
            system_icon: "Shield",
            on_uninstall: wallpaper_on_uninstall,
            is_present: wallpaper_is_present,
        },
        TweakEntry {
            display_name: "Mouse Acceleration",
            publisher: "Microsoft Corporation",
            system_icon: "Shield",
            on_uninstall: mouse_acceleration_on_uninstall,
            is_present: mouse_acceleration_is_present,
        },
        TweakEntry {
            display_name: "Showing Desktop under This PC",
            publisher: "Microsoft Corporation",
            system_icon: "Shield",
            on_uninstall: desktop_namespace_on_uninstall,
            is_present: desktop_namespace_is_present,
        },
        TweakEntry {
            display_name: "Showing Documents under This PC",
            publisher: "Microsoft Corporation",
            system_icon: "Shield",
            on_uninstall: documents_namespace_on_uninstall,
            is_present: documents_namespace_is_present,
        },
        TweakEntry {
            display_name: "Showing Downloads under This PC",
            publisher: "Microsoft Corporation",
            system_icon: "Shield",
            on_uninstall: downloads_namespace_on_uninstall,
            is_present: downloads_namespace_is_present,
        },
        TweakEntry {
            display_name: "Showing Music under This PC",
            publisher: "Microsoft Corporation",
            system_icon: "Shield",
            on_uninstall: music_namespace_on_uninstall,
            is_present: music_namespace_is_present,
        },
        TweakEntry {
            display_name: "Showing Pictures under This PC",
            publisher: "Microsoft Corporation",
            system_icon: "Shield",
            on_uninstall: pictures_namespace_on_uninstall,
            is_present: pictures_namespace_is_present,
        },
        TweakEntry {
            display_name: "Showing Videos under This PC",
            publisher: "Microsoft Corporation",
            system_icon: "Shield",
            on_uninstall: videos_namespace_on_uninstall,
            is_present: videos_namespace_is_present,
        },
        TweakEntry {
            display_name: "Showing 3D Objects under This PC",
            publisher: "Microsoft Corporation",
            system_icon: "Shield",
            on_uninstall: objects3d_namespace_on_uninstall,
            is_present: objects3d_namespace_is_present,
        },
    ]
}

pub fn get_entry(rating_id: &str) -> Option<&'static TweakEntry> {
    static ENTRIES: std::sync::OnceLock<Vec<TweakEntry>> = std::sync::OnceLock::new();
    ENTRIES
        .get_or_init(tweaks)
        .iter()
        .find(|entry| entry.rating_id() == rating_id)
}

fn log_tweak_error(error: &io::Error) {
    let _ = helper_tools::write_message_to_log(&format!("System.Exception: {error}"));
}

fn script_helper_exe_path() -> Result<String, String> {
    let exe = env::current_exe().map_err(|error| error.to_string())?;
    let parent = exe
        .parent()
        .ok_or_else(|| "null Location".to_string())?;
    Ok(parent.join("RcuScriptHelper.exe").to_string_lossy().into_owned())
}

/// `Tweaks.GetConsoleOutput`: yields the property dictionaries in list order.
pub fn get_console_output() -> Result<Vec<Vec<(String, String)>>, String> {
    let file_loc = script_helper_exe_path()?;

    let mut output = Vec::new();
    for entry in tweaks() {
        let present = match (entry.is_present)() {
            Ok(present) => present,
            Err(error) => {
                log_tweak_error(&error);
                continue;
            }
        };
        if !present {
            continue;
        }

        let rating_id = entry.rating_id();
        let uninstall_string = format!("\"{file_loc}\" uninstall {rating_id}");
        output.push(vec![
            ("DisplayName".to_string(), entry.display_name.to_string()),
            ("Publisher".to_string(), entry.publisher.to_string()),
            ("RatingId".to_string(), rating_id),
            ("UninstallString".to_string(), uninstall_string.clone()),
            ("QuietUninstallString".to_string(), uninstall_string),
        ]);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rating_ids_follow_pascal_and_special_character_rules() {
        let entries = tweaks();
        let ids: Vec<String> = entries.iter().map(|entry| entry.rating_id()).collect();
        assert_eq!(ids[0], "Tweak-EasyAccessKeyboardShortcuts");
        assert_eq!(ids[3], "Tweak-MouseAcceleration");
        assert_eq!(ids[10], "Tweak-Showing3DObjectsUnderThisPC");
        assert_eq!(ids.len(), 11);
        for id in &ids {
            assert!(id.starts_with("Tweak-"));
            assert!(!id.contains('('));
            assert!(!id.contains('-') || id.starts_with("Tweak-"));
        }
    }

    #[test]
    fn subscription_display_name_rating_id_matches_csharp_shape() {
        let id = tweaks()[1].rating_id();
        assert_eq!(id, format!("Tweak-SubscribedContentAutoInstallSuggestedApps"));
    }

    #[test]
    fn namespace_paths_match_source_order() {
        let paths = documents_namespace_paths();
        assert_eq!(paths.len(), 4);
        assert_eq!(
            paths[0],
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\MyComputer\NameSpace\{A8CDFF1C-4878-43be-B5FD-F8091C1C60D0}"
        );
        assert_eq!(
            paths[2],
            r"SOFTWARE\Wow6432Node\Microsoft\Windows\CurrentVersion\Explorer\MyComputer\NameSpace\{A8CDFF1C-4878-43be-B5FD-F8091C1C60D0}"
        );
    }
}
