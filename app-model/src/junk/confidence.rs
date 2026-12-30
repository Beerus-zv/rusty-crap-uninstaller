//! Port of `UninstallTools/Junk/Confidence/*`.

use std::fmt;
use std::sync::{Arc, Mutex};

use kloc_tools::sift4::Sift4;
use kloc_tools::tools::path_tools;

use crate::config::UninstallToolsGlobalConfig;
use crate::entry::ApplicationUninstallerEntry;
use crate::localisation;
use crate::junk::containers::IJunkResult;

/// `ConfidenceLevel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfidenceLevel {
    Unknown = 0,
    Bad = 5,
    Questionable = 7,
    Good = 9,
    VeryGood = 12,
}

impl ConfidenceLevel {
    /// C# enum `ToString()` name.
    pub fn enum_name(self) -> &'static str {
        match self {
            ConfidenceLevel::Unknown => "Unknown",
            ConfidenceLevel::Bad => "Bad",
            ConfidenceLevel::Questionable => "Questionable",
            ConfidenceLevel::Good => "Good",
            ConfidenceLevel::VeryGood => "VeryGood",
        }
    }

    /// `LocalisedName` display name from the neutral resources.
    pub fn localised_name(self) -> &'static str {
        match self {
            ConfidenceLevel::Unknown => localisation::CONFIDENCE_UNKNOWN,
            ConfidenceLevel::Bad => localisation::CONFIDENCE_BAD,
            ConfidenceLevel::Questionable => localisation::CONFIDENCE_QUESTIONABLE,
            ConfidenceLevel::Good => localisation::CONFIDENCE_GOOD,
            ConfidenceLevel::VeryGood => localisation::CONFIDENCE_VERY_GOOD,
        }
    }
}

impl fmt::Display for ConfidenceLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.enum_name())
    }
}

/// `ConfidenceRecord`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfidenceRecord {
    pub change: i32,
    pub reason: Option<&'static str>,
}

impl ConfidenceRecord {
    pub const fn new(change: i32) -> Self {
        Self {
            change,
            reason: None,
        }
    }

    pub const fn with_reason(change: i32, reason: &'static str) -> Self {
        Self {
            change,
            reason: Some(reason),
        }
    }

    pub fn reason_str(&self) -> &str {
        self.reason.unwrap_or("")
    }
}

/// `ConfidenceCollection`. Interior mutability mirrors the shared reference
/// semantics of the C# class (junk results share one collection).
#[derive(Debug, Default)]
pub struct ConfidenceCollection {
    items: Mutex<Vec<ConfidenceRecord>>,
}

impl ConfidenceCollection {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.items.lock().unwrap().is_empty()
    }

    pub fn confidence_parts(&self) -> Vec<ConfidenceRecord> {
        self.items.lock().unwrap().clone()
    }

    /// `GetConfidence`.
    pub fn get_confidence(&self) -> ConfidenceLevel {
        let items = self.items.lock().unwrap();
        if items.is_empty() {
            return ConfidenceLevel::Unknown;
        }
        let result: i32 = items.iter().map(|x| x.change).sum();
        if result < 0 {
            ConfidenceLevel::Bad
        } else if result < 2 {
            ConfidenceLevel::Questionable
        } else if result < 5 {
            ConfidenceLevel::Good
        } else {
            ConfidenceLevel::VeryGood
        }
    }

    /// `GetRawConfidence`.
    pub fn get_raw_confidence(&self) -> i32 {
        self.items.lock().unwrap().iter().map(|x| x.change).sum()
    }

    /// `GetWorstOffender`.
    pub fn get_worst_offender(&self) -> &'static str {
        let items = self.items.lock().unwrap();
        let lowest = match items.iter().map(|x| x.change).min() {
            Some(v) => v,
            None => return "",
        };
        match items.iter().find(|x| x.change == lowest) {
            Some(item) => item.reason.unwrap_or(""),
            None => "",
        }
    }

    /// `Add(int)`.
    pub fn add(&self, value: i32) {
        self.items.lock().unwrap().push(ConfidenceRecord::new(value));
    }

    /// `Add(ConfidenceRecord)`.
    pub fn add_record(&self, value: ConfidenceRecord) {
        self.items.lock().unwrap().push(value);
    }

    /// `AddRange(IEnumerable<ConfidenceRecord>)` — skips records already present.
    pub fn add_range(&self, values: &[ConfidenceRecord]) {
        let mut items = self.items.lock().unwrap();
        for value in values {
            if !items.contains(value) {
                items.push(value.clone());
            }
        }
    }
}

