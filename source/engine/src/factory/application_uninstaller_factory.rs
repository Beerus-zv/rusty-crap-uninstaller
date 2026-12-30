//! Port of `UninstallTools/Factory/ApplicationUninstallerFactory.cs`.

use std::sync::Arc;

use app_model::config::UninstallToolsGlobalConfig;
use app_model::entry::ApplicationUninstallerEntry;
use app_model::localisation;
use app_model::progress::{
    ListGenerationCallback, ListGenerationProgress, WorkCancelled,
};
use app_model::startup::StartupEntryBase;

use super::application_entry_tools::are_entries_related;
use super::application_uninstaller_factory_cache::{
    with_app_info_cache,
};
use super::chocolatey_factory::ChocolateyFactory;
use super::concurrent_application_factory::ConcurrentApplicationFactory;
use super::directory_factory::DirectoryFactory;
use super::factory_threaded_helpers::generate_missing_information;
use super::i_uninstaller_factory::{IIndependantUninstallerFactory, IUninstallerFactory};
use super::oculus_factory::OculusFactory;
use super::predefined_factory::PredefinedFactory;
use super::registry_factory::RegistryFactory;
use super::scoop_factory::ScoopFactory;
use super::script_factory::ScriptFactory;
use super::steam_factory::SteamFactory;
use super::store_app_factory::StoreAppFactory;
use super::windows_feature_factory::WindowsFeatureFactory;
use super::windows_update_factory::WindowsUpdateFactory;
use crate::infoadders::manager::InfoAdderManager;
use crate::startup;

/// `MergeResults(baseEntries, newResults, progressCallback)`.
///
/// Earlier matches win, ties broken by the earlier entry in `base_entries`
/// (LINQ `OrderByDescending` is a stable sort). Matching entries are merged
/// into the new entry, then the new entry is dropped. Unmatched entries are
/// appended after the loop.
pub fn merge_results(
    base_entries: &mut Vec<ApplicationUninstallerEntry>,
    new_results: Vec<ApplicationUninstallerEntry>,
    progress_callback: Option<&ListGenerationCallback>,
) -> Result<(), WorkCancelled> {
    let info_adder = InfoAdderManager::new();
    let mut new_to_add: Vec<ApplicationUninstallerEntry> = Vec::new();
    let total = new_results.len() as i32;

    for (progress, entry) in new_results.into_iter().enumerate() {
        if let Some(callback) = progress_callback {
            let report = ListGenerationProgress::new(progress as i32, total, "");
            callback(&report)?;
        }

        let mut best: Option<(i32, usize)> = None;
        for (idx, x) in base_entries.iter().enumerate() {
            let score = are_entries_related(x, &entry);
            if score >= 1 {
                match best {
                    Some((best_score, _)) if best_score >= score => {}
                    _ => best = Some((score, idx)),
                }
            }
        }

        if let Some((_, idx)) = best {
            let mut entry = entry;
            if base_entries[idx].uninstall_possible() {
                entry.uninstaller_kind = app_model::uninstaller_type::UninstallerType::Unknown;
            }
            info_adder.copy_missing_information(&mut base_entries[idx], &entry);
            continue;
        }

        new_to_add.push(entry);
    }

    base_entries.extend(new_to_add);
    Ok(())
}

fn apply_cache(entries: &mut [ApplicationUninstallerEntry]) {
    let Some((hits, count)) = with_app_info_cache(|cache| {
        let info_adder = InfoAdderManager::new();
        let mut hits = 0usize;
        for entry in entries.iter_mut() {
            if let Some(matched) = cache.try_get_cached_item(entry) {
                info_adder.copy_missing_information(entry, &matched);
                hits += 1;
            }
        }
        (hits, entries.len())
    }) else {
        return;
    };
    eprintln!("Cache hits: {hits}/{count}");
}

