# `winreg` 0.56.0 and `windows` registry interop — research note

## Sources
- docs.rs `winreg` 0.56.0: https://docs.rs/winreg/0.56.0/winreg/ (see also `RegKey`, `RegValue`, `types`, `enums`)
- Source `reg_key.rs`: https://docs.rs/winreg/0.56.0/src/winreg/reg_key.rs.html | Source `types.rs`: https://docs.rs/winreg/0.56.0/src/winreg/types.rs.html
- MS Learn `RegOpenKeyExW`: https://learn.microsoft.com/en-us/windows/win32/api/winreg/nf-winreg-regopenkeyexw
- MS Learn `RegQueryValueExW`: https://learn.microsoft.com/en-us/windows/win32/api/winreg/nf-winreg-regqueryvalueexw
- MS Learn `RegDeleteTreeW`: https://learn.microsoft.com/en-us/windows/win32/api/winreg/nf-winreg-regdeletetreew
- MS Learn "Accessing an Alternate Registry View": https://learn.microsoft.com/en-us/windows/win32/winprog64/accessing-an-alternate-registry-view
- MS Learn "Registry Key Security and Access Rights": https://learn.microsoft.com/en-us/windows/win32/sysinfo/registry-key-security-and-access-rights
- .NET `RegistryKey`: https://learn.microsoft.com/en-us/dotnet/api/microsoft.win32.registrykey | `RegistryView`: https://learn.microsoft.com/en-us/dotnet/api/microsoft.win32.registryview

## Core API

```rust
use winreg::enums::*;
use winreg::RegKey;

// predef is a const fn wrapper over an HKEY — no open call, no close on Drop.
let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
// 64-bit view explicitly; KEY_READ = STANDARD_RIGHTS_READ | QUERY_VALUE | ENUMERATE_SUB_KEYS | NOTIFY.
let key = hklm.open_subkey_with_flags(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", KEY_READ | KEY_WOW64_64KEY)?;
// 32-bit view (WOW6432Node); fails with ERROR_FILE_NOT_FOUND (2) if the key is absent.
let key32 = hklm.open_subkey_with_flags(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", KEY_READ | KEY_WOW64_32KEY)?;
```

- `RegKey::predef(hkey: HKEY) -> RegKey` (const). Wraps `HKEY_LOCAL_MACHINE`, `HKEY_CURRENT_USER`, `HKEY_CLASSES_ROOT`, `HKEY_USERS`, `HKEY_CURRENT_CONFIG`; short aliases `HKLM`, `HKCU`, `HKCR`, `HKU`, `HKCC` (`&RegKey`).
- `open_subkey(path)` = `open_subkey_with_flags(path, KEY_READ)`. Calls `RegOpenKeyExW(hkey, utf16(path), 0, sam, &out)`. Empty path = duplicate handle to the same key. Does **not** create. `open_subkey_with_options_flags(path, options, perms)` exists for `REG_OPTION_OPEN_LINK` (transacted variants behind the `transactions` feature).
- `create_subkey(path)` = `create_subkey_with_flags(path, KEY_ALL_ACCESS)` → `RegCreateKeyExW` with `REG_OPTION_NON_VOLATILE`. Creates missing intermediate keys. Returns `(RegKey, RegDisposition)` where disposition is `REG_CREATED_NEW_KEY` or `REG_OPENED_EXISTING_KEY`.
- `delete_subkey(path)` → `RegDeleteKeyExW(hkey, path, 0, 0)`. Fails if the key has subkeys. `delete_subkey_with_flags(path, perms)` passes `perms` as the view (`KEY_WOW64_32KEY` / `KEY_WOW64_64KEY`).
- `delete_subkey_all(path)` → `RegDeleteTreeW`. Recursively deletes subkeys and values. Empty path deletes all subkeys/values **of this key**. Handle needs DELETE, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE — open with `KEY_ALL_ACCESS` for this.
- `delete_value(name)` → `RegDeleteValueW`; `set_raw_value(name, &RegValue)` → `RegSetValueExW`; `create_subkey` + `set_value::<T>` covers writes.
- `query_info()` → `RegQueryInfoKeyW` → `RegKeyMetadata` (subkey count, value count, max name lengths, last write time).
- `raw_handle()` returns the raw `HKEY`. `RegKey` is `Send` but not `Sync`. `Drop` calls `RegCloseKey` unless the handle is a predefined root; close errors are ignored. `enum_keys()`/`enum_values()` return iterators yielding `io::Result<…>` — handle every item; the docs' `.unwrap()` is demo-only.