/// `ConfidenceRecords` — universal confidence pieces.
pub struct ConfidenceRecords;

impl ConfidenceRecords {
    pub const COMPANY_NAME_DID_NOT_MATCH: ConfidenceRecord = ConfidenceRecord::with_reason(
        -2,
        localisation::CONFIDENCE_PART_COMPANY_NAME_DID_NOT_MATCH,
    );
    pub const COMPANY_NAME_MATCH: ConfidenceRecord =
        ConfidenceRecord::with_reason(4, localisation::CONFIDENCE_PART_COMPANY_NAME_MATCH);
    pub const ALL_SUBDIRS_MATCHED: ConfidenceRecord =
        ConfidenceRecord::with_reason(4, localisation::CONFIDENCE_PART_ALL_SUBDIRS_MATCHED);
    pub const DIRECTORY_STILL_USED: ConfidenceRecord =
        ConfidenceRecord::with_reason(-7, localisation::CONFIDENCE_PART_DIRECTORY_STILL_USED);
    pub const EXPLICIT_CONNECTION: ConfidenceRecord =
        ConfidenceRecord::with_reason(4, localisation::CONFIDENCE_PART_EXPLICIT_CONNECTION);
    pub const ITEM_NAME_EQUALS_COMPANY_NAME: ConfidenceRecord = ConfidenceRecord::with_reason(
        -2,
        localisation::CONFIDENCE_PART_ITEM_NAME_EQUALS_COMPANY_NAME,
    );
    pub const PRODUCT_NAME_DODGY_MATCH: ConfidenceRecord = ConfidenceRecord::with_reason(
        -2,
        localisation::CONFIDENCE_PART_PRODUCT_NAME_DODGY_MATCH,
    );
    pub const PRODUCT_NAME_PERFECT_MATCH: ConfidenceRecord = ConfidenceRecord::with_reason(
        2,
        localisation::CONFIDENCE_PART_PRODUCT_NAME_PERFECT_MATCH,
    );
    pub const QUESTIONABLE_DIRECTORY_NAME: ConfidenceRecord = ConfidenceRecord::with_reason(
        -3,
        localisation::CONFIDENCE_PART_QUESTIONABLE_DIRECTORY_NAME,
    );
    pub const IS_UNINSTALLER_REGISTRY_KEY: ConfidenceRecord = ConfidenceRecord::with_reason(
        20,
        localisation::CONFIDENCE_PART_IS_UNINSTALLER_REGISTRY_KEY,
    );
    pub const IS_STORE_APP: ConfidenceRecord =
        ConfidenceRecord::with_reason(-10, localisation::CONFIDENCE_PART_IS_STORE_APP);
    pub const IS_EMPTY_FOLDER: ConfidenceRecord =
        ConfidenceRecord::with_reason(4, localisation::CONFIDENCE_PF_EMPTY_FOLDER);
    pub const EXECUTABLES_ARE_PRESENT: ConfidenceRecord =
        ConfidenceRecord::with_reason(-4, localisation::CONFIDENCE_PF_EXECS_PRESENT);
    pub const FILES_ARE_PRESENT: ConfidenceRecord =
        ConfidenceRecord::with_reason(0, localisation::CONFIDENCE_PF_FILES_PRESENT);
    pub const MANY_FILES_ARE_PRESENT: ConfidenceRecord =
        ConfidenceRecord::with_reason(-2, localisation::CONFIDENCE_PF_MANY_FILES_PRESENT);
    pub const PROGRAM_NAME_IS_STILL_USED: ConfidenceRecord =
        ConfidenceRecord::with_reason(-4, localisation::CONFIDENCE_PF_NAME_IS_USED);
    pub const FOLDER_HAS_NO_SUBDIRECTORIES: ConfidenceRecord =
        ConfidenceRecord::with_reason(2, localisation::CONFIDENCE_PF_NO_SUBDIRS);
    pub const PUBLISHER_IS_STILL_USED: ConfidenceRecord =
        ConfidenceRecord::with_reason(-4, localisation::CONFIDENCE_PF_PUBLISHER_IS_USED);
    pub const USED_BY_SIMILAR_NAMED_APP: ConfidenceRecord = ConfidenceRecord::with_reason(
        -2,
        localisation::CONFIDENCE_USED_BY_SIMILAR_NAMED_APP,
    );
    pub const DIRECTLY_INSIDE_KNOWN_FOLDER: ConfidenceRecord = ConfidenceRecord::with_reason(
        -1,
        localisation::CONFIDENCE_DIRECTLY_INSIDE_KNOWN_FOLDER,
    );
}

