//! Port of `UninstallTools/Factory/FactoryThreadedHelpers.cs`.

use std::path::Path;
use std::sync::Arc;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::progress::{ListGenerationCallback, ThreadedWorkSpreader};
use kloc_tools::native::wmi::{query, WmiValue};
use kloc_tools::tools::guid_tools::GuidBytes;

use super::application_uninstaller_factory::merge_results;
use super::directory_factory::DirectoryFactory;
use super::factory_tools::check_is_valid;
use crate::infoadders::manager::InfoAdderManager;

/// `FactoryThreadedHelpers.MaxThreadsPerDrive`.
pub const MAX_THREADS_PER_DRIVE: usize = 2;

/// `DirectoryInfo.Root.Name`: for `C:\a\b` this is `C:\`; for a UNC path the
/// root is `\\server\share`.
fn directory_root_name(path: &str) -> String {
    let path = path.trim();
    if let Some(rest) = path.strip_prefix("\\\\") {
        let mut parts = rest.split('\\');
        let server = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        return format!("\\\\{server}\\{share}");
    }
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        return format!("{}:\\", &path[..1]);
    }
    "\\".to_string()
}

/// `FactoryThreadedHelpers.SplitByPhysicalDrives<TData>`.
///
/// Returns one bucket per physical drive group plus a trailing bucket with
/// leftovers. On any WMI failure the whole input is returned as one bucket.
fn split_by_physical_drives<TData: Clone>(
    items_to_scan: &[TData],
    location_getter: &dyn Fn(&TData) -> String,
) -> Vec<Vec<TData>> {
    let mut output: Vec<Vec<TData>> = Vec::new();
    let attempt = (|| -> Result<Vec<Vec<TData>>, String> {
        let dtp_rows = query(
            "root\\CIMV2",
            "SELECT * FROM Win32_DiskDriveToDiskPartition",
            &["Antecedent", "Dependent"],
        )?;
        let ltp_rows = query(
            "root\\CIMV2",
            "SELECT * FROM Win32_LogicalDiskToPartition",
            &["Antecedent", "Dependent"],
        )?;

        let as_str = |v: Option<&WmiValue>| -> Option<String> {
            match v {
                Some(WmiValue::Str(s)) => Some(s.clone()),
                _ => None,
            }
        };

        let mut dtp: Vec<(String, String)> = Vec::new();
        for row in &dtp_rows {
            if let (Some(drive), Some(partition)) =
                (as_str(row.get("Antecedent")), as_str(row.get("Dependent")))
            {
                dtp.push((drive, partition));
            }
        }
        let mut ltp: Vec<(String, String)> = Vec::new();
        for row in &ltp_rows {
            if let (Some(partition), Some(logical)) =
                (as_str(row.get("Antecedent")), as_str(row.get("Dependent")))
            {
                ltp.push((partition, logical));
            }
        }

        // Join ltp with dtp on Partition. LogicalName = last non-empty quoted
        // segment of LogicalDrive plus a trailing backslash.
        struct Correlated {
            drive: String,
            logical_name: String,
        }
        let mut correlated: Vec<Correlated> = Vec::new();
        for (ltp_partition, logical_drive) in &ltp {
            let last = logical_drive
                .split('"')
                .filter(|s| !s.is_empty())
                .last();
            let logical_name = match last {
                Some(l) if !l.is_empty() => format!("{l}\\"),
                _ => continue,
            };
            for (drive, dtp_partition) in &dtp {
                if dtp_partition == ltp_partition {
                    correlated.push(Correlated {
                        drive: drive.clone(),
                        logical_name: logical_name.clone(),
                    });
                }
            }
        }

        // Group by drive, preserving first-seen order.
        let mut drive_groups: Vec<(String, Vec<String>)> = Vec::new();
        for c in correlated {
            if let Some(group) = drive_groups.iter_mut().find(|(d, _)| *d == c.drive) {
                group.1.push(c.logical_name);
            } else {
                drive_groups.push((c.drive, vec![c.logical_name]));
            }
        }

        // Input list with root names.
        let mut input_list: Vec<(String, TData)> = items_to_scan
            .iter()
            .map(|x| (directory_root_name(&location_getter(x)), x.clone()))
            .collect();

        let mut out: Vec<Vec<TData>> = Vec::new();
        for (_, logical_names) in &drive_groups {
            let filtered: Vec<(String, TData)> = input_list
                .iter()
                .filter(|(name, _)| {
                    logical_names
                        .iter()
                        .any(|ln| ln.eq_ignore_ascii_case(name))
                })
                .cloned()
                .collect();
            input_list.retain(|(name, _)| {
                !logical_names
                    .iter()
                    .any(|ln| ln.eq_ignore_ascii_case(name))
            });
            out.push(filtered.into_iter().map(|(_, x)| x).collect());
        }
        // Bundle leftovers as a single drive.
        out.push(input_list.into_iter().map(|(_, x)| x).collect());
        Ok(out)
    })();

    match attempt {
        Ok(out) => out,
        Err(e) => {
            eprintln!("Failed to get logical disk to physical drive relationships - {e}");
            output.clear();
            output.push(items_to_scan.to_vec());
            output
        }
    }
}

