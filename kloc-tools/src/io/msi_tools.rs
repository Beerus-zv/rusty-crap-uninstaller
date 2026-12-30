//! Port of `Klocman.IO.MsiTools` (C# `IO/MsiTools.cs`).

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use crate::extensions::string_ext;
use crate::native::msi_wrapper as msi;
use crate::tools::guid_tools::{self, GuidBytes};

const GUID_REGISTRY_FORMAT_PATTERN: [usize; 11] = [8, 4, 4, 2, 2, 2, 2, 2, 2, 2, 2];

/// C# `Guid.ToString("B")` â€” `{xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx}`.
pub fn guid_to_b_string(g: &GuidBytes) -> String {
    format!("{{{}}}", guid_tools::format_guid(g))
}

/// C# `Guid.ToString("N")` â€” dashes removed.
pub fn guid_to_n_string(g: &GuidBytes) -> String {
    guid_tools::format_guid(g).replace('-', "")
}

/// `MsiTools.MsiEnumProducts` â€” yields each product code; invalid GUIDs are
/// printed exactly like the C# `Console.WriteLine`.
pub fn msi_enum_products() -> Vec<GuidBytes> {
    let mut out = Vec::new();
    let mut idx: u32 = 0;
    loop {
        match msi::msi_enum_products(idx) {
            Ok(guid_string) => {
                match guid_tools::guid_try_parse(&guid_string) {
                    Some(guid) => out.push(guid),
                    None => println!("Invalid MSI guid in MsiEnumProducts: {guid_string}"),
                }
                idx = idx.wrapping_add(1);
            }
            Err(_) => break,
        }
    }
    out
}

/// `MsiTools.MsiGetProductInfo` â€” `Ok(None)` when the API returns non-zero.
pub fn msi_get_product_info(product_code: &GuidBytes, property: &str) -> Option<String> {
    msi::msi_get_product_info(&guid_to_b_string(product_code), property)
}

/// `MsiTools.ConvertBetweenUpgradeAndProductCode`.
pub fn convert_between_upgrade_and_product_code(from: &GuidBytes) -> GuidBytes {
    let n = guid_to_n_string(from);
    let reversed = match string_ext::reverse(&n, &GUID_REGISTRY_FORMAT_PATTERN) {
        Ok(s) => s,
        Err(_) => n,
    };
    guid_tools::guid_try_parse(&reversed).unwrap_or(guid_tools::EMPTY)
}

/// `MsiTools.GetCertificate` â€” returns the DER-encoded certificate bytes.
///
/// The C# wraps the `CERT_CONTEXT` in `X509Certificate2`; parsing to a
/// certificate object belongs to the engine layer. `None` when the product
/// isn't installed locally or has no signature.
pub fn get_certificate(product_code: &GuidBytes) -> Option<Vec<u8>> {
    let local_package =
        msi_get_product_info(product_code, msi::install_property::LOCALPACKAGE)?;
    if local_package.is_empty()
        || !std::path::Path::new(&local_package).is_absolute()
        || !std::path::Path::new(&local_package).exists()
    {
        return None;
    }
    msi::msi_get_file_signature_information(&local_package)
}

/// `MsiTools.GetAllComponents`.
pub fn get_all_components() -> Result<Vec<String>, u32> {
    let mut out = Vec::new();
    let mut i: u32 = 0;
    loop {
        match msi::msi_enum_components(i) {
            Err(msi::ERROR_NO_MORE_ITEMS) => break,
            Err(msi::ERROR_BAD_CONFIGURATION) => {
                i = i.wrapping_add(1);
                continue;
            }
            Err(e) => return Err(e),
            Ok(component) => {
                out.push(component);
                i = i.wrapping_add(1);
            }
        }
    }
    Ok(out)
}

/// `MsiTools.MsiComponentPaths`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MsiComponentPaths {
    pub filenames: Vec<String>,
    pub registry_keys: Vec<String>,
    pub registry_values: Vec<(String, String)>,
}

struct LookupState {
    /// product code (with braces, as MSI returns it) -> components.
    component_lookup: HashMap<String, Vec<String>>,
    /// component -> product code (case-insensitive key, kept as a map of
    /// lowercase key to product code).
    reverse_component_lookup: HashMap<String, String>,
}

