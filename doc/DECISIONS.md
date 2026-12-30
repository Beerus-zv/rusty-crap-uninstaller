# DECISIONS — Bulk-Crap-Uninstaller → Rust

## ADR-001: Port the whole application, GUI included
Status: accepted (2026-12-27)
Context: The repo is 19 projects / ~78k LOC C# (.NET 8, Windows): UninstallTools engine, BCU-console,
seven helper executables, and the WinForms GUI (BulkCrapUninstaller, ~90 forms) plus vendored libraries
(KlocTools, ObjectListView, NBug, SimpleTreeMap, NetSettingBinder, PortableSettingsProvider).
Decision: Port every entry point and the GUI. Waves follow `analyze --whole-app`: engine first, then
console and helpers, GUI last.
Consequences: Long multi-session port. The original source stays in place as reference until cutover.

## ADR-002: GUI toolkit is egui/eframe
Status: accepted (2026-12-27)
Context: The original GUI is WinForms + ObjectListView (virtual tables, wizards, settings pages).
Decision: Replace the WinForms GUI with egui/eframe (native window, single binary). Tables use
`egui_extras::TableBuilder`; long-running scans report progress through a channel polled in `update`.
Consequences: No pixel-parity with WinForms; behavior and layout intent are ported, not the designer files.

## ADR-003: Byte-for-byte equivalence bar for the console and serialized data
Status: accepted (2026-12-27)
Context: BCU-console is scripted from batch files and by UninstallerAutomatizer; exports are consumed by
other tools.
Decision: stdout, stderr, exit codes, and .bcul/.json/.xml files match the original byte for byte.
CLI cases are recorded with `rust-anything app record` and replayed with `app replay`.
Consequences: Exact text, spacing, line endings, and current-culture formatting must match. Console
output encoding (UTF-16LE when no `/F=` is passed, UTF-8 without BOM with `/F=`) is part of the contract.

## ADR-004: Win32 access through the `windows` and `winreg` crates
Status: accepted (2026-12-27)
Context: The engine touches the registry (64/32 views, HKCU/HKLM), ShellExecuteEx, services, scheduled
tasks, MSI, UWP AppX packages, WMI, and PE/file metadata.
Decision: Use the official `windows` crate (Win32 APIs) and `winreg` for the registry. No hand-rolled
`extern "system"` blocks unless a binding is missing from `windows`.
Consequences: `unsafe` stays at the FFI call sites with `// SAFETY:` comments.

## ADR-005: Checkpoints after every wave
Status: accepted (2026-12-27)
Context: The port is long; the user wants to review state at wave boundaries.
Decision: Stop after each wave; report units done, gate results, replay results, fallback rate, blockers.
Update `MAP.md` and `HANDOFF.md` at each checkpoint before reporting.