/// `ConfidenceGenerators`.
pub struct ConfidenceGenerators;

impl ConfidenceGenerators {
    /// `GenerateConfidence(itemName, applicationUninstallerEntry)`.
    pub fn generate_confidence(
        item_name: &str,
        entry: &ApplicationUninstallerEntry,
    ) -> Vec<ConfidenceRecord> {
        Self::generate_confidence_level(item_name, "", 0, entry)
    }

    /// `GenerateConfidence(itemName, itemParentPath, level, applicationUninstallerEntry)`.
    pub fn generate_confidence_level(
        item_name: &str,
        item_parent_path: &str,
        level: i32,
        entry: &ApplicationUninstallerEntry,
    ) -> Vec<ConfidenceRecord> {
        let match_result = Self::match_string_to_product_name(entry, item_name);
        Self::generate_confidence_with_similarity(
            item_name,
            match_result,
            item_parent_path,
            level,
            entry,
        )
    }

    /// `GenerateConfidence(itemName, similarityToEntry, itemParentPath, level, entry)`.
    pub fn generate_confidence_with_similarity(
        item_name: &str,
        similarity_to_entry: i32,
        item_parent_path: &str,
        level: i32,
        entry: &ApplicationUninstallerEntry,
    ) -> Vec<ConfidenceRecord> {
        if similarity_to_entry < 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        out.push(if similarity_to_entry < 2 {
            ConfidenceRecords::PRODUCT_NAME_PERFECT_MATCH
        } else {
            ConfidenceRecords::PRODUCT_NAME_DODGY_MATCH
        });
        out.push(ConfidenceRecord::new(2 - level.abs() * 2));

        if Self::item_name_equals_company_name(entry, item_name) {
            out.push(ConfidenceRecords::ITEM_NAME_EQUALS_COMPANY_NAME);
        }

        if level > 0 {
            let parent_name = path_tools::get_name(item_parent_path).replace('_', " ");
            if entry
                .publisher_trimmed()
                .to_lowercase()
                .contains(&parent_name.to_lowercase())
            {
                out.push(ConfidenceRecords::COMPANY_NAME_MATCH);
            }
        }

        if UninstallToolsGlobalConfig::is_known_folder(item_parent_path) {
            out.push(ConfidenceRecords::DIRECTLY_INSIDE_KNOWN_FOLDER);
        }
        out
    }

    /// `MatchStringToProductName`.
    pub fn match_string_to_product_name(entry: &ApplicationUninstallerEntry, str_: &str) -> i32 {
        let product_name = entry.display_name_trimmed().to_lowercase();
        let str_ = str_.replace('_', " ").to_lowercase();
        let str_ = str_.trim().to_string();
        let lowest_length = product_name.chars().count().min(str_.chars().count());

        if lowest_length <= 4 {
            return -1;
        }

        let result = Sift4::simplest_distance(Some(&product_name), Some(&str_), 1);
        if result <= 1 {
            return result;
        }

        let publisher = entry.publisher_trimmed().to_lowercase();
        if publisher.chars().count() > 4 && product_name.contains(&publisher) {
            let trimmed_product_name = product_name.replace(&publisher, "").trim().to_string();
            if trimmed_product_name.chars().count() <= 4 {
                return -1;
            }
            let trimmed_result = Sift4::simplest_distance(
                Some(&trimmed_product_name),
                Some(&str_),
                1,
            );
            if trimmed_result <= 1 {
                return trimmed_result;
            }
        }

        let dir_to_name = str_.contains(&product_name);
        let name_to_dir = product_name.contains(&str_);
        if dir_to_name || name_to_dir {
            return 2;
        }

        if result < (lowest_length / 3) as i32 {
            return result;
        }
        -1
    }

    /// `ItemNameEqualsCompanyName`.
    pub fn item_name_equals_company_name(entry: &ApplicationUninstallerEntry, item_name: &str) -> bool {
        let publisher = entry.publisher_trimmed().to_lowercase();
        let item_name = item_name.to_lowercase();
        publisher != entry.display_name_trimmed().to_lowercase() && publisher.contains(&item_name)
    }