fn try_get_misc_factories() -> Vec<Box<dyn IIndependantUninstallerFactory>> {
    // Mirrors `ReflectionTools.GetTypesImplementingBase<IIndependantUninstallerFactory>()`
    // which returns the 9 concrete factories in assembly order (alphabetical
    // by source file in the SDK-style project).
    let candidates: Vec<Box<dyn IIndependantUninstallerFactory>> = vec![
        Box::new(ChocolateyFactory),
        Box::new(OculusFactory),
        Box::new(PredefinedFactory),
        Box::new(ScoopFactory),
        Box::new(ScriptFactory),
        Box::new(SteamFactory),
        Box::new(StoreAppFactory),
        Box::new(WindowsFeatureFactory),
        Box::new(WindowsUpdateFactory),
    ];
    candidates
        .into_iter()
        .filter(|f| f.is_enabled())
        .collect()
}

fn get_misc_uninstaller_entries(progress_callback: &ListGenerationCallback) -> Vec<ApplicationUninstallerEntry> {
    let mut other_results: Vec<ApplicationUninstallerEntry> = Vec::new();
    let misc_factories = try_get_misc_factories();
    let total = misc_factories.len() as i32;

    for (progress, factory) in misc_factories.into_iter().enumerate() {
        let report =
            ListGenerationProgress::new(progress as i32, total, factory.display_name());
        if progress_callback(&report).is_err() {
            return other_results;
        }
        let output = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            factory.get_uninstaller_entries(None)
        }));
        match output {
            Ok(entries) => {
                let _ = merge_results(&mut other_results, entries, None);
            }
            Err(_) => {
                eprintln!("Error while running misc factory");
            }
        }
    }

    other_results
}

/// `AttachStartupEntries(uninstallers, startupEntries)`.
pub fn attach_startup_entries(
    uninstallers: &mut [ApplicationUninstallerEntry],
    startup_entries: &[StartupEntryBase],
) {
    for x in uninstallers.iter_mut() {
        x.startup_entries = Vec::new();
    }
    startup::assign_startup_entries(uninstallers, startup_entries);
}

