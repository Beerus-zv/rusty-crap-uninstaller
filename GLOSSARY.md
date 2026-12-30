# GLOSSARY — original term → Rust name

| Original (C#) | Meaning | Rust |
|---|---|---|
| ApplicationUninstallerEntry | One registered application row | `app_model::AppEntry` |
| ApplicationEntrySerializer | JSON/XML/table serializer + trim helpers | `app_serializer` |
| DisplayNameTrimmed | DisplayName with the registry-key prefix/trim rules applied | `AppEntry::display_name_trimmed()` |
| UninstallerEntry | Uninstall metadata on an entry | field group on `AppEntry` |
| UninstallString / QuietUninstallString | Command lines from the registry | `AppEntry::uninstall_string`, `::quiet_uninstall_string` |
| UninstallerType | Msiexec / Nsis / InnoSetup / Steam / StoreApp / ... | `UninstallerKind` |
| ApplicationUninstallerFactory | Multi-factory scan orchestration | `factory::scan_installed()` |
| IUninstallerFactory | Factory trait | `factory::InstallerSource` trait |
| RegistryFactory | Reads the Uninstall registry keys | `factory::registry` |
| InfoAdders (IMissingInfoAdder) | Post-scan enrichment passes | `factory::info_adders` |
| UninstallList / Filter / FilterCondition | .bcul list file and matching rules | `lists::UninstallList`, `::Filter`, `::FilterCondition` |
| ConfidenceLevel | Junk-match confidence enum | `junk::ConfidenceLevel` |
| IJunkResult / JunkManager | Leftover junk candidate and finder | `junk::JunkItem`, `junk::find_junk()` |
| BulkUninstallTask / BulkUninstallEntry | Batch uninstall orchestration | `uninstaller::BulkUninstallTask` |
| UninstallStatus | Waiting/Running/Completed/Failed/... | `uninstaller::UninstallStatus` |
| UninstallToolsGlobalConfig | Global engine switches | `config::UninstallToolsConfig` |
| ApplicationEntryTools | Compare/dedup/sort helpers for entries | `app_model::entry_tools` |
| AboutUrl | Project URL used as the "Source" column | `AppEntry::about_url` |

## Console surface (RCU-console, port of BCU-console)

| Token | Meaning |
|---|---|
| `help`, `/?` | print help, exit 0 |
| `list [flags]` | table, or `--format=json|xml` document |
| `export <file> [flags]` | write .json/.xml (`.xml` default) |
| `uninstall <file.bcul> [flags]` | run a bulk uninstall; `--dry-run`/`/N` previews |
| `/Q` | quiet uninstallers where possible |
| `/U` | unattended (no prompt) |
| `/V` | verbose |
| `/N`, `--dry-run` | simulate only |
| `/J[=<Level>]` | clean leftovers at or above confidence level |
| `/F=<fmt>`, `--format=<fmt>` | json or xml; moves progress to stderr, stdout is UTF-8 |
| exit 1 | invalid args, or dry run matched nothing |
| exit 87 | invalid command syntax |
| exit 1223 | cancelled by user |
| exit 13 | unexpected system exception |