## Reading values

| Call | Returns | Notes |
|---|---|---|
| `enum_keys()` | `EnumKeys` → `io::Result<String>` | `RegEnumKeyExW`, 2048-u16 buffer, ends cleanly on `ERROR_NO_MORE_ITEMS` (259). Names only. |
| `enum_keys_os_string()` | `EnumKeysOsString` → `io::Result<OsString>` | Lossless for unpaired surrogates. |
| `enum_values()` | `EnumValues` → `io::Result<(String, RegValue)>` | `RegEnumValueW`, starts 2048 bytes, grows on `ERROR_MORE_DATA` (234). |
| `enum_values_os_string()` | `io::Result<(OsString, RegValue)>` | Same data, lossless names. |
| `get_raw_value(name)` | `io::Result<RegValue<'static>>` | `RegQueryValueExW`, 2048-byte initial buffer, loops on `ERROR_MORE_DATA`. Rejects `type > REG_QWORD` with `ERROR_BAD_FILE_TYPE` (222). |
| `get_value::<T>(name)` | `io::Result<T>` | `get_raw_value` then `T::from_reg_value`. |

- `RegValue<'a> { pub bytes: Cow<'a, [u8]>, pub vtype: RegType }`.
- `RegType` enum: `REG_NONE 0, REG_SZ 1, REG_EXPAND_SZ 2, REG_BINARY 3, REG_DWORD 4, REG_DWORD_BIG_ENDIAN 5, REG_LINK 6, REG_MULTI_SZ 7, REG_RESOURCE_LIST 8, REG_FULL_RESOURCE_DESCRIPTOR 9, REG_RESOURCE_REQUIREMENTS_LIST 10, REG_QWORD 11`. `use winreg::enums::*` brings the variants and `KEY_*`/`REG_*` constants into scope.
- Default (unnamed) value: pass `""` as the name to `get_raw_value` / `get_value` / `set_*` / `delete_value`. `get_value` with a name that does not exist → `ERROR_FILE_NOT_FOUND` (2). `RegQueryValueExW` on a key with no default value also returns `ERROR_FILE_NOT_FOUND`.

### `FromRegValue` typed reads (source-verified)

| `T` | Accepted `RegType` | Behaviour |
|---|---|---|
| `String` | `REG_SZ`, `REG_EXPAND_SZ`, `REG_MULTI_SZ` | UTF-16LE via `String::from_utf16_lossy`; strips trailing `\0`; `REG_MULTI_SZ` interior `\0` becomes `\n` (one flat string). **`REG_EXPAND_SZ` is NOT expanded** — raw `%VAR%` text. |
| `Vec<String>` | `REG_MULTI_SZ` only | Lossy UTF-16, trims trailing NULs, splits on `\0`. |
| `OsString` | `REG_SZ`, `REG_EXPAND_SZ`, `REG_MULTI_SZ` | `OsString::from_wide`, strips trailing NUL; `REG_MULTI_SZ` keeps interior NULs. |
| `Vec<OsString>` | `REG_MULTI_SZ` only | Splits on `0u16`; lossless. |
| `u32` | `REG_DWORD`, `REG_DWORD_BIG_ENDIAN` | Native-endian / big-endian decode. Wrong byte length → `ERROR_INVALID_DATA` (13). |
| `u64` | `REG_QWORD` | `from_ne_bytes`. |

- No `Vec<u8>` impl. `REG_BINARY` is read only through `get_raw_value(name)?.bytes` (and check `vtype`).
- Wrong type for the requested `T` → `ERROR_BAD_FILE_TYPE` (222); e.g. `get_value::<u32>` on a `REG_SZ`.
- `set_value` conversions (`ToRegValue`): `String`/`&str`/`OsString`/`&OsStr` → `REG_SZ`, UTF-16 with one trailing NUL; `Vec<String>`/`Vec<&str>`/`Vec<OsString>`/`Vec<&OsStr>` → `REG_MULTI_SZ` with a single trailing 0u16 (does not double-NUL terminate — `Vec::new()` writes only one NUL, not the canonical two; not a problem for `RegQueryValueExW` reads); `u32` → `REG_DWORD`; `u64` → `REG_QWORD`. No `REG_EXPAND_SZ` writer — use `set_raw_value` with `RegValue { bytes, vtype: REG_EXPAND_SZ }`.

