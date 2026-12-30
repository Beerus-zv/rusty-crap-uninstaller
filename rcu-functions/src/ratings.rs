//! Port of `Functions/Ratings/` (`UninstallerRatingManager`, `RatingEntry`,
//! `UninstallerRating`, `RatingRenderer` shape, cache files).
//!
//! The HTTP transport is not part of this crate: `fetch_ratings` and
//! `upload_ratings` return the exact relative request list the GUI shell is
//! expected to execute, mirroring how `tracking::DatabaseStatSender` exposes
//! the request shape without owning a socket.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// C# `UninstallerRating`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UninstallerRating {
    Unknown = 127,
    Neutral = 0,
    Bad = -10,
    Good = 10,
}

impl UninstallerRating {
    pub fn from_i32(value: i32) -> Option<Self> {
        match value {
            127 => Some(Self::Unknown),
            0 => Some(Self::Neutral),
            -10 => Some(Self::Bad),
            10 => Some(Self::Good),
            _ => None,
        }
    }
}

/// C# `RatingEntry`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatingEntry {
    pub application_name: Option<String>,
    pub average_rating: Option<i32>,
    pub my_rating: Option<i32>,
}

impl Default for RatingEntry {
    fn default() -> Self {
        Self {
            application_name: None,
            average_rating: None,
            my_rating: None,
        }
    }
}

impl RatingEntry {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn not_available() -> Self {
        Self {
            application_name: Some(crate::application_list::NOT_AVAILABLE.to_string()),
            average_rating: None,
            my_rating: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.application_name.is_none() && !self.has_value()
    }

    pub fn has_value(&self) -> bool {
        self.average_rating.is_some() || self.my_rating.is_some()
    }

    /// `RatingEntry.ToRating(int)`.
    pub fn to_rating(value: i32) -> UninstallerRating {
        if value <= (-10 + 0) / 2 {
            UninstallerRating::Bad
        } else if value >= (10 + 0) / 2 {
            UninstallerRating::Good
        } else {
            UninstallerRating::Neutral
        }
    }

    fn rating_name(rating: UninstallerRating) -> &'static str {
        match rating {
            UninstallerRating::Unknown => "Unknown",
            UninstallerRating::Neutral => "Neutral",
            UninstallerRating::Bad => "Bad",
            UninstallerRating::Good => "Good",
        }
    }

    /// `ToString()` using the en-US `RatingEntry_ToString` resource:
    /// `"{0} / {1}"` (the C# resource string is "My rating: {1}, Average rating: {0}"
    /// passed as (average, my)). Kept as the two rendered names.
    pub fn to_string_pair(&self) -> (UninstallerRating, UninstallerRating) {
        let avg = self
            .average_rating
            .map(Self::to_rating)
            .unwrap_or(UninstallerRating::Unknown);
        let my = self
            .my_rating
            .map(Self::to_rating)
            .unwrap_or(UninstallerRating::Unknown);
        (avg, my)
    }

    pub fn render_to_string(&self) -> String {
        let (avg, my) = self.to_string_pair();
        format!(
            "{} / {}",
            Self::rating_name(avg),
            Self::rating_name(my)
        )
    }

    /// `RatingRenderer.Render` image count for a rating value.
    pub fn star_count(value: f32) -> usize {
        const MAX_VALUE: f32 = 8.0;
        const MIN_VALUE: f32 = -8.0;
        if value <= MIN_VALUE {
            1
        } else if value <= (MAX_VALUE + MIN_VALUE) / 2.0 {
            2
        } else if value < MAX_VALUE {
            3
        } else {
            4
        }
    }
}

pub const CACHE_AVG_FILE: &str = "RatingCashe_Avg.json";
pub const CACHE_USER_FILE: &str = "RatingCashe_User.json";
pub const CACHE_PENDING_FILE: &str = "RatingCashe_Pending.json";

/// `UninstallerRatingManager.Utils.AverageRatingEntry`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AverageRatingEntry {
    #[serde(rename = "AverageRating", alias = "averageRating")]
    pub average_rating: i32,
    #[serde(rename = "AppId", alias = "appId")]
    pub app_id: u64,
}

/// `UninstallerRatingManager.Utils.UserRatingEntry`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRatingEntry {
    #[serde(rename = "UserId", alias = "userId")]
    pub user_id: u64,
    #[serde(rename = "Rating", alias = "rating")]
    pub rating: i32,
    #[serde(rename = "AppId", alias = "appId")]
    pub app_id: u64,
}

struct ManagerState {
    user_id: u64,
    ratings_to_send: BTreeMap<u64, i32>,
    avg_ratings: BTreeMap<u64, i32>,
    my_ratings: BTreeMap<u64, i32>,
}

