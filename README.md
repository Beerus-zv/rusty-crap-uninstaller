# Rusty Crap Uninstaller — Rust port

Faithful Rust rewrite of BCUninstaller 6.3 (engine, helpers, console and GUI) under the
Rusty Crap Uninstaller (RCU) name. Editor: Andrés_z.

Original project: [Bulk Crap Uninstaller](https://github.com/Klocman/Bulk-Crap-Uninstaller)
by Marcin Szeniak and contributors, Apache License 2.0.

## Repository layout

```
source/      Rust workspace: crates, console front-end (app/) and GUI (rcu-gui/)
doc/         Port map, decisions, rules, glossary and research notes
installer/   Inno Setup 6 script and wizard/icon assets
LICENSE      Apache License 2.0
NOTICE       Attribution and project notice
README.md
```

## Crates

| Crate | Role |
|---|---|
| `kloc-tools`, `helper-tools`, `simple-tree-map`, `portable-settings-provider`, `net-setting-binder`, `tracking` | Low-level libraries ported from the C# dependencies |
| `app-model` | Entries, uninstaller types, junk/confidence/startup models, localisation strings |
| `engine` | Scanning factory, info adders, uninstaller task/manager, junk scanners, startup engine |
| `rcu-functions` | Application list settings/colors/grouping/filtering, properties, ratings, import/export, online search, update grabber |
| `*-helper` crates, `automatizer`, `universal-uninstaller` | Helper executables (`RcuOculusHelper.exe`, `RcuScriptHelper.exe`, `RcuSteamHelper.exe`, `RcuStoreAppHelper.exe`, `RcuWinUpdateHelper.exe`, `RcuUninstallerAutomatizer.exe`, `RcuUniversalUninstaller.exe`) |
| `rcu-console` (`source/app/`) | Console front-end (`rcu-console.exe`) |
| `rcu-gui` | Native GUI built with `egui`/`eframe` (`rcu-gui.exe`) |
| `nbug` | Minimal crash reporter |

## Build

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cd source

# Whole workspace (tests)
cargo test --workspace --offline

# GUI (release)
cargo build -p rcu-gui --offline --release
# -> source/target/release/rcu-gui.exe

# Console + helpers (separate workspace)
cd app
cargo build --offline --release
# -> source/app/target/release/rcu-console.exe
```

Requires a recent Rust toolchain (edition 2024). The workspace builds on Windows and links
Win32 APIs through the `windows` and `winreg` crates.

## Run

- GUI: `source\target\release\rcu-gui.exe` (single instance, elevation relaunch from the Tools menu).
- Console: `source\app\target\release\rcu-console.exe` with the same arguments as `BCU-console`.
- Helpers next to the console exe use their `Rcu*` names:
  `RcuOculusHelper.exe`, `RcuScriptHelper.exe`, `RcuSteamHelper.exe`, `RcuStoreAppHelper.exe`,
  `RcuUninstallerAutomatizer.exe`, `RcuUniversalUninstaller.exe`, `RcuWinUpdateHelper.exe`.

Settings are stored as `RCU.settings` next to the executable. On first run an existing
`BCUninstaller.settings` is copied to `RCU.settings`; `%APPDATA%\BCUninstaller` is copied to
`%APPDATA%\RustyCrapUninstaller` when the new data directory is missing or empty.

## Portable bundle and installer

1. Populate `dist\RCU-portable-6.3.0\` with `rcu-gui.exe`, `rcu-console.exe`, the seven
   `Rcu*.exe` helpers, `Licence.txt`, `PrivacyPolicy.txt` and `README.md`.
2. Optionally zip that folder as `dist\RCU-portable-6.3.0.zip`.
3. Compile the installer from `installer\` with Inno Setup 6:
   `iscc.exe RcuSetup.iss` → `dist\RCU_6.3.0_setup.exe`.
   Default install folder: `{commonpf}\Rusty Crap Uninstaller`.

## Credits

- Editor: Andrés_z.
- Original BCUninstaller: Marcin Szeniak and contributors, Apache License 2.0.
- Rust port: Rusty Crap Uninstaller contributors.

## Layout notes

- `doc/MAP.md` — wave-by-wave port map and state per unit.
- `doc/DECISIONS.md` — ADR-001..013 (scope, egui, byte-level equivalence, offline constraints,
  Win32 integration, runtime localization and row hit-testing, post-uninstall leftovers and
  external commands, release elevation manifest, RCU rename).
- `doc/RULES.md` — porting rules and C# semantics conventions.
- `doc/GLOSSARY.md` — port terminology.
- `doc/research/` — egui/eframe 0.38.1 API notes and settings list.
- `source/rcu-gui/assets/` — application icon master (`icon.svg`), rendered PNG sizes, `.ico`
  resources and the embedded 256×256 RGBA used by the egui viewport.
- `installer/assets/` — installer wizard bitmaps and application `.ico`.

## Verification status

- Workspace tests: all green (`cargo test --workspace --offline`).
- Console replay: 74/84 byte-exact against the original oracle; the 10 differing `trap-*-list`
  cases are live-host drift (the original oracle is nondeterministic on Windows Kits MSI
  entries, confirmed across runs).
- GUI: `cargo build -p rcu-gui --offline --release` exit 0, zero warnings.
