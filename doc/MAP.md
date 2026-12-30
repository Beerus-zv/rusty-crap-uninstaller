# PORT MAP — Bulk-Crap-Uninstaller (C# → Rust)

Goal: Rusty Crap Uninstaller (RCU), pure Rust port of BCUninstaller 6.3 (engine, console, helpers, GUI on egui/eframe).
Source of truth for decisions: `DECISIONS.md`. Terms: `GLOSSARY.md`. Rules: `RULES.md`.
Session handoff: `HANDOFF.md`. Generated measured state: `rust/PORT_MAP.md`.
Cargo workspace: `rust/Cargo.toml` (all unit crates under `rust/<crate>/`).

## Entry points

| Entry | Original | Rust target |
|---|---|---|
| Console | `source/BCU-console` | `rust/app` binary `rcu-console` |
| GUI | `source/BulkCrapUninstaller` | `rust/rcu-gui` (eframe, added at GUI wave) |
| Helpers | `source/OculusHelper`, `ScriptHelper`, `SteamHelper`, `StoreAppHelper`, `WinUpdateHelper` | `rust/*-helper` binaries |
| Tools | `source/UninstallerAutomatizer`, `source/UniversalUninstaller` | `rust/automatizer`, `rust/universal-uninstaller` |
| Sample | `source/SimpleTreeMapTests` | out of scope (reference only) |

## Recorded behaviour

- `rust/app-cases/` — 84 recorded cases (12 explicit + 72 traps), original replay 84/84 (elevated, ADR-006).
- Front door `rust/app` replays 84/84 with 100% fallback to the original (`rust/app-cases/replay-report.md`).

## Units and waves

State legend: `open` | `claimed by <session> <date time>` | `done` (build + tests green; replay green).

### Wave 0 — foundations (helper libraries)

| Crate | Covers (source) | State |
|---|---|---|
| `kloc-tools` | `source/KlocTools`: `Tools/`, `Extensions/` (non-UI), `IO/`, `Native/`, `Localising/`, `Collections/`, `Events/`, `Sorters/`, `Subsystems/`, `Limited.cs`, `YesNoAsk.cs`, `DisplayMode.cs` | done (132 tests) |
| `simple-tree-map` | `source/SimpleTreeMap` treemap math (`Element`, `Slice`, `SliceMaker`, `SliceRectangle`, `SliceResult`); `TreeMap` control goes to GUI crate | done (5 tests) |
| `helper-tools` | `source/HelperTools` (`HelperTools.cs`, `LogWriter.cs`, `ResultWin32*.cs`) | done (17 tests) |
| `net-setting-binder` | `source/NetSettingBinder` | done (3 tests) |
| `portable-settings-provider` | `source/PortableSettingsProvider` | done (13 tests) |
| `tracking` | `source/BulkCrapUninstaller/Functions/Tracking` | done (2 tests) |
| `nbug` | `source/NBug_custom` core (crash handler, storage, reporting, submission) | open |
| `steam-helper` | `source/SteamHelper` | done (wave 4 tests) |
| `store-app-helper` | `source/StoreAppHelper` | done |
| `oculus-helper` | `source/OculusHelper` | done |
| `script-helper` | `source/ScriptHelper` | done |
| `winupdate-helper` | `source/WinUpdateHelper` | done |
| `automatizer` | `source/UninstallerAutomatizer` | done (21 tests) |
| `universal-uninstaller` | `source/UniversalUninstaller` | done |
| (GUI controls) | `source/KlocTools/Controls`, `Forms`; `source/ObjectListView` (~30k LOC WinForms) | open → egui in GUI wave |
| `app-model` | `source/UninstallTools`: `ApplicationUninstallerEntry.cs`, `ApplicationEntrySerializer.cs`, `UninstallerType.cs`, `UninstallToolsGlobalConfig.cs`, `CustomNotesManager.cs`, `KnownFolders.cs`, `ListGenerationProgress.cs`, `ThreadedWorkSpreader.cs`, `Factory/Json/`, `Lists/` | done (54 tests) |
| `engine` | `source/UninstallTools`: `Factory/` (45 files), `Factory/InfoAdders/`, `Uninstaller/`, `Junk/`, `Startup/`, `Dialogs/`, `Controls/` | done (44 tests) |