fn progress_callback_or_noop(callback: Option<&ListGenerationCallback>) -> ListGenerationCallback {
    match callback {
        Some(cb) => cb.clone(),
        None => Arc::new(|_| Ok(())),
    }
}

/// `FactoryThreadedHelpers.DriveApplicationScan`.
pub(crate) fn drive_application_scan(
    progress_callback: Option<&ListGenerationCallback>,
    dirs_to_skip: &[String],
    items_to_scan: &[String],
) -> Vec<ApplicationUninstallerEntry> {
    let divided_items = split_by_physical_drives(items_to_scan, &|d| d.clone());

    let skip_list = dirs_to_skip.to_vec();
    let work_logic = Arc::new(move |data: &String, state: &mut Vec<ApplicationUninstallerEntry>| {
        let path = Path::new(data);
        if UninstallToolsGlobalConfig::is_system_directory(data) {
            return;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.to_lowercase().starts_with("windows") {
            return;
        }

        let detected =
            DirectoryFactory::try_create_from_directory_with_skip(Path::new(data), &skip_list);
        let _ = merge_results(state, detected, None);
    });

    let state_generator = Arc::new(|list: &[String]| Vec::with_capacity(list.len()));
    let name_getter = Arc::new(|data: &String| Some(data.clone()));
    let mut spreader =
        ThreadedWorkSpreader::new(MAX_THREADS_PER_DRIVE, work_logic, state_generator, name_getter)
            .expect("MaxThreadsPerDrive is 2");

    spreader.start(&divided_items, progress_callback_or_noop(progress_callback));

    let mut results: Vec<ApplicationUninstallerEntry> = Vec::new();
    for worker_results in spreader.join() {
        let _ = merge_results(&mut results, worker_results, None);
    }
    results
}

/// `FactoryThreadedHelpers.GenerateMissingInformation`.
///
/// The C# version mutates the list entries in place from worker threads. The
/// port snapshots the entries, sends indices through the work spreader, and
/// writes the updated entries back at their original positions so ordering is
/// preserved.
pub(crate) fn generate_missing_information(
    entries: &mut [ApplicationUninstallerEntry],
    msi_products: Option<&[GuidBytes]>,
    skip_run_last: bool,
    progress_callback: Option<&ListGenerationCallback>,
) {
    if entries.is_empty() {
        return;
    }

    let snapshot: Arc<Vec<ApplicationUninstallerEntry>> = Arc::new(entries.to_vec());
    let msi_owned: Option<Arc<Vec<GuidBytes>>> = msi_products.map(|p| Arc::new(p.to_vec()));
    let c_drive = directory_root_name(
        &std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string()),
    );

    // Split entries by the drive of their install/uninstaller location.
    let indices: Vec<usize> = (0..snapshot.len()).collect();
    let snap_for_split = Arc::clone(&snapshot);
    let divided_items = split_by_physical_drives(&indices, &move |&idx| {
        let entry = &snap_for_split[idx];
        let loc = entry
            .install_location()
            .or_else(|| entry.uninstaller_location())
            .unwrap_or("");
        if !loc.is_empty() {
            return loc.to_string();
        }
        c_drive.clone()
    });

    let snap_for_work = Arc::clone(&snapshot);
    let work_logic = Arc::new(
        move |idx: &usize, state: &mut Vec<(usize, ApplicationUninstallerEntry)>| {
            let mut entry = snap_for_work[*idx].clone();
            let info_adder = InfoAdderManager::new();
            info_adder.add_missing_information(&mut entry, skip_run_last);
            if let Some(products) = &msi_owned {
                entry.is_valid = check_is_valid(&entry, Some(products.as_slice()));
            }
            state.push((*idx, entry));
        },
    );
    let state_generator = Arc::new(|list: &[usize]| Vec::with_capacity(list.len()));
    let snap_for_name = Arc::clone(&snapshot);
    let name_getter = Arc::new(move |idx: &usize| {
        let entry = &snap_for_name[*idx];
        Some(
            entry
                .raw_display_name()
                .map(str::to_string)
                .or_else(|| entry.rating_id())
                .unwrap_or_default(),
        )
    });

    let mut spreader =
        ThreadedWorkSpreader::new(MAX_THREADS_PER_DRIVE, work_logic, state_generator, name_getter)
            .expect("MaxThreadsPerDrive is 2");
    spreader.start(&divided_items, progress_callback_or_noop(progress_callback));

    for worker_results in spreader.join() {
        for (idx, entry) in worker_results {
            if idx < entries.len() {
                entries[idx] = entry;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_name_handles_drive_and_unc() {
        assert_eq!(directory_root_name("C:\\Program Files\\App"), "C:\\");
        assert_eq!(directory_root_name("D:\\Games"), "D:\\");
        assert_eq!(directory_root_name("\\\\server\\share\\dir"), "\\\\server\\share");
        assert_eq!(directory_root_name("relative"), "\\");
    }
}