/// `ApplicationUninstallerFactory.GetUninstallerEntries(callback)`.
pub fn get_uninstaller_entries(
    callback: &ListGenerationCallback,
) -> Result<Vec<ApplicationUninstallerEntry>, WorkCancelled> {
    const TOTAL_STEP_COUNT: i32 = 8;
    let mut current_step: i32 = 1;
    crate::infoadders::fast_size_generator::clear_size_cache();
    crate::infoadders::app_executables_searcher::clear_scan_cache();
    crate::win::icon::clear_icon_cache();

    let mut concurrent_factory = ConcurrentApplicationFactory::new(Box::new(|progress_cb| {
        let cb = progress_cb
            .cloned()
            .unwrap_or_else(|| Arc::new(|_| Ok(())));
        get_misc_uninstaller_entries(&cb)
    }));

    let result = (|| -> Result<Vec<ApplicationUninstallerEntry>, WorkCancelled> {
        // Find msi products ---------------------------------------------------------------------------------------
        let msi_progress = ListGenerationProgress::new(
            current_step,
            TOTAL_STEP_COUNT,
            localisation::PROGRESS_MSI,
        );
        current_step += 1;
        callback(&msi_progress)?;
        let msi_products = kloc_tools::io::msi_tools::msi_enum_products();
        let mut msi_guid_count = 0i32;
        for _ in &msi_products {
            msi_guid_count += 1;
            let mut report = msi_progress.clone();
            report.inner = Some(Box::new(ListGenerationProgress::new(
                0,
                -1,
                localisation::PROGRESS_MSI_SUB.replace(
                    "{0}",
                    &msi_guid_count.to_string(),
                ),
            )));
            callback(&report)?;
        }

        // Run some factories in a separate thread -----------------------------------------------------------------
        concurrent_factory.start();
        // Start populating lookups now before they are needed since they can take a few seconds
        std::thread::spawn(|| {
            kloc_tools::io::msi_tools::init_lookups();
        });

        // Find stuff mentioned in registry ------------------------------------------------------------------------
        let mut registry_results: Vec<ApplicationUninstallerEntry>;
        if UninstallToolsGlobalConfig::scan_registry() {
            let reg_progress = ListGenerationProgress::new(
                current_step,
                TOTAL_STEP_COUNT,
                localisation::PROGRESS_REGISTRY,
            );
            current_step += 1;
            callback(&reg_progress)?;

            let registry_factory = RegistryFactory::new(msi_products.clone());
            let progress_cb: ListGenerationCallback = {
                let reg_progress = reg_progress.clone();
                let callback = callback.clone();
                Arc::new(move |report: &ListGenerationProgress| {
                    let mut outer = reg_progress.clone();
                    outer.inner = Some(Box::new(report.clone()));
                    callback(&outer)
                })
            };
            registry_results = registry_factory.get_uninstaller_entries(Some(&progress_cb));

            // Fill in install locations for DirectoryFactory to improve speed and quality of results
            if super::application_uninstaller_factory_cache::app_info_cache_enabled() {
                apply_cache(&mut registry_results);
            }

            let install_loc_add_progress = ListGenerationProgress::new(
                current_step,
                TOTAL_STEP_COUNT,
                localisation::PROGRESS_GATHER_UNINSTALLER_INFO,
            );
            current_step += 1;
            callback(&install_loc_add_progress)?;

            let progress_cb: ListGenerationCallback = {
                let install_loc_add_progress = install_loc_add_progress.clone();
                let callback = callback.clone();
                Arc::new(move |report: &ListGenerationProgress| {
                    let mut outer = install_loc_add_progress.clone();
                    outer.inner = Some(Box::new(report.clone()));
                    callback(&outer)
                })
            };
            generate_missing_information(
                &mut registry_results,
                None,
                true,
                Some(&progress_cb),
            );
        } else {
            registry_results = Vec::new();
        }

        // Look for entries on drives, based on info in registry. ----------------------------------------------------
        let drive_results: Vec<ApplicationUninstallerEntry>;
        if UninstallToolsGlobalConfig::scan_drives() {
            let drive_progress = ListGenerationProgress::new(
                current_step,
                TOTAL_STEP_COUNT,
                localisation::PROGRESS_DRIVE_SCAN,
            );
            current_step += 1;
            callback(&drive_progress)?;

            let drive_factory = DirectoryFactory::new(registry_results.clone());
            let progress_cb: ListGenerationCallback = {
                let drive_progress = drive_progress.clone();
                let callback = callback.clone();
                Arc::new(move |report: &ListGenerationProgress| {
                    let mut outer = drive_progress.clone();
                    outer.inner = Some(Box::new(report.clone()));
                    callback(&outer)
                })
            };
            drive_results = drive_factory.get_uninstaller_entries(Some(&progress_cb));
        } else {
            drive_results = Vec::new();
        }

        // Join up with the thread ----------------------------------------------------------------------------------
        let misc_progress = ListGenerationProgress::new(
            current_step,
            TOTAL_STEP_COUNT,
            localisation::PROGRESS_APP_STORES,
        );
        current_step += 1;
        callback(&misc_progress)?;
        let other_results = concurrent_factory.get_results(callback, misc_progress)?;

        // Handle duplicate entries ----------------------------------------------------------------------------------
        let merge_progress = ListGenerationProgress::new(
            current_step,
            TOTAL_STEP_COUNT,
            localisation::PROGRESS_MERGING,
        );
        current_step += 1;
        callback(&merge_progress)?;
        let mut merged_results = registry_results;
        {
            let merge_progress = merge_progress.clone();
            let callback = callback.clone();
            let stores_cb: ListGenerationCallback = Arc::new(move |report| {
                let mut report = report.clone();
                report.total_count *= 2;
                report.message = localisation::PROGRESS_MERGING_STORES.to_string();
                let mut outer = merge_progress.clone();
                outer.inner = Some(Box::new(report));
                callback(&outer)
            });
            merge_results(&mut merged_results, other_results, Some(&stores_cb))?;
        }
        // Make sure to merge driveResults last
        {
            let merge_progress = merge_progress.clone();
            let callback = callback.clone();
            let drives_cb: ListGenerationCallback = Arc::new(move |report| {
                let mut report = report.clone();
                report.current_count += report.total_count;
                report.total_count *= 2;
                report.message = localisation::PROGRESS_MERGING_DRIVES.to_string();
                let mut outer = merge_progress.clone();
                outer.inner = Some(Box::new(report));
                callback(&outer)
            });
            merge_results(&mut merged_results, drive_results, Some(&drives_cb))?;
        }

        // Fill in any missing information -------------------------------------------------------------------------
        if super::application_uninstaller_factory_cache::app_info_cache_enabled() {
            apply_cache(&mut merged_results);
        }

        let info_add_progress = ListGenerationProgress::new(
            current_step,
            TOTAL_STEP_COUNT,
            localisation::PROGRESS_GENERATING_INFO,
        );
        current_step += 1;
        callback(&info_add_progress)?;
        {
            let progress_cb: ListGenerationCallback = {
                let info_add_progress = info_add_progress.clone();
                let callback = callback.clone();
                Arc::new(move |report: &ListGenerationProgress| {
                    let mut outer = info_add_progress.clone();
                    outer.inner = Some(Box::new(report.clone()));
                    callback(&outer)
                })
            };
            generate_missing_information(
                &mut merged_results,
                Some(&msi_products),
                false,
                Some(&progress_cb),
            );
        }

        // Cache missing information to speed up future scans
        if super::application_uninstaller_factory_cache::app_info_cache_enabled() {
            with_app_info_cache(|cache| {
                for entry in &merged_results {
                    cache.try_cache_item(entry);
                }
                if let Err(e) = cache.save() {
                    eprintln!("Failed to save cache: {e}");
                }
            });
        }

        // Detect startups and attach them to uninstaller entries ----------------------------------------------------
        let startups_progress = ListGenerationProgress::new(
            current_step,
            TOTAL_STEP_COUNT,
            localisation::PROGRESS_STARTUP,
        );
        callback(&startups_progress)?;
        let mut startup_entries: Vec<StartupEntryBase> = Vec::new();

        type StartupFactory = (
            &'static str,
            fn() -> Vec<StartupEntryBase>,
        );
        let factories: [StartupFactory; 4] = [
            (localisation::STARTUP_ENTRIES, startup::normal::get_startup_items),
            (
                localisation::STARTUP_SHORT_NAME_TASK,
                startup::task::get_task_startup_entries,
            ),
            (
                localisation::STARTUP_SHORT_NAME_BROWSER_HELPER,
                startup::browser::get_browser_helpers,
            ),
            (
                localisation::STARTUP_SHORT_NAME_SERVICE,
                startup::service::get_service_entries,
            ),
        ];
        let factory_count = factories.len() as i32;
        for (i, (name, factory)) in factories.iter().enumerate() {
            let mut report = startups_progress.clone();
            report.inner = Some(Box::new(ListGenerationProgress::new(
                i as i32,
                factory_count,
                *name,
            )));
            callback(&report)?;
            match std::panic::catch_unwind(*factory) {
                Ok(entries) => startup_entries.extend(entries),
                Err(_) => eprintln!("Failed to get startup entries from {name}"),
            }
        }

        {
            let mut report = startups_progress.clone();
            report.inner = Some(Box::new(ListGenerationProgress::new(
                1,
                1,
                localisation::PROGRESS_MERGING,
            )));
            callback(&report)?;
        }
        let merged_snapshot = merged_results.clone();
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut tmp = merged_snapshot;
            attach_startup_entries(&mut tmp, &startup_entries);
            tmp
        })) {
            Ok(updated) => merged_results = updated,
            Err(_) => eprintln!("Failed to attach startup entries"),
        }

        Ok(merged_results)
    })();

    concurrent_factory.dispose();
    result
}