### Wave 1 — engine data + lists + startup

| Unit | Original | State |
|---|---|---|
| lists | `UninstallTools/Lists/` (`UninstallList`, `Filter`, `FilterCondition`) | done (in app-model) |
| startup | `UninstallTools/Startup/` (Normal/Browser/Service/Task) | done (engine/src/startup) |
| universal-uninstaller logic | `UniversalUninstaller/Program.cs`, `TargetList.cs`, `UninstallSelection.cs` | done (`rust/universal-uninstaller`) |

### Wave 2 — engine scan core

| Unit | Original | State |
|---|---|---|
| factory-registry | `Factory/RegistryFactory.cs`, `FactoryTools.cs`, `ApplicationEntryTools.cs` | done |
| factory-others | `SteamFactory`, `StoreAppFactory`, `WindowsUpdateFactory`, `WindowsFeatureFactory`, `ScoopFactory`, `ChocolateyFactory`, `OculusFactory`, `DirectoryFactory`, `ScriptFactory`, `PredefinedFactory` | done |
| factory-orchestrator | `Factory/ApplicationUninstallerFactory.cs`, `*Cache.cs`, `ConcurrentApplicationFactory.cs`, `FactoryThreadedHelpers.cs` | done |
| info-adders | `Factory/InfoAdders/` (25 files) | done |
| ratings / tools | `source/BulkCrapUninstaller/Functions/Ratings/`, `Functions/Tools/` | open |

### Wave 3 — uninstaller + junk core

| Unit | Original | State |
|---|---|---|
| uninstaller | `Uninstaller/` (BulkUninstallTask, BulkUninstallEntry, UninstallManager, ...) | done (engine/src/uninstaller, 42 engine tests) |
| junk-core | `Junk/Confidence/`, `Junk/Containers/` (tangled, one piece) | done (app-model::junk) |
| junk-finders | `Junk/Finders/` (Registry, Drive, Misc) | done (engine/src/junk: drive 6, registry 13, shortcut, startup, program-files) |
| junk-manager | `Junk/JunkManager.cs` | done (engine/src/junk/mod.rs, scanner order wired) |

### Wave 4 — helper executables + automation

| Unit | Original | State |
|---|---|---|
| helper executables | five `*-helper` crates | done (10 tests) |
| automatizer | `source/UninstallerAutomatizer` | done (21 tests) |

### Wave 5 — console front

| Unit | Original | State |
|---|---|---|
| console-program | `source/BCU-console/Program.cs` (405 LOC) | done (byte-level replay 74/74 non-list; 10 trap-*-list drift) |
| bcu-functions | `BulkCrapUninstaller/Functions/` (1389) + `ApplicationList/` (964) | done (32 tests) |

### Wave 6+ — GUI app (egui/eframe)

| Unit | Original | State |
|---|---|---|
| gui-foundation | `EntryPoint.cs`, `Program.cs`, `CultureConfigurator.cs`, `Properties/` | done (single-instance mutex, admin check/relaunch, theme, settings load/save) |
| gui-controls | `BulkCrapUninstaller/Controls/` + `Settings/` | done (73 settings, filter sidebar, 21-column list, grouping/sorting, colors) |
| gui-forms | `Forms/Helpers/`, `Forms/Windows/`, `Forms/Wizards/` | done (main window, menus/toolbar, settings, properties, about, legend, first-start, clipboard, ratings, rename/note, path prompts, confirm/message, uninstall, junk, startup) |
| treemap | `SimpleTreeMap/TreeMap.cs` + GUI panel | done (min slice 0.35, linear scaling, cached geometry, selection) |
| settings libs | `PortableSettingsProvider`, `NetSettingBinder` (logic done in wave 0) | claimed by main 2026-12-27 22:15 |

## Open questions
- None; user answered round 1 (scope, GUI toolkit, bar, crates, checkpoints).

## Out of scope
- `source/SimpleTreeMapTests` sample app (reference only).
- Signing/installer packaging (`installer/`).