## Ordering

- `enum_keys` / `enum_values` iterate by index `0..`; the registry does not guarantee lexicographic order. Observed order is roughly insertion/hash order and can shift as values are added. Sort in Rust if deterministic output matters (BCUninstaller's C# side also sorts or uses `GetSubKeyNames()` as-is). Do not rely on index stability across calls if the key mutates.
- Registry key and value names are case-insensitive; `enum_*` returns the stored casing.

## Existence checks

- `open_subkey_with_flags(...)` returns `Err` with `raw_os_error() == Some(2)` (`ERROR_FILE_NOT_FOUND`) when absent → the C# `OpenSubKey(...) == null` pattern becomes `match key.open_subkey(...) { Ok(k) => …, Err(e) if e.raw_os_error() == Some(2) => …, Err(e) => return Err(e) }`. Note `ERROR_PATH_NOT_FOUND` is 3; the registry uses 2.
- `key.get_raw_value(name)` returns `Err(2)` for a missing value → C# `GetValue(name)` returning `null`.
- `key.get_value::<String>(name).ok()` collapses missing and type-mismatch (222) into `None`; match on `raw_os_error()` if the distinction matters.

## Error mapping (winreg → `std::io::Error`)

`winreg` returns every Win32 `LSTATUS` through `io::Error::from_raw_os_error(code as i32)` (internal `werr!`). Use `e.raw_os_error()` for exact comparison; `e.kind()` is the portable fallback.

| Win32 code | Constant | `raw_os_error()` | `ErrorKind` | .NET counterpart |
|---|---|---|---|---|
| 0 | `ERROR_SUCCESS` | — | — | success |
| 2 | `ERROR_FILE_NOT_FOUND` | 2 | `NotFound` | `OpenSubKey` → `null`; `GetValue` → `null`/default |
| 3 | `ERROR_PATH_NOT_FOUND` | 3 | `NotFound` | same null path |
| 5 | `ERROR_ACCESS_DENIED` | 5 | `PermissionDenied` | `SecurityException` / `UnauthorizedAccessException` |
| 13 | `ERROR_INVALID_DATA` | 13 | `InvalidData` | `IOException`-ish |
| 87 | `ERROR_INVALID_PARAMETER` | 87 | `InvalidInput` | `ArgumentException` |
| 222 | `ERROR_BAD_FILE_TYPE` | 222 | `Other`/uncategorized | `IOException` on type mismatch |
| 234 | `ERROR_MORE_DATA` | (handled internally) | — | buffer growth |
| 259 | `ERROR_NO_MORE_ITEMS` | (handled internally by iterators) | — | end of enumeration |

- `winreg` iterator items yield the raw error; `collect::<io::Result<Vec<_>>>()` propagates. `delete_subkey_all` on a missing key → 2. Deleting without rights → 5. Writing to a key opened `KEY_READ` → 5.
- C# `RegistryKey.OpenSubKey` returns `null` on missing but **throws** on denied; EBUninstaller ports must decide: either map 2 → `None` and keep 5 as `Err`, or mirror C# by mapping both. Do not map all errors to `None` silently — masking 5 turns protected keys into "not installed".
- `RegistryKey.DeleteSubKeyTree` in .NET throws `ArgumentException` if the tree is missing (or the `bool throwOnMissingSubKey` overload with `false` skips); `delete_subkey_all` returns `Err(2)` instead.

## Differences vs C# `Microsoft.Win32.Registry`

1. **No `Registry` static facade.** C# `Registry.LocalMachine` is a lazily-opened base key tied to the process registry view. `RegKey::predef(HKLM)` is a zero-cost wrapper around the predefined HKEY; the view is chosen entirely by the flags passed to each open.
2. **View selection is per-open, not per-handle-object.** C# `RegistryKey.OpenBaseKey(RegistryHive.LocalMachine, RegistryView.Registry32)` opens a base handle with `KEY_WOW64_32KEY` baked in, and every subsequent `OpenSubKey` on that object inherits the view (the `RegistryKey` carries its `RegistryView`). In `winreg`, `RegKey` stores no view; `open_subkey` on a `RegKey` opened with `KEY_WOW64_32KEY` passes `samDesired = KEY_READ` only — the view flag is **not** inherited by the wrapper. MS Learn: "After the application has accessed an alternate registry view… all subsequent operations (create, delete, or open) on child registry keys must explicitly use the same flag." So `open_subkey_with_flags(path, KEY_READ | KEY_WOW64_32KEY)` must be repeated on every nested open, or thread a helper that adds the view flag. Without a view flag the open uses the process default view (x64 process → 64-bit; WOW64 32-bit process → 32-bit).
3. **Dual-view enumeration.** MS Learn: enumerate both views in two passes, one handle per view flag. BCUninstaller's C# code opening `RegistryView.Registry64` and `RegistryView.Registry32` becomes two `open_subkey_with_flags` calls with `KEY_WOW64_64KEY` and `KEY_WOW64_32KEY`.
4. **Default value naming.** Both use `""` (C# also accepts `null`) for the unnamed `(Default)` value. `winreg` takes `&str`, so `""`.
5. **`REG_EXPAND_SZ` expansion.** .NET `RegistryKey.GetValue(name)` expands `%VAR%` for `REG_EXPAND_SZ` (unless `RegistryValueOptions.DoNotExpandEnvironmentNames`); `winreg::get_value::<String>` does **not**. Port must either expand explicitly (`ExpandEnvironmentStringsW` / `std::env::var` substitution) or accept raw strings. `REG_SZ` containing `%VAR%` is never expanded by .NET either. Note C# `GetValue(name, defaultValue)` does **not** expand (only the 1-arg / options overloads do).
6. **`REG_NONE` / `REG_LINK`.** .NET `GetValue` returns `null` for these; `winreg::get_raw_value` returns the raw bytes for `REG_NONE`/`REG_LINK` (≤ `REG_QWORD`) and `get_value::<T>` errors with 222 (no `FromRegValue` impl accepts them).
7. **`REG_DWORD` signedness.** .NET `GetValue` returns `Int32` (signed) for `REG_DWORD`; `winreg` yields `u32`. Cast `as i32` where the C# consumer compared against negative/`unchecked` values.
8. **`REG_MULTI_SZ` shape.** .NET returns `string[]`; `winreg` `get_value::<String>` flattens with `\n`, `Vec<String>` gives the array. Use `Vec<String>` / `Vec<OsString>` for parity.
9. **Missing vs error.** .NET `OpenSubKey` → `null`; `winreg` → `Err(2)`. .NET `GetValue` → `null`/default; `winreg` → `Err(2)`.
10. **`RegistryKey.Name`** includes the hive prefix (`HKEY_LOCAL_MACHINE\SOFTWARE\...`); `RegKey` has no path accessor — track paths yourself.
11. **`RegistryKey.ToString()`** returns the key path; `RegKey` has no `Display`.
12. **Lifetime.** .NET `RegistryKey` is `IDisposable`; `RegKey` closes in `Drop`, predefined roots are not closed. Do not `mem::forget` handles.

## UTF-16 handling

- All paths and value names cross the Win32 boundary as NUL-terminated UTF-16 (`to_wide`/`from_wide` via `windows-sys`).
- `enum_keys()`/`enum_values()` and `get_value::<String>` decode with lossy UTF-16 (`String::from_utf16_lossy`): unpaired surrogates become U+FFFD. Use the `*_os_string` variants / `OsString` / `Vec<OsString>` for lossless round-trips (installer display names occasionally carry odd UTF-16).
- Indicator: names are returned without the NUL terminator (`RegEnumKeyExW`/`RegEnumValueW` lengths exclude it); `String` values strip trailing NULs; `RegQueryValueExW` does not guarantee NUL termination for `REG_SZ`/`REG_MULTI_SZ`/`REG_EXPAND_SZ`, so never read the raw `bytes` as a C string without checking the terminating 0u16.
- `REG_MULTI_SZ` raw layout: `s1\0s2\0…\0\0`. `get_value::<Vec<String>>` splits on single `\0`, so the final empty element from the double NUL is trimmed by the trailing-NUL strip; a stored empty list `\0\0` yields an empty `Vec`.

## `windows` crate interop

- `winreg` 0.56 sits on `windows-sys` (raw `HKEY = isize`, `WIN32_ERROR`/`LSTATUS = u32`). The `windows` crate's `windows::Win32::System::Registry` uses the same `HKEY(pub isize)` newtype and `WIN32_ERROR(pub u32)`.
- To hand a `RegKey` to `windows` APIs: `let raw = key.raw_handle();` then `HKEY(raw)` — `windows` calls like `RegQueryValueExW(hkey, …)`, `RegGetValueW`, `RegNotifyChangeKeyValue`.
- There is **no** `RegKey::from_raw` in 0.56.0 (public constructors: `predef`, `load_app_key`, `load_app_key_with_flags`). Open through `winreg` and pass `raw_handle()` outward; a handle obtained directly from `windows` `RegOpenKeyExW` cannot be wrapped in a `RegKey` — keep it raw and close it yourself, or re-open by path through `winreg`.
- `RegGetValueW` (in `windows`) is the useful complement: it expands `REG_EXPAND_SZ` when flags omit `RRF_NOEXPAND`, and can restrict type (`RRF_RT_REG_SZ` etc.). `winreg` has no wrapper for it — call it through `windows` with `key.raw_handle()`.
- Feature gate: `windows = { version = "0.6x", features = ["Win32_System_Registry", "Win32_Foundation"] }` (or `windows-sys` equivalents) — exact minor version pins the feature names; `windows-sys` needs `Win32_System_Registry`.

## Semantic traps

- **View flag does not inherit** through `RegKey::open_subkey` — repeat `KEY_WOW64_64KEY`/`KEY_WOW64_32KEY` on every nested open, and on `delete_subkey_with_flags` / `create_subkey_with_flags` / `open_subkey_with_flags` (MS Learn best practice). Mixing both flags in one `samDesired` → `ERROR_INVALID_PARAMETER` (87).
- **`open_subkey` errors on missing (2); it does not return `None`.** Wrap in a helper that maps 2 → `None` and preserves 5/other errors.
- **`get_value::<String>` does not expand `REG_EXPAND_SZ`**; .NET `GetValue` does. Use `RegGetValueW` via `raw_handle()` or expand manually.
- **No `FromRegValue` for `Vec<u8>` / `REG_BINARY`** — use `get_raw_value(...).bytes`. `REG_DWORD` is `u32`, not the `i32` .NET hands back.
- **`get_value::<String>` on `REG_MULTI_SZ` flattens to `\n`**; use `Vec<String>` for the array.
- **`ERROR_BAD_FILE_TYPE` (222) is the crate's "wrong type" code** — distinct from `ERROR_INVALID_DATA` (13, wrong byte length for DWORD/QWORD). Both surface via `raw_os_error()`.
- **Iterators are `Result` streams** — a single bad key fails that item; collect or log per item.
- **No guaranteed enumeration order**, and registry names are case-insensitive while stored casing is preserved.
- **`delete_subkey_all("")` wipes this key's contents**, not the key itself; `delete_subkey` refuses non-empty keys.
- **`create_subkey` defaults to `KEY_ALL_ACCESS`** — use `create_subkey_with_flags` when only `KEY_WRITE`/`KEY_SET_VALUE` is needed; opening `KEY_READ` then writing fails with 5.
- **Access denied is 5, not "not found"** — keep it an error in the port; protected keys must not silently disappear from the installed-software list.
- **Predefined roots are never closed** by `Drop`; handles from `open_subkey`/`create_subkey` are. A raw `HKEY` taken via `raw_handle()` stays owned by the `RegKey` — do not `RegCloseKey` it yourself.
- **`open_subkey_with_flags` on a predefined root hands back the same predefined handle** (Win32 refreshes it); `Drop` recognizes it by value and skips `RegCloseKey`.