## ADR-006: Reference oracle is the installed BCU 6.3.0 binaries
Status: accepted (2026-12-27)
Context: No .NET SDK is installed on this machine; the .NET 8 runtime and the BCU 6.3 install are at
`C:\Program Files\BCUninstaller\`. `BCU-console.exe` requires elevation (manifest), but
`dotnet "C:\Program Files\BCUninstaller\BCU-console.dll"` runs the identical 6.3.0.0 assembly unelevated.
Decision: Record and diff against `dotnet <installed>.dll`; source in `source/` is the written reference.
Consequences: GUI-only behavior cannot be replayed as CLI cases; it is verified by comparison against the
source and manual smoke runs.

## ADR-007: External dependency mapping
Status: accepted (2026-12-27)
Context: `analyze --whole-app` lists 19 C# packages.
Decision:
- Newtonsoft.Json → `serde_json` (serializer output shape matched case by case; dynamic string-array
  converter ported explicitly).
- WinForms/ObjectListView/BrightIdeasSoftware → egui/eframe + `egui_extras`.
- KlocTools (Tools/Extensions/IO/Native/Subsystems/Collections/Localising) → ported unit crates, not dropped.
- NBug crash reporter → ported to a minimal `crash-report` module in the app (same handler flow).
- FlaUI / TestStack.White (UI automation of uninstallers) → deferred; helper path stays reference until its wave.
- WUApiLib / Windows.Management / Windows.Foundation → `windows` crate COM/WinRT bindings.
- System.Management (WMI) → `windows` WMI COM (`IWbemLocator`/`IWbemServices`).
- System.Drawing / icons → `windows` GDI+/`GetIcon` or egui image loading; exact bytes for exports unaffected.
- Microsoft.Win32.TaskScheduler → `windows` Task Scheduler COM (`ITaskService`).
Consequences: Every dependency maps to a maintained crate or a local port; none stays in C#.

## ADR-008: GUI behavior verification
Status: accepted (2026-12-27)
Context: egui is immediate-mode; WinForms design files do not translate 1:1.
Decision: Port each form's behavior (commands, lists, dialogs, settings) into egui panels; no designer-file
fidelity. Every non-GUI function it calls is already a gated unit crate.

## ADR-009: GUI implementation without egui_extras/rfd; Win32 for clipboard and shell
Status: accepted (2026-12-28)
Context: Offline crate cache lacks `egui_extras`, `rfd`, `ron` and `opener`; the GUI still needs
dialogs, file/folder/URL opening, clipboard and elevation.
Decision:
- No `egui_extras`: the 21-column application list is virtualized manually with `ScrollArea::show_rows`;
  treemap geometry is cached and painted directly.
- No `rfd`: file/folder/export/backup paths go through in-app egui path-prompt modals (with clipboard paste).
- Clipboard through `windows` Win32 clipboard APIs (`OpenClipboard`/`GlobalAlloc`/`SetClipboardData`).
- Shell integration through `ShellExecuteW`: open path/URL/folder/file, regedit at key, console at folder,
  and `runas` relaunch for elevation; single instance via `CreateMutexW("Global\\BCU-singleinstance")`.
- Settings persisted as JSON via `serde_json` (PortableSettingsProvider semantics kept in `settings.rs`).
Consequences: No new external crates; all GUI paths work offline and the release build is warning-free.

## ADR-010: Runtime localization table and list row hit-testing
Status: accepted (2026-12-28)
Context: Original BCUninstaller reads `.resx` cultures and applies the selected UI language at runtime.
egui `Label` widgets default to `selectable(true)` and consumed row clicks, so entries could only be
selected through their checkbox.
Decision:
- `bcu-gui/src/i18n.rs` embeds `translations.tsv` (generated from the original `.resx` files by
  `scripts/gen-translations.ps1`) plus `extra_translations.tsv` for Rust-specific strings.
  Rows are `lang<TAB>english<TAB>translation`; lookup is exact then normalized (strip `&`, lowercase,
  collapse whitespace, trim trailing punctuation), falling back to English.
- Settings keep the full culture code (empty = system default, matching `Settings.Language`).
  The settings dialog language combo updates the stored code; Apply calls `i18n::set_language`,
  Cancel restores the previous value; startup validates the code and applies it.
- `draw_entry_row` sets `.selectable(false)` on cell labels so the parent row `Response` receives
  primary and double clicks; the checkbox remains clickable on top.
Consequences: UI re-renders in the selected language on Apply; all styled text is translated with
English fallback; clicking anywhere on an unselected row selects it and double-click opens properties.

## ADR-011: Post-uninstall leftover removal and external commands
Status: accepted (2026-12-28)
Context: After an uninstall finished, the GUI skipped `AppUninstaller`'s trailing flow: the
`MessagesRemoveJunk` prompt and leftover scan for uninstalled entries, and the external pre/post
commands configured under `External tools`.
Decision:
- `close_uninstall_window` now builds the leftover target list from the task exactly like the
  original (`Completed`, `Invalid`, and `Skipped` entries whose registry key no longer exists),
  stores it in `post_uninstall`, and follows `messages_remove_junk`: `Yes` starts the junk scan
  directly, `Ask` shows the "Junk/Leftover removal" modal with `Remember choice` (persisting
  `MessagesRemoveJunk`), `No` continues to the finish step.
- The post-uninstall junk scan uses the same `JunkRemoveWindow` UI with all valid uninstallers
  (registry key still present) as the comparison list, preselects Good/VeryGood items, hides
  the window and shows "No leftovers were found" when nothing qualifies (unless the setting is
  `Yes`), and resumes the finish step when the window closes or the scan fails.
- `finish_post_uninstall` runs `external_post_commands` when `external_enable` is set, then
  refreshes the application list. `external_pre_commands` run before the uninstall task starts.
  Each command line is parsed with `ProcessTools.SeparateArgsFromCommand`, resolved to a full
  path, started with raw arguments, and waited on together with its child processes. Failures
  are formatted with the original "Following command failed to execute" strings and the
  remaining commands still run.
- The external commands fields are multiline editors (`One command per line`).
Consequences: Uninstall completion follows the original leftover-removal and external-tool
sequence; all new UI strings use existing `.resx` translations plus one extra Spanish row.

## ADR-012: Release manifest `requireAdministrator` for settings persistence
Status: accepted (2026-12-29)
Context: The installed app lives in `C:\Program Files\BCUninstaller-Rust` and stores
`BCUninstaller.settings` next to its exe, matching `Program.PrepareSettings`. The Rust exe had no
manifest, so launching it non-elevated made `settings.save()` fail with access denied; in
particular `MiscFirstRun=false` never reached disk and the welcome modal reappeared on every launch.
The original WinForms app uses `requestedExecutionLevel=requireAdministrator`.
Decision:
- `bcu-gui/build.rs` embeds `app.manifest` and `/MANIFESTUAC:level='requireAdministrator'` on
  release builds only; debug/test binaries stay `asInvoker` so `cargo test` can run them.
- All three first-start dismiss paths (Continue, Open settings, close/backdrop/Esc) set
  `misc_first_run=false` and save immediately; `cleanup_on_exit` still saves on normal exit.
- `settings::tests::first_run_flag_persists_across_reload` covers save/reload of the flag.
Consequences: The installed release GUI elevates like the original and persists settings in
Program Files; the portable build works from any writable folder.

## ADR-013: Rename the Rust port to Rusty Crap Uninstaller (RCU)
Status: accepted (2026-12-29)
Context: The port shipped under the original BCUninstaller name and helper names, which made it
indistinguishable from the C# application and prevented side-by-side installation.
Decision:
- User-visible brand is Rusty Crap Uninstaller (RCU); editor credit is Andrés_z.
- Crates and binaries: cu-functions, cu-gui (cu-gui.exe), cu-console (cu-console.exe),
  helper binaries RcuOculusHelper.exe, RcuScriptHelper.exe, RcuSteamHelper.exe,
  RcuStoreAppHelper.exe, RcuWinUpdateHelper.exe, RcuUninstallerAutomatizer.exe,
  RcuUniversalUninstaller.exe; all runtime helper-path lookups use the new names.
- Settings file becomes RCU.settings; BCUninstaller.settings is copied to it on first run
  when the new file is absent. Data directory becomes %APPDATA%\RustyCrapUninstaller and is
  populated from %APPDATA%\BCUninstaller when missing or empty. Single-instance mutex is
  Global\RCU-singleinstance; export/backup prefixes and HTTP User-Agent use the new brand.
- Installer is installer\RcuSetup.iss with a new AppId, default directory
  {commonpf}\Rusty Crap Uninstaller, output dist\RCU_6.3.0_setup.exe, portable bundle
  dist\RCU-portable-6.3.0. Original project attribution and Apache-2.0 licence are preserved.
Consequences: The old BCUninstaller-Rust install is replaced by a clean side-by-side RCU install;
existing settings migrate automatically; recorded pp-cases/ stay byte-exact to the original
BCU-console oracle and are not modified.

## ADR-014: Use the glow (OpenGL) renderer instead of wgpu
Status: accepted (2026-12-30)
Context: The default eframe 0.38 feature set pulls egui-wgpu/wgpu 30, which on Windows/DX12
keeps ~472 MB private bytes committed (~271 MB working set) at idle, independent of the scan.
Decision: Build eframe with default-features = false and the glow feature set (accesskit,
clipboard, default_fonts, glow, links, system_fonts); adapt App::on_exit to the glow signature.
Consequences: Idle private bytes drop to ~84 MB and working set to ~143 MB (-82 % / -47 %),
scan time 5.17 s -> 4.04 s and handles 845 -> 422 on the same 323-app inventory; the release
binary shrinks from 23.5 MB to 16.4 MB. Rendering verified visually; workspace tests stay green.