/// Builds the componentâ†”product tables. Product-code resolution is the
/// expensive part (one `MsiGetProductCode` per component), so it is split
/// across worker threads; the original C# uses PLINQ for the same step.
fn build_lookup_state() -> LookupState {
    let components = get_all_components().unwrap_or_default();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 16)
        .min(components.len().max(1));
    let chunk_size = components.len().div_ceil(workers).max(1);
    let pairs: Vec<(String, String)> = if components.len() < 256 {
        components
            .iter()
            .filter_map(|component| {
                let product = msi::msi_get_product_code(component)?;
                if product.is_empty() {
                    None
                } else {
                    Some((component.clone(), product))
                }
            })
            .collect()
    } else {
        std::thread::scope(|scope| {
            let handles: Vec<_> = components
                .chunks(chunk_size)
                .map(|chunk| {
                    scope.spawn(move || {
                        let mut local = Vec::with_capacity(chunk.len());
                        for component in chunk {
                            if let Some(product) = msi::msi_get_product_code(component) {
                                if !product.is_empty() {
                                    local.push((component.clone(), product));
                                }
                            }
                        }
                        local
                    })
                })
                .collect();
            let mut all = Vec::with_capacity(components.len());
            for handle in handles {
                all.extend(handle.join().unwrap_or_default());
            }
            all
        })
    };

    let mut component_lookup: HashMap<String, Vec<String>> = HashMap::new();
    let mut reverse_component_lookup: HashMap<String, String> =
        HashMap::with_capacity(pairs.len());
    for (component, product) in pairs {
        // C# builds the lookup with StringComparer.OrdinalIgnoreCase. Product
        // codes are ASCII GUIDs; component names go through Unicode lowercase
        // to match the previous keying behaviour.
        component_lookup
            .entry(product.to_ascii_lowercase())
            .or_default()
            .push(component.clone());
        reverse_component_lookup
            .entry(component.to_lowercase())
            .or_insert(product);
    }
    LookupState {
        component_lookup,
        reverse_component_lookup,
    }
}

fn lookup_state() -> &'static LookupState {
    static STATE: OnceLock<LookupState> = OnceLock::new();
    STATE.get_or_init(build_lookup_state)
}

const CACHE_SHARDS: usize = 16;

fn cache_shard(component: &str) -> usize {
    // FNV-1a: cheap, deterministic, spreads MSI component names evenly.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in component.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash as usize) & (CACHE_SHARDS - 1)
}

fn component_path_cache() -> &'static [Mutex<HashMap<String, Option<String>>>; CACHE_SHARDS] {
    static CACHE: OnceLock<[Mutex<HashMap<String, Option<String>>>; CACHE_SHARDS]> =
        OnceLock::new();
    CACHE.get_or_init(|| std::array::from_fn(|_| Mutex::new(HashMap::new())))
}

/// `MsiTools.InitLookups` â€” builds the componentâ†”product tables once.
pub fn init_lookups() {
    let _ = lookup_state();
}

/// `MsiTools.GetInstalledComponentPathRaw`. Returns `None` when absent.
pub fn get_installed_component_path_raw(component: &str) -> Option<String> {
    let shard = &component_path_cache()[cache_shard(component)];
    {
        let guard = shard.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = guard.get(component) {
            return cached.clone();
        }
    }
    let state = lookup_state();
    let lower = component.to_lowercase();
    let mut result = None;
    if let Some(product) = state.reverse_component_lookup.get(&lower) {
        let (install_state, path) = msi::msi_get_component_path(product, component);
        if install_state == msi::INSTALLSTATE_LOCAL {
            result = Some(path);
        }
    }
    shard
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(component.to_string(), result.clone());
    result
}