/// C# `UninstallerRatingManager`.
pub struct UninstallerRatingManager {
    state: Mutex<ManagerState>,
}

impl UninstallerRatingManager {
    pub fn new(user_id: u64) -> Result<Self, String> {
        if user_id == 0 {
            return Err("ArgumentOutOfRangeException: userId".to_string());
        }
        Ok(Self {
            state: Mutex::new(ManagerState {
                user_id,
                ratings_to_send: BTreeMap::new(),
                avg_ratings: BTreeMap::new(),
                my_ratings: BTreeMap::new(),
            }),
        })
    }

    pub fn user_id(&self) -> u64 {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).user_id
    }

    pub fn remote_rating_count(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .avg_ratings
            .len()
    }

    pub fn user_rating_count(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .my_ratings
            .len()
    }

    /// Applies a fetched remote dataset (the HTTP decode half lives in the
    /// GUI shell). Same replacement semantics as `FetchRatings`.
    pub fn apply_fetched(
        &self,
        remote_avg: &[AverageRatingEntry],
        remote_my: Option<&[UserRatingEntry]>,
    ) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.avg_ratings.clear();
        for entry in remote_avg {
            state.avg_ratings.insert(entry.app_id, entry.average_rating);
        }
        if let Some(remote_my) = remote_my {
            state.my_ratings.clear();
            for entry in remote_my {
                state.my_ratings.insert(entry.app_id, entry.rating);
            }
        }
    }

    /// Relative URLs `UploadRatings` PUTs, in pending insertion order.
    /// Returns `None` when nothing is pending.
    pub fn pending_upload_requests(&self) -> Option<Vec<(String, i32)>> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.ratings_to_send.is_empty() {
            return None;
        }
        let user_id = state.user_id;
        let requests = state
            .ratings_to_send
            .iter()
            .map(|(app_id, rating)| {
                (
                    format!("SetUserRating?userId={user_id}&appId={app_id}&rating={rating}"),
                    *rating,
                )
            })
            .collect();
        state.ratings_to_send.clear();
        Some(requests)
    }

    pub fn set_my_rating(&self, app_key: &str, rating: UninstallerRating) -> Result<(), String> {
        if app_key.is_empty() {
            return Err("ArgumentNullException: appKey".to_string());
        }
        if rating == UninstallerRating::Unknown {
            return Err("ArgumentException: Can't set unknown rating".to_string());
        }
        let app_id = stable_hash(Some(app_key));
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.ratings_to_send.insert(app_id, rating as i32);
        state.my_ratings.insert(app_id, rating as i32);
        Ok(())
    }

    pub fn get_rating(&self, app_name: &str) -> RatingEntry {
        let app_id = stable_hash(Some(app_name));
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        RatingEntry {
            application_name: Some(app_name.to_string()),
            average_rating: state.avg_ratings.get(&app_id).copied(),
            my_rating: state.my_ratings.get(&app_id).copied(),
        }
    }

    pub fn serialize_cache(&self, directory: &Path) -> Result<(), String> {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        write_json_map(&directory.join(CACHE_AVG_FILE), &state.avg_ratings)?;
        write_json_map(&directory.join(CACHE_USER_FILE), &state.my_ratings)?;
        write_json_map(&directory.join(CACHE_PENDING_FILE), &state.ratings_to_send)
    }

    pub fn deserialize_cache(&self, directory: &Path) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        load_json_map(&directory.join(CACHE_AVG_FILE), &mut state.avg_ratings);
        load_json_map(&directory.join(CACHE_USER_FILE), &mut state.my_ratings);
        load_json_map(&directory.join(CACHE_PENDING_FILE), &mut state.ratings_to_send);
    }

    pub fn clear_ratings(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.ratings_to_send.clear();
        state.my_ratings.clear();
        state.avg_ratings.clear();
    }

    /// `UninstallerRatingManager.DeleteCache`.
    pub fn delete_cache(directory: &Path) {
        let _ = fs::remove_file(directory.join(CACHE_AVG_FILE));
        let _ = fs::remove_file(directory.join(CACHE_USER_FILE));
        let _ = fs::remove_file(directory.join(CACHE_PENDING_FILE));
    }
}

fn write_json_map(path: &Path, map: &BTreeMap<u64, i32>) -> Result<(), String> {
    let text = serde_json::to_string(map).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())
}

