//! Port of `PortableSettingsProvider` (C# `PortableSettingsProvider/`).
//!
//! The C# class plugs into `System.Configuration` as a `SettingsProvider`.
//! Here the same operations are exposed directly: a property list goes in,
//! serialized string values come out, and `SetPropertyValues` writes the XML
//! file in the same layout (`<Settings>`, per-machine node, roaming entries).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub mod xml;

use xml::{Element, XmlDocument, XmlNode};

/// C# `SettingsProperty` subset used by the provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsProperty {
    pub name: String,
    pub default_value: Option<String>,
    /// True when the property carries `SettingsManageabilityAttribute(Roaming)`.
    pub is_roaming: bool,
}

/// C# `SettingsPropertyValue` subset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsPropertyValue {
    pub property: SettingsProperty,
    pub serialized_value: String,
}

const SETTINGS_ROOT_NAME: &str = "Settings";

fn application_name_override_slot() -> &'static Mutex<Option<String>> {
    static SLOT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn app_settings_path_override_slot() -> &'static Mutex<Option<String>> {
    static SLOT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

/// C# `PortableSettingsProvider.ApplicationNameOverride` static property.
pub fn set_application_name_override(value: Option<String>) {
    *application_name_override_slot().lock().unwrap_or_else(|e| e.into_inner()) = value;
}