/// `MsiTools.GetInstalledComponentPaths`.
pub fn get_installed_component_paths(product_code: &GuidBytes) -> Option<MsiComponentPaths> {
    let state = lookup_state();
    let product = guid_to_b_string(product_code).to_ascii_lowercase();
    let components = state.component_lookup.get(&product)?;
    // C# uses HashSet<string>(StringComparer.OrdinalIgnoreCase) and then
    // enumerates it in insertion order (no removals in between), so keep the
    // first-seen casing in a Vec and dedupe case-insensitively.
    let mut file_paths: Vec<String> = Vec::new();
    let mut file_seen: HashSet<String> = HashSet::new();
    let mut reg_key_paths: Vec<String> = Vec::new();
    let mut reg_key_seen: HashSet<String> = HashSet::new();
    let mut reg_val_paths: Vec<String> = Vec::new();
    let mut reg_val_seen: HashSet<String> = HashSet::new();
    let is_64_bit = crate::tools::process_tools::is_64_bit_process();
    for component in components {
        let Some(mut path) = get_installed_component_path_raw(component) else {
            continue;
        };
        let bytes = path.as_bytes();
        if bytes.len() <= 3 {
            continue;
        }
        if bytes[0].is_ascii_digit() && bytes[1].is_ascii_digit() && bytes[2] == b':' {
            let hive_id = (bytes[1] as u32).wrapping_sub('0' as u32);
            let hive_name: &str = match hive_id {
                0 => "HKEY_CLASSES_ROOT",
                1 => "HKEY_CURRENT_USER",
                2 => "HKEY_LOCAL_MACHINE",
                3 => "HKEY_USERS",
                _ => "",
            };
            path = if hive_name.is_empty() {
                format!("{hive_id}{}", &path[3..])
            } else {
                format!("{hive_name}{}", &path[3..])
            };

            // Wow6432Node redirection.
            let is_wow64 = is_64_bit && path.starts_with('0');
            if is_wow64 && !contains_ignore_ascii_case(&path, "\\wow6432node\\") {
                path = replace_case_insensitive(
                    &path,
                    r"HKEY_LOCAL_MACHINE\Software\",
                    r"HKEY_LOCAL_MACHINE\Software\Wow6432Node\",
                );
                path = replace_case_insensitive(
                    &path,
                    r"HKEY_CLASSES_ROOT\",
                    r"HKEY_CLASSES_ROOT\Wow6432Node\",
                );
            }

            if path.ends_with('\\') {
                let trimmed = path.trim_end_matches('\\').to_string();
                if reg_key_seen.insert(trimmed.to_lowercase()) {
                    reg_key_paths.push(trimmed);
                }
            } else if reg_val_seen.insert(path.to_lowercase()) {
                reg_val_paths.push(path);
            }
        } else if file_seen.insert(path.to_lowercase()) {
            file_paths.push(path);
        }
    }
    let split: Vec<(String, String)> = reg_val_paths
        .iter()
        .map(|x| {
            (
                std::path::Path::new(x)
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                std::path::Path::new(x)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            )
        })
        .collect();
    Some(MsiComponentPaths {
        filenames: file_paths,
        registry_keys: reg_key_paths,
        registry_values: split,
    })
}

fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let hay = haystack.as_bytes();
    let ndl = needle.as_bytes();
    if ndl.len() > hay.len() {
        return false;
    }
    let first = ndl[0].to_ascii_lowercase();
    let last_start = hay.len() - ndl.len();
    let mut i = 0;
    while i <= last_start {
        if hay[i].to_ascii_lowercase() == first
            && hay[i..i + ndl.len()].eq_ignore_ascii_case(ndl)
        {
            return true;
        }
        i += 1;
    }
    false
}

/// C# `string.Replace(old, new, StringComparison.OrdinalIgnoreCase)`.
fn replace_case_insensitive(input: &str, old: &str, new: &str) -> String {
    let old_lower = old.to_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    loop {
        let lower = rest.to_lowercase();
        let Some(pos) = lower.find(&old_lower) else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..pos]);
        out.push_str(new);
        rest = &rest[pos + old.len()..];
    }
    out
}

/// `MsiTools.IsInstalled`.
pub fn is_installed(product_code: &GuidBytes) -> bool {
    let state = msi::msi_query_product_state(&guid_to_b_string(product_code));
    state == msi::INSTALLSTATE_DEFAULT || state == msi::INSTALLSTATE_ABSENT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_formats() {
        let g = guid_tools::parse_guid("2f5b8c1e-0e5a-4c1d-9b3a-8b7f6a1d2e3f").unwrap();
        assert_eq!(guid_to_b_string(&g), "{2f5b8c1e-0e5a-4c1d-9b3a-8b7f6a1d2e3f}");
        assert_eq!(guid_to_n_string(&g), "2f5b8c1e0e5a4c1d9b3a8b7f6a1d2e3f");
    }

    #[test]
    fn upgrade_product_roundtrip() {
        let g = guid_tools::parse_guid("2f5b8c1e-0e5a-4c1d-9b3a-8b7f6a1d2e3f").unwrap();
        let upgrade = convert_between_upgrade_and_product_code(&g);
        let back = convert_between_upgrade_and_product_code(&upgrade);
        assert_eq!(back, g);
    }

    #[test]
    fn unknown_product_not_installed() {
        assert!(!is_installed(&guid_tools::EMPTY));
        assert!(msi_get_product_info(&guid_tools::EMPTY, msi::install_property::PRODUCTNAME).is_none());
        assert!(get_certificate(&guid_tools::EMPTY).is_none());
    }

    #[test]
    fn enum_products_parses() {
        // Every returned product code is a valid GUID.
        for g in msi_enum_products() {
            assert_eq!(g.len(), 16);
        }
    }
}