fn load_json_map(path: &Path, target: &mut BTreeMap<u64, i32>) {
    let result = (|| -> Result<(), String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let loaded: BTreeMap<u64, i32> =
            serde_json::from_str(&text).map_err(|e| e.to_string())?;
        target.clear();
        for (k, v) in loaded {
            target.insert(k, v);
        }
        Ok(())
    })();
    if let Err(e) = result {
        // C# prints the caught exception and leaves the target untouched.
        println!("{e}");
    }
}

/// `UninstallerRatingManager.Utils.StableHash`: MD5 over UTF-8, first and
/// second uint64 (little-endian) XORed.
pub fn stable_hash(value: Option<&str>) -> u64 {
    let Some(value) = value else {
        return 0;
    };
    let digest = md5(value.as_bytes());
    let first = u64::from_le_bytes(digest[0..8].try_into().unwrap());
    let second = u64::from_le_bytes(digest[8..16].try_into().unwrap());
    first ^ second
}

/// RFC 1321 MD5.
pub fn md5(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];
    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            m[i] = u32::from_le_bytes(word.try_into().unwrap());
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add(
                a.wrapping_add(f)
                    .wrapping_add(K[i])
                    .wrapping_add(m[g])
                    .rotate_left(S[i]),
            );
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

/// Location of the cache files (`Program.AssemblyLocation`).
pub fn assembly_location() -> PathBuf {
    if let Ok(dir) = std::env::var("BCU_ASSEMBLY_LOCATION") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rating_entry_thresholds() {
        assert_eq!(RatingEntry::to_rating(-10), UninstallerRating::Bad);
        assert_eq!(RatingEntry::to_rating(-6), UninstallerRating::Bad);
        // C# integer division truncates toward zero: (-10+0)/2 == -5.
        assert_eq!(RatingEntry::to_rating(-5), UninstallerRating::Bad);
        assert_eq!(RatingEntry::to_rating(0), UninstallerRating::Neutral);
        assert_eq!(RatingEntry::to_rating(4), UninstallerRating::Neutral);
        assert_eq!(RatingEntry::to_rating(5), UninstallerRating::Good);
        assert_eq!(RatingEntry::to_rating(10), UninstallerRating::Good);
    }

    #[test]
    fn star_count_matches_renderer() {
        assert_eq!(RatingEntry::star_count(-9.0), 1);
        assert_eq!(RatingEntry::star_count(0.0), 2);
        assert_eq!(RatingEntry::star_count(7.9), 3);
        assert_eq!(RatingEntry::star_count(8.0), 4);
        assert_eq!(RatingEntry::star_count(10.0), 4);
    }

    #[test]
    fn md5_known_vectors() {
        let hex = |d: [u8; 16]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex(md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            hex(md5(b"The quick brown fox jumps over the lazy dog")),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
    }

    #[test]
    fn stable_hash_xors_two_uint64s() {
        assert_eq!(stable_hash(None), 0);
        let digest = md5(b"hello");
        let expected = u64::from_le_bytes(digest[0..8].try_into().unwrap())
            ^ u64::from_le_bytes(digest[8..16].try_into().unwrap());
        assert_eq!(stable_hash(Some("hello")), expected);
    }

    #[test]
    fn manager_set_get_and_cache_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "bcu_rating_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();

        let manager = UninstallerRatingManager::new(42).unwrap();
        assert!(manager.set_my_rating("", UninstallerRating::Good).is_err());
        assert!(manager
            .set_my_rating("app", UninstallerRating::Unknown)
            .is_err());
        manager
            .set_my_rating("app", UninstallerRating::Good)
            .unwrap();
        assert_eq!(manager.user_rating_count(), 1);
        let entry = manager.get_rating("app");
        assert_eq!(entry.my_rating, Some(10));
        assert_eq!(entry.average_rating, None);

        manager.serialize_cache(&dir).unwrap();
        let requests = manager.pending_upload_requests().unwrap();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].0.starts_with("SetUserRating?userId=42&appId="));
        assert!(requests[0].0.ends_with("&rating=10"));
        assert_eq!(manager.pending_upload_requests(), None);

        let restored = UninstallerRatingManager::new(42).unwrap();
        restored.deserialize_cache(&dir);
        assert_eq!(restored.user_rating_count(), 1);
        assert_eq!(restored.get_rating("app").my_rating, Some(10));

        let avg = [AverageRatingEntry {
            average_rating: 5,
            app_id: stable_hash(Some("app")),
        }];
        restored.apply_fetched(&avg, None);
        assert_eq!(restored.remote_rating_count(), 1);
        assert_eq!(restored.get_rating("app").average_rating, Some(5));

        UninstallerRatingManager::delete_cache(&dir);
        assert!(!dir.join(CACHE_AVG_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

// --- RatingManagerWrapper ---------------------------------------------------

/// Localised strings used by the ratings wrapper.
pub const RATE_TITLE_COUNTED: &str = "{0} applications";

/// `RatingManagerWrapper`. Holds the rating manager plus the settings subset
/// the wrapper consults; the WinForms column/click wiring lives in `rcu-gui`.
pub struct RatingManagerWrapper {
    pub manager: UninstallerRatingManager,
    pub misc_user_ratings: bool,
    pub misc_rating_cache_date: app_model::date_time::DateTimeValue,
    /// `_CacheUpdateRate` (default `TimeSpan.FromHours(6)` in Settings.Designer).
    pub cache_update_rate_hours: f64,
}

impl RatingManagerWrapper {
    pub fn new(user_id: u64, misc_user_ratings: bool) -> Result<Self, String> {
        Ok(Self {
            manager: UninstallerRatingManager::new(user_id)?,
            misc_user_ratings,
            misc_rating_cache_date: app_model::date_time::DateTimeValue::MIN_VALUE,
            cache_update_rate_hours: 6.0,
        })
    }

    /// Column aspect getter: `RatingId` empty -> `NotAvailable`, else the
    /// manager's entry.
    pub fn column_rating(&self, rating_id: Option<&str>) -> RatingEntry {
        match rating_id {
            None => RatingEntry::not_available(),
            Some(id) if id.is_empty() => RatingEntry::not_available(),
            Some(id) => self.manager.get_rating(id),
        }
    }

    /// Column group key getter.
    pub fn group_key(&self, rating_id: Option<&str>) -> String {
        let rating_id = match rating_id {
            Some(id) if !id.is_empty() => id,
            _ => return crate::application_list::NOT_AVAILABLE.to_string(),
        };
        if !self.misc_user_ratings || self.manager.remote_rating_count() == 0 {
            return crate::application_list::NOT_AVAILABLE.to_string();
        }
        let rating = self.manager.get_rating(rating_id);
        if let Some(my) = rating.my_rating {
            format!(
                "Your rating: {}",
                rating_name_for(RatingEntry::to_rating(my))
            )
        } else if let Some(avg) = rating.average_rating {
            format!(
                "Average rating: {}",
                rating_name_for(RatingEntry::to_rating(avg))
            )
        } else {
            "Unknown".to_string()
        }
    }

    /// `RateEntries` title line: single entry uses its `DisplayName`, multiple
    /// entries use the counted resource.
    pub fn rate_title(entries: &[app_model::entry::ApplicationUninstallerEntry]) -> String {
        if entries.len() == 1 {
            entries[0].display_name()
        } else {
            RATE_TITLE_COUNTED.replace("{0}", &entries.len().to_string())
        }
    }

    /// `RateEntries` body after the popup returned `rating` (`Unknown` cancels).
    /// Returns how many entries were rated.
    pub fn apply_rate(
        &self,
        entries: &[app_model::entry::ApplicationUninstallerEntry],
        rating: UninstallerRating,
    ) -> usize {
        if rating == UninstallerRating::Unknown {
            return 0;
        }
        let mut count = 0;
        for entry in entries {
            if let Some(rid) = entry.rating_id() {
                if !rid.is_empty() && self.manager.set_my_rating(&rid, rating).is_ok() {
                    count += 1;
                }
            }
        }
        count
    }

    /// `InitializeRatings` fetch gate: skip when cached ratings are fresh or
    /// the network is unavailable.
    pub fn should_fetch(&self, now: app_model::date_time::DateTimeValue, network_available: bool) -> bool {
        if self.manager.remote_rating_count() > 0 {
            let hours = self.misc_rating_cache_date.total_hours_since(
                app_model::date_time::DateTimeValue::MIN_VALUE,
            );
            let elapsed = (self.misc_rating_cache_date.ticks() - now.ticks()).abs() as f64
                / (10_000_000.0 * 3600.0);
            let _ = hours;
            if elapsed < self.cache_update_rate_hours {
                return false;
            }
        }
        network_available
    }

    /// `FlushRatings`.
    pub fn flush_ratings(&mut self, directory: &std::path::Path) {
        self.manager.clear_ratings();
        UninstallerRatingManager::delete_cache(directory);
        self.misc_rating_cache_date = app_model::date_time::DateTimeValue::MIN_VALUE;
    }
}

fn rating_name_for(rating: UninstallerRating) -> &'static str {
    match rating {
        UninstallerRating::Unknown => "Unknown",
        UninstallerRating::Neutral => "Neutral",
        UninstallerRating::Bad => "Bad",
        UninstallerRating::Good => "Good",
    }
}