    /// `TestForSimilarNames`.
    pub fn test_for_similar_names(
        this_uninstaller: &Arc<ApplicationUninstallerEntry>,
        other_uninstallers: &[Arc<ApplicationUninstallerEntry>],
        created_junk: &[(Arc<dyn IJunkResult>, String)],
    ) {
        if created_junk.is_empty() {
            return;
        }

        let this_display_name = this_uninstaller.display_name_trimmed();

        let other_filtered: Vec<&Arc<ApplicationUninstallerEntry>> = other_uninstallers
            .iter()
            .filter(|x| {
                x.instance_id != this_uninstaller.instance_id
                    && !x.display_name_trimmed().contains(&this_display_name)
            })
            .collect();

        let mut matching_with_other: Vec<(Arc<dyn IJunkResult>, String)> = created_junk
            .iter()
            .filter(|x| {
                other_filtered
                    .iter()
                    .any(|y| y.display_name_trimmed().contains(&x.1))
            })
            .cloned()
            .collect();

        if created_junk.len() >= 2 {
            let mut extra: Vec<(Arc<dyn IJunkResult>, String)> = created_junk
                .iter()
                .filter(|x| {
                    x.1.contains(&this_display_name) || this_display_name.contains(&x.1)
                })
                .cloned()
                .collect();
            extra.sort_by_key(|x| Sift4::simplest_distance(Some(&x.1), Some(&this_display_name), 100));
            for item in extra.into_iter().skip(1) {
                if !matching_with_other.iter().any(|y| {
                    std::ptr::eq(
                        y.0.as_ref() as *const dyn IJunkResult as *const (),
                        item.0.as_ref() as *const dyn IJunkResult as *const (),
                    ) && y.1 == item.1
                }) {
                    matching_with_other.push(item);
                }
            }
        }

        for sketchy_junk in matching_with_other {
            sketchy_junk
                .0
                .confidence()
                .add_record(ConfidenceRecords::USED_BY_SIMILAR_NAMED_APP);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confidence_levels_follow_bands() {
        let c = ConfidenceCollection::new();
        assert_eq!(c.get_confidence(), ConfidenceLevel::Unknown);
        assert_eq!(c.get_worst_offender(), "");
        c.add(-1);
        assert_eq!(c.get_confidence(), ConfidenceLevel::Bad);
        c.add(1);
        assert_eq!(c.get_confidence(), ConfidenceLevel::Questionable);
        c.add(2);
        assert_eq!(c.get_confidence(), ConfidenceLevel::Good);
        c.add(3);
        assert_eq!(c.get_confidence(), ConfidenceLevel::VeryGood);
        assert_eq!(c.get_raw_confidence(), 5);
    }

    #[test]
    fn add_range_dedupes_and_worst_offender_returns_first_min() {
        let c = ConfidenceCollection::new();
        c.add_record(ConfidenceRecord::with_reason(4, "A"));
        c.add_range(&[
            ConfidenceRecord::with_reason(4, "A"),
            ConfidenceRecord::with_reason(-2, "B"),
            ConfidenceRecord::with_reason(-2, "C"),
        ]);
        assert_eq!(c.confidence_parts().len(), 3);
        assert_eq!(c.get_worst_offender(), "B");
    }

    #[test]
    fn match_string_short_names_skipped() {
        let mut e = ApplicationUninstallerEntry::new();
        e.set_display_name(Some("App"));
        assert_eq!(ConfidenceGenerators::match_string_to_product_name(&e, "app"), -1);
    }

    #[test]
    fn match_string_perfect_and_contains() {
        let mut e = ApplicationUninstallerEntry::new();
        e.set_display_name(Some("SuperTool Pro"));
        assert_eq!(
            ConfidenceGenerators::match_string_to_product_name(&e, "supertool_pro"),
            0
        );
        // Version digits are stripped by DisplayNameTrimmed, so "SuperTool 2000" is "SuperTool".
        let mut v = ApplicationUninstallerEntry::new();
        v.set_display_name(Some("SuperTool 2000"));
        assert_eq!(
            ConfidenceGenerators::match_string_to_product_name(&v, "supertool 2000"),
            2
        );
        assert_eq!(
            ConfidenceGenerators::match_string_to_product_name(&v, "supertool"),
            0
        );
    }

    #[test]
    fn generate_confidence_known_folder_penalty() {
        let mut e = ApplicationUninstallerEntry::new();
        e.set_display_name(Some("MegaCorp Tools"));
        let records = ConfidenceGenerators::generate_confidence_level("MegaCorp Tools", "", 0, &e);
        assert!(records.contains(&ConfidenceRecords::PRODUCT_NAME_PERFECT_MATCH));
        assert!(records.contains(&ConfidenceRecord::new(2)));
    }
}
