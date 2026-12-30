//! Port of `InfoAdderManager.cs`.
//!
//! The property list is mirrored through `props::PropId`; the default-value
//! cache is a keyed lookup into the target entry, invalidated per produced
//! property and its `PropertyRelationships` after every successful run.

use std::collections::HashMap;
use std::sync::OnceLock;

use app_model::entry::{property_relationships, ApplicationUninstallerEntry};
use app_model::uninstaller_type::UninstallerType;

use super::props::{
    copy_property_if_better, debug_is_default, PropId, ALL_PROPERTIES,
};
use super::{create_adders, IMissingInfoAdder, InfoAdderPriority};

/// The adder list is stateless and sorted once by priority. C# keeps the same
/// static array; rebuilding and sorting 21 boxed adders per entry was pure
/// allocation overhead.
fn all_adders() -> &'static [Box<dyn IMissingInfoAdder>] {
    static ADDERS: OnceLock<Vec<Box<dyn IMissingInfoAdder>>> = OnceLock::new();
    ADDERS.get_or_init(create_adders)
}

pub struct InfoAdderManager;

impl Default for InfoAdderManager {
    fn default() -> Self {
        Self::new()
    }
}

impl InfoAdderManager {
    pub fn new() -> Self {
        Self
    }

    /// `AddMissingInformation(ApplicationUninstallerEntry target, bool skipRunLast = false)`.
    pub fn add_missing_information(
        &self,
        target: &mut ApplicationUninstallerEntry,
        skip_run_last: bool,
    ) {
        let adders = all_adders();
        let mut pending: Vec<bool> = adders
            .iter()
            .map(|a| !skip_run_last || a.priority() > InfoAdderPriority::RunLast)
            .collect();
        let mut cache: HashMap<&'static str, bool> = HashMap::new();

        let mut index = 0usize;
        while index < adders.len() {
            if !pending[index] {
                index += 1;
                continue;
            }
            let adder = adders[index].as_ref();

            let requirements = adder.required_value_names();
            if !requirements.is_empty() {
                if adder.requires_all_values() {
                    if requirements
                        .iter()
                        .any(|name| is_value_default(target, &mut cache, name))
                    {
                        index += 1;
                        continue;
                    }
                } else if requirements
                    .iter()
                    .all(|name| is_value_default(target, &mut cache, name))
                {
                    index += 1;
                    continue;
                }
            }

            let can_produce = adder.can_produce_value_names();
            if !adder.always_run()
                && !can_produce
                    .iter()
                    .any(|name| is_value_default(target, &mut cache, name))
            {
                index += 1;
                continue;
            }

            adder.add_missing_information(target);
            pending[index] = false;

            for value_name in can_produce {
                cache.remove(value_name);
                for related in property_relationships(value_name) {
                    cache.remove(related);
                }
            }

            index = 0;
        }
    }

    /// `CopyMissingInformation(baseEntry, entryToMerge)`.
    pub fn copy_missing_information(
        &self,
        base_entry: &mut ApplicationUninstallerEntry,
        entry_to_merge: &ApplicationUninstallerEntry,
    ) {
        // Both non-null (Vec: non-empty) lists are concatenated first; the
        // property loop below then skips the now non-default base value.
        if !base_entry.startup_entries.is_empty() && !entry_to_merge.startup_entries.is_empty() {
            base_entry
                .startup_entries
                .extend(entry_to_merge.startup_entries.iter().cloned());
        }

        for &id in ALL_PROPERTIES {
            if !id.is_uninstaller_property() {
                copy_property_if_better(base_entry, entry_to_merge, id, false);
            }
        }

        if (base_entry.uninstaller_kind == UninstallerType::Unknown
            && entry_to_merge.uninstaller_kind != UninstallerType::Unknown)
            || (base_entry.uninstaller_kind == UninstallerType::SimpleDelete
                && entry_to_merge.uninstall_possible())
            || !base_entry.uninstall_possible()
            || entry_to_merge.uninstaller_kind == UninstallerType::PowerShell
        {
            base_entry.uninstaller_kind = entry_to_merge.uninstaller_kind;
            for &id in ALL_PROPERTIES {
                if id.is_uninstaller_property() {
                    copy_property_if_better(base_entry, entry_to_merge, id, true);
                }
            }
        }

        base_entry
            .additional_junk
            .extend(entry_to_merge.additional_junk.iter().cloned());
    }
}

fn is_value_default(
    target: &ApplicationUninstallerEntry,
    cache: &mut HashMap<&'static str, bool>,
    key: &str,
) -> bool {
    // Unknown names are reported default, same as the C# fallback.
    let Some(id) = PropId::from_name(key) else {
        return true;
    };
    let name = id.name();
    if let Some(v) = cache.get(name) {
        return *v;
    }
    let v = debug_is_default(target, id);
    cache.insert(name, v);
    v
}