pub fn application_name_override() -> Option<String> {
    application_name_override_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// C# `PortableSettingsProvider.AppSettingsPathOverride` static property.
pub fn set_app_settings_path_override(value: Option<String>) {
    *app_settings_path_override_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = value;
}

pub fn app_settings_path_override() -> Option<String> {
    app_settings_path_override_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// `Application.ExecutablePath` equivalent for the current process.
fn executable_path() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

fn application_name() -> String {
    if let Some(name) = application_name_override() {
        return name;
    }
    executable_path()
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn machine_name() -> String {
    let name = std::env::var("COMPUTERNAME").unwrap_or_default();
    if !name.is_empty() {
        return name;
    }
    let domain = std::env::var("USERDOMAIN").unwrap_or_default();
    let user = std::env::var("USERNAME").unwrap_or_default();
    format!("{domain}-{user}")
}

pub struct PortableSettingsProvider {
    settings_xml: Option<XmlDocument>,
    local_machine_name: String,
}

impl Default for PortableSettingsProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl PortableSettingsProvider {
    pub fn new() -> Self {
        let machine = machine_name();
        let encoded = if machine.is_empty() {
            machine
        } else {
            xml::encode_name(&machine)
        };
        PortableSettingsProvider {
            settings_xml: None,
            local_machine_name: encoded,
        }
    }

    /// C# `ApplicationName` getter (`ApplicationNameOverride ?? exe stem`).
    pub fn application_name(&self) -> String {
        application_name()
    }

    /// C# `GetAppSettingsPath` virtual method.
    pub fn get_app_settings_path(&self) -> PathBuf {
        if let Some(path) = app_settings_path_override() {
            if Path::new(&path).is_dir() {
                return PathBuf::from(path);
            }
        }
        executable_path()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }

    /// C# `GetAppSettingsFilename` virtual method.
    pub fn get_app_settings_filename(&self) -> String {
        format!("{}.settings", self.application_name())
    }

    fn settings_path(&self) -> PathBuf {
        self.get_app_settings_path()
            .join(self.get_app_settings_filename())
    }

    /// Lazily loads the settings document; on any failure starts a new one
    /// with an `<?xml version="1.0" encoding="utf-8"?>` declaration and a
    /// `<Settings>` root.
    fn settings_document(&mut self) -> &mut XmlDocument {
        if self.settings_xml.is_none() {
            let mut doc = XmlDocument::new();
            let path = self.settings_path();
            let mut ok = false;
            if path.exists() {
                if doc.load_into(&path).is_ok() {
                    ok = doc
                        .select_single_node(SETTINGS_ROOT_NAME)
                        .ok()
                        .flatten()
                        .is_some();
                }
            }
            if !ok {
                doc = XmlDocument::new();
                let decl = XmlDocument::create_xml_declaration("1.0", Some("utf-8"), Some(""));
                let _ = doc.append_declaration(decl);
                if let Ok(root) = XmlDocument::create_element(SETTINGS_ROOT_NAME) {
                    let _ = doc.append_root(root);
                }
            }
            self.settings_xml = Some(doc);
        }
        self.settings_xml.as_mut().expect("settings document initialized")
    }

    fn default_value(property: &SettingsProperty) -> String {
        property.default_value.clone().unwrap_or_default()
    }

    /// C# `GetValue` — roaming settings live at `Settings/<name>`, machine
    /// settings at `Settings/<machine>/<name>`; missing nodes fall back to
    /// the default value.
    fn get_value(&mut self, property: &SettingsProperty) -> String {
        let machine = self.local_machine_name.clone();
        let doc = self.settings_document();
        let xpath = if property.is_roaming {
            format!("{SETTINGS_ROOT_NAME}/{}", property.name)
        } else {
            format!("{SETTINGS_ROOT_NAME}/{machine}/{}", property.name)
        };
        match doc.select_single_node(&xpath) {
            Ok(Some(node)) => node.inner_text(),
            _ => Self::default_value(property),
        }
    }

    fn set_value(&mut self, prop_val: &SettingsPropertyValue) {
        let is_roaming = prop_val.property.is_roaming;
        let name = prop_val.property.name.clone();
        let machine = self.local_machine_name.clone();
        let serialized = prop_val.serialized_value.clone();

        let xpath = if is_roaming {
            format!("{SETTINGS_ROOT_NAME}/{name}")
        } else {
            format!("{SETTINGS_ROOT_NAME}/{machine}/{name}")
        };

        let existing = {
            let doc = self.settings_document();
            match doc.select_single_node_mut(&xpath) {
                Ok(node) => node.map(|n| n.inner_text()),
                Err(_) => None,
            }
        };

        if existing.is_some() {
            if let Ok(Some(node)) = self.settings_document().select_single_node_mut(&xpath) {
                node.set_inner_text(&serialized);
            }
            return;
        }

        let doc = self.settings_document();
        if is_roaming {
            // CreateRoamingValue: append to the Settings root.
            if let Ok(Some(root)) = doc.select_single_node_mut(SETTINGS_ROOT_NAME) {
                if let Ok(element) = XmlDocument::create_element(&name) {
                    let mut element = element;
                    element.set_inner_text(&serialized);
                    root.append_child(element);
                }
            }
            return;
        }

        // CreateLocalValue: ensure the machine node exists, then append the
        // setting element under it.
        let machine_path = format!("{SETTINGS_ROOT_NAME}/{machine}");
        let machine_exists = matches!(
            doc.select_single_node(&machine_path),
            Ok(Some(_))
        );
        if !machine_exists {
            if let Ok(Some(root)) = doc.select_single_node_mut(SETTINGS_ROOT_NAME) {
                if let Ok(mut machine_el) = XmlDocument::create_element(&machine) {
                    // C# CreateElement + AppendChild leaves an empty element
                    // with no text node (`<MACHINE />`).
                    machine_el.empty_tag = true;
                    root.append_child(machine_el);
                }
            }
        }
        let Some(root_el) = doc.document_element_mut() else {
            return;
        };
        let Some(machine_el) = root_el.child_mut(&machine) else {
            return;
        };
        if let Ok(mut setting_el) = XmlDocument::create_element(&name) {
            setting_el.set_inner_text(&serialized);
            machine_el.append_child(setting_el);
        }
    }

    /// C# `GetPropertyValues` — returns one value per property, reading each
    /// from the document or falling back to its default.
    pub fn get_property_values(
        &mut self,
        properties: &[SettingsProperty],
    ) -> Vec<SettingsPropertyValue> {
        let mut values = Vec::with_capacity(properties.len());
        for property in properties {
            let serialized = self.get_value(property);
            values.push(SettingsPropertyValue {
                property: property.clone(),
                serialized_value: serialized,
            });
        }
        values
    }

    /// C# `SetPropertyValues` — writes every provided value and saves the
    /// document; a save failure is printed, not returned.
    pub fn set_property_values(&mut self, values: &[SettingsPropertyValue]) {
        for value in values {
            self.set_value(value);
        }
        let path = self.settings_path();
        let result = self
            .settings_document()
            .save(&path);
        if let Err(ex) = result {
            println!("Failed to save settings - {ex}");
        }
    }
}

/// C# `U3SettingsProvider` — U3 portable data path from `U3_APP_DATA_PATH`.
pub struct U3SettingsProvider {
    base: PortableSettingsProvider,
}

impl Default for U3SettingsProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl U3SettingsProvider {
    pub fn new() -> Self {
        U3SettingsProvider {
            base: PortableSettingsProvider::new(),
        }
    }

    pub fn get_app_settings_path(&self) -> PathBuf {
        match std::env::var("U3_APP_DATA_PATH") {
            Ok(path) if !path.is_empty() => PathBuf::from(path),
            _ => self.base.get_app_settings_path(),
        }
    }

    pub fn get_app_settings_filename(&self) -> String {
        self.base.get_app_settings_filename()
    }
}

/// Exposes whether the parsed document has a text node, used by tests.
#[allow(dead_code)]
fn element_has_text(el: &Element) -> bool {
    el.children.iter().any(|n| matches!(n, XmlNode::Text(_)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tempdir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "psp_test_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn writes_and_reads_roaming_and_local() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempdir("rw");
        set_app_settings_path_override(Some(dir.to_string_lossy().into_owned()));
        set_application_name_override(Some("bcu_test".to_string()));

        let mut provider = PortableSettingsProvider::new();
        let props = vec![
            SettingsProperty {
                name: "Roam".to_string(),
                default_value: Some("r-def".to_string()),
                is_roaming: true,
            },
            SettingsProperty {
                name: "Local".to_string(),
                default_value: Some("l-def".to_string()),
                is_roaming: false,
            },
        ];
        let initial = provider.get_property_values(&props);
        assert_eq!(initial[0].serialized_value, "r-def");
        assert_eq!(initial[1].serialized_value, "l-def");

        let values = vec![
            SettingsPropertyValue {
                property: props[0].clone(),
                serialized_value: "hello".to_string(),
            },
            SettingsPropertyValue {
                property: props[1].clone(),
                serialized_value: "world".to_string(),
            },
        ];
        provider.set_property_values(&values);
        let file = dir.join("bcu_test.settings");
        let bytes = fs::read(&file).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("<Settings>"));
        assert!(text.contains("<Roam>hello</Roam>"));
        assert!(text.contains("<Local>world</Local>"));

        let mut fresh = PortableSettingsProvider::new();
        let read = fresh.get_property_values(&props);
        assert_eq!(read[0].serialized_value, "hello");
        assert_eq!(read[1].serialized_value, "world");

        set_application_name_override(None);
        set_app_settings_path_override(None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tempdir("corrupt");
        set_app_settings_path_override(Some(dir.to_string_lossy().into_owned()));
        set_application_name_override(Some("bcu_corrupt".to_string()));
        fs::write(dir.join("bcu_corrupt.settings"), "not xml <<<").unwrap();
        let mut provider = PortableSettingsProvider::new();
        let props = vec![SettingsProperty {
            name: "A".to_string(),
            default_value: Some("fallback".to_string()),
            is_roaming: true,
        }];
        let vals = provider.get_property_values(&props);
        assert_eq!(vals[0].serialized_value, "fallback");
        set_application_name_override(None);
        set_app_settings_path_override(None);
        let _ = fs::remove_dir_all(&dir);
    }
}
