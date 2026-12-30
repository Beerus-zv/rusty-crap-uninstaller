//! Port of `WinUpdateHelper.UpdateManager` (`UpdateManager.cs`).
//!
//! Uses the Windows Update Agent COM API (`WUApiLib` in the C# original).

use std::thread;
use std::time::Duration;

use helper_tools::{ConsoleValue, console, key_value_list_to_console_output};
use windows::Win32::Foundation::DECIMAL;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::UpdateAgent::{
    ISearchResult, IUpdate, IUpdateCollection, IUpdateInstaller, IUpdateSession, orcAborted,
    orcFailed, orcInProgress, orcNotStarted, orcSucceeded, orcSucceededWithErrors,
};
use windows::Win32::System::UpdateAgent::{UpdateCollection, UpdateSession};
use windows::core::BSTR;

const ORC_NOT_STARTED: i32 = orcNotStarted.0;
const ORC_IN_PROGRESS: i32 = orcInProgress.0;
const ORC_SUCCEEDED: i32 = orcSucceeded.0;
const ORC_SUCCEEDED_WITH_ERRORS: i32 = orcSucceededWithErrors.0;
const ORC_FAILED: i32 = orcFailed.0;
const ORC_ABORTED: i32 = orcAborted.0;

/// The C# exception paths observable from `Main`.
#[derive(Debug)]
pub enum UpdateError {
    /// `OperationCanceledException`
    Canceled,
    /// `COMException` (a failed HRESULT, optionally with an explicit message).
    Com { hresult: i32, message: String },
    /// `ArgumentException` / `ArgumentOutOfRangeException`
    Argument(String),
    /// `TimeoutException`
    Timeout(String),
}

impl UpdateError {
    fn from_com(error: windows::core::Error) -> Self {
        UpdateError::Com {
            hresult: error.code().0,
            message: error.message(),
        }
    }
}

trait ComResultExt<T> {
    fn com(self) -> Result<T, UpdateError>;
}

impl<T> ComResultExt<T> for windows::core::Result<T> {
    fn com(self) -> Result<T, UpdateError> {
        self.map_err(UpdateError::from_com)
    }
}

fn bstr_to_string(value: &BSTR) -> String {
    // `BSTR` can hold unpaired UTF-16 surrogates; .NET keeps them verbatim in a
    // string and the UTF-16LE console writer passes them through. Rust `String`
    // cannot, so fall back to lossy decoding only for that malformed case.
    match String::try_from(value) {
        Ok(text) => text,
        Err(_) => String::from_utf16_lossy(value),
    }
}

fn create_session() -> Result<IUpdateSession, UpdateError> {
    // C# console apps run on an MTA thread; COM initializes implicitly on the
    // first activation. Mirror that explicitly and ignore S_FALSE/RPC_E_CHANGED_MODE.
    // SAFETY: CoInitializeEx takes only flags and a null reserved pointer.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // SAFETY: UpdateSession is the registered WUA UpdateSession coclass GUID;
    // None requests no aggregation and CLSCTX_INPROC_SERVER matches `new UpdateSessionClass()`.
    let session: IUpdateSession =
        unsafe { CoCreateInstance(&UpdateSession, None, CLSCTX_INPROC_SERVER) }.com()?;
    Ok(session)
}

fn search_updates(searcher: &windows::Win32::System::UpdateAgent::IUpdateSearcher, criteria: &str) -> Result<Vec<IUpdate>, UpdateError> {
    // SAFETY: searcher is a live WUA UpdateSearcher; Search only reads the criteria BSTR.
    let search: ISearchResult =
        unsafe { searcher.Search(&BSTR::from(criteria)) }.com()?;
    // SAFETY: search is a live WUA SearchResult.
    let collection: IUpdateCollection = unsafe { search.Updates() }.com()?;
    // SAFETY: collection is a live WUA UpdateCollection.
    let count = unsafe { collection.Count() }.com()?;
    let mut updates = Vec::with_capacity(count.max(0) as usize);
    for index in 0..count {
        // SAFETY: index is in [0, Count); WUA collections are 0-based.
        let update = unsafe { collection.get_Item(index) }.com()?;
        updates.push(update);
    }
    Ok(updates)
}

pub fn uninstall_update(update_id: &str) -> Result<(), UpdateError> {
    console::write_line("Scanning updates...");
    let session = create_session()?;
    // SAFETY: session is a live WUA UpdateSession.
    let searcher = unsafe { session.CreateUpdateSearcher() }.com()?;
    let criteria = format!(
        "Type='Software' and IsInstalled=1 and UpdateID='{update_id}' and IsPresent=1"
    );
    let updates = search_updates(&searcher, &criteria)?;
    if updates.is_empty() {
        return Err(UpdateError::Argument(
            "Selected update was not found".into(),
        ));
    }

    let mut uninstallable: Vec<IUpdate> = Vec::new();
    for update in &updates {
        // SAFETY: update is a live WUA Update.
        let is_uninstallable = unsafe { update.IsUninstallable() }.com()?.as_bool();
        if is_uninstallable {
            uninstallable.push(update.clone());
        }
    }
    if uninstallable.is_empty() {
        return Err(UpdateError::Argument(
            "Selected update is not uninstallable".into(),
        ));
    }

    // SAFETY: session is a live WUA UpdateSession.
    let installer: IUpdateInstaller = unsafe { session.CreateUpdateInstaller() }.com()?;
    // SAFETY: UpdateCollection is the registered WUA UpdateCollection coclass GUID.
    let collection: IUpdateCollection =
        unsafe { CoCreateInstance(&UpdateCollection, None, CLSCTX_INPROC_SERVER) }.com()?;
    // SAFETY: installer accepts any live WUA UpdateCollection.
    unsafe { installer.SetUpdates(&collection) }.com()?;
    for update in &uninstallable {
        // The C# loop re-reads the `Updates` property on every `Add` call.
        // SAFETY: installer is a live WUA UpdateInstaller; Add only stores the update pointer.
        let target = unsafe { installer.Updates() }.com()?;
        // SAFETY: update is a live WUA Update.
        unsafe { target.Add(update) }.com()?;
    }

    let mut titles = Vec::with_capacity(uninstallable.len());
    for update in &uninstallable {
        // SAFETY: update is a live WUA Update.
        let title = unsafe { update.Title() }.com()?;
        titles.push(bstr_to_string(&title));
    }
    console::write_line(&format!("Uninstalling {}...", titles.join("; ")));

    wait_for_installer_busy(&installer)?;
    // SAFETY: installer is a live WUA UpdateInstaller with the updates assigned above.
    let result = unsafe { installer.Uninstall() }.com()?;
    wait_for_installer_busy(&installer)?;

    // SAFETY: result is a live WUA InstallationResult.
    let result_code = unsafe { result.ResultCode() }.com()?;
    match result_code.0 {
        ORC_NOT_STARTED => {
            return Err(UpdateError::Argument(
                "Selected update is not uninstallable".into(),
            ));
        }
        ORC_IN_PROGRESS | ORC_SUCCEEDED | ORC_SUCCEEDED_WITH_ERRORS => {}
        ORC_FAILED => {
            // SAFETY: result is a live WUA InstallationResult.
            let hresult = unsafe { result.HResult() }.com()?;
            return Err(UpdateError::Com {
                hresult,
                message: "Selected update is not uninstallable".into(),
            });
        }
        ORC_ABORTED => return Err(UpdateError::Canceled),
        _ => {}
    }

    console::write_line("Uninstall successful");
    Ok(())
}

/// Port of `WaitForInstallerBusy`, including the `count >= 20` threshold and the
/// post-increment `count++ < 30` evaluation (count increments even on the failing test).
fn wait_for_installer_busy(installer: &IUpdateInstaller) -> Result<(), UpdateError> {
    let mut count: i32 = 0;
    loop {
        // SAFETY: installer is a live WUA UpdateInstaller.
        let is_busy = unsafe { installer.IsBusy() }.com()?.as_bool();
        if !is_busy {
            break;
        }
        let previous = count;
        count += 1;
        if previous >= 30 {
            break;
        }
        thread::sleep(Duration::from_millis(250));
    }
    if count >= 20 {
        return Err(UpdateError::Timeout("Update installer is busy".into()));
    }
    Ok(())
}

pub fn write_update_list() -> Result<(), UpdateError> {
    let session = create_session()?;
    // SAFETY: session is a live WUA UpdateSession.
    let searcher = unsafe { session.CreateUpdateSearcher() }.com()?;
    let updates = search_updates(&searcher, "IsInstalled=1 and IsPresent=1 and Type='Software'")?;

    for update in &updates {
        // C# evaluates the property getters in collection-initializer order:
        // Identity, then UpdateID, RevisionNumber, Title, IsUninstallable,
        // SupportUrl, MinDownloadSize, MaxDownloadSize, LastDeploymentChangeTime.
        // SAFETY: update is a live WUA Update.
        let identity = unsafe { update.Identity() }.com()?;
        // SAFETY: identity is a live WUA UpdateIdentity.
        let update_id = match unsafe { identity.UpdateID() }.com() {
            Ok(value) => bstr_to_string(&value),
            Err(error) => return Err(error),
        };
        // SAFETY: identity is a live WUA UpdateIdentity.
        let revision_number = unsafe { identity.RevisionNumber() }.com()?;
        // SAFETY: update is a live WUA Update.
        let title = match unsafe { update.Title() }.com() {
            Ok(value) => bstr_to_string(&value),
            Err(error) => return Err(error),
        };
        // SAFETY: update is a live WUA Update.
        let is_uninstallable = unsafe { update.IsUninstallable() }.com()?.as_bool();
        // SAFETY: update is a live WUA Update.
        let support_url = match unsafe { update.SupportUrl() }.com() {
            Ok(value) => bstr_to_string(&value),
            Err(error) => return Err(error),
        };
        // SAFETY: update is a live WUA Update.
        let min_download_size = decimal_to_string(&unsafe { update.MinDownloadSize() }.com()?);
        // SAFETY: update is a live WUA Update.
        let max_download_size = decimal_to_string(&unsafe { update.MaxDownloadSize() }.com()?);
        // SAFETY: update is a live WUA Update.
        let last_change = unsafe { update.LastDeploymentChangeTime() }.com()?;
        let last_change_text = oa_date_to_datetime_string(last_change)?;

        let pairs = [
            ("UpdateID", ConsoleValue::String(update_id)),
            ("RevisionNumber", ConsoleValue::I32(revision_number)),
            ("Title", ConsoleValue::String(title)),
            ("IsUninstallable", ConsoleValue::Bool(is_uninstallable)),
            ("SupportUrl", ConsoleValue::String(support_url)),
            ("MinDownloadSize", ConsoleValue::String(min_download_size)),
            ("MaxDownloadSize", ConsoleValue::String(max_download_size)),
            (
                "LastDeploymentChangeTime",
                ConsoleValue::String(last_change_text),
            ),
        ];
        let text = key_value_list_to_console_output(&pairs)
            .map_err(|e| UpdateError::Argument(e.to_string()))?;
        console::write_line(&text);
    }
    Ok(())
}

/// Formats a Win32 `DECIMAL` like `System.Decimal.ToString(CultureInfo.InvariantCulture)`:
/// invariant digits, no thousands separators, scale preserved, negative zero unsigned.
pub fn decimal_to_string(value: &DECIMAL) -> String {
    // SAFETY: reading the DECIMAL unions is valid for any bit pattern; the
    // scale/sign bytes and Lo64 cover every possible DECIMAL.
    let parts = unsafe { value.Anonymous1.Anonymous };
    let scale = parts.scale as usize;
    let negative = (parts.sign & 0x80) != 0;
    let hi = value.Hi32 as u128;
    // SAFETY: see above.
    let lo = unsafe { value.Anonymous2.Lo64 } as u128;
    let unscaled = (hi << 64) | lo;
    let digits = unscaled.to_string();

    let mut out = String::new();
    if negative && unscaled != 0 {
        out.push('-');
    }
    if scale == 0 {
        out.push_str(&digits);
    } else if digits.len() <= scale {
        out.push_str("0.");
        for _ in 0..(scale - digits.len()) {
            out.push('0');
        }
        out.push_str(&digits);
    } else {
        let split = digits.len() - scale;
        out.push_str(&digits[..split]);
        out.push('.');
        out.push_str(&digits[split..]);
    }
    out
}

/// `DateTime.FromOADate(value).ToString(CultureInfo.InvariantCulture)`.
///
/// Invariant `DateTime.ToString()` uses `MM/dd/yyyy HH:mm:ss`.
pub fn oa_date_to_datetime_string(value: f64) -> Result<String, UpdateError> {
    const MILLIS_PER_DAY: i64 = 86_400_000;
    const MILLIS_PER_DAY_F: f64 = 86_400_000.0;
    const DOUBLE_DATE_OFFSET: i64 = 59_926_435_200_000;
    const MAX_MILLIS: i64 = 315_537_897_600_000;
    const OADATE_MAX: f64 = 2_958_466.0;
    const OADATE_MIN: f64 = -657_435.0;

    if value >= OADATE_MAX || value <= OADATE_MIN {
        return Err(UpdateError::Argument("Not a legal OleAut date.".into()));
    }

    let offset = if value >= 0.0 { 0.5 } else { -0.5 };
    // .NET unchecked double->long conversion: NaN yields long.MinValue on x64.
    let mut millis = if value.is_nan() {
        i64::MIN
    } else {
        (value * MILLIS_PER_DAY_F + offset) as i64
    };
    if millis < 0 {
        millis = millis.wrapping_sub((millis % MILLIS_PER_DAY).wrapping_mul(2));
    }
    millis = millis.wrapping_add(DOUBLE_DATE_OFFSET);
    if millis < 0 || millis >= MAX_MILLIS {
        return Err(UpdateError::Argument("Not a legal OleAut date.".into()));
    }

    let days = millis / MILLIS_PER_DAY;
    let ms_of_day = millis % MILLIS_PER_DAY;
    let hour = ms_of_day / 3_600_000;
    let minute = (ms_of_day % 3_600_000) / 60_000;
    let second = (ms_of_day % 60_000) / 1_000;

    // Civil date from days since 0001-01-01 (proleptic Gregorian).
    // Hinnant's `civil_from_days`, shifted from 1970-01-01 (day 719162).
    let z = days - 719_162 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    Ok(format!(
        "{month:02}/{day:02}/{year:04} {hour:02}:{minute:02}:{second:02}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{DECIMAL_0, DECIMAL_0_0, DECIMAL_1, DECIMAL_1_0};

    fn make_decimal(hi: u32, lo: u64, scale: u8, sign: u8) -> DECIMAL {
        DECIMAL {
            wReserved: 0,
            Anonymous1: DECIMAL_0 {
                Anonymous: DECIMAL_0_0 { scale, sign },
            },
            Hi32: hi,
            Anonymous2: DECIMAL_1 {
                Anonymous: DECIMAL_1_0 {
                    Lo32: lo as u32,
                    Mid32: (lo >> 32) as u32,
                },
            },
        }
    }

    #[test]
    fn decimal_formatting_matches_dotnet_invariant() {
        assert_eq!(decimal_to_string(&make_decimal(0, 0, 0, 0)), "0");
        assert_eq!(decimal_to_string(&make_decimal(0, 100, 0, 0)), "100");
        assert_eq!(decimal_to_string(&make_decimal(0, 1234500, 4, 0)), "123.4500");
        assert_eq!(decimal_to_string(&make_decimal(0, 100, 2, 0x80)), "-1.00");
        assert_eq!(decimal_to_string(&make_decimal(0, 1, 4, 0)), "0.0001");
        // Negative zero drops the sign and keeps the scale, like System.Decimal.
        assert_eq!(decimal_to_string(&make_decimal(0, 0, 2, 0x80)), "0.00");
        assert_eq!(decimal_to_string(&make_decimal(0, 50, 1, 0x80)), "-5.0");
        assert_eq!(
            decimal_to_string(&make_decimal(u32::MAX, u64::MAX, 0, 0)),
            "79228162514264337593543950335"
        );
        assert_eq!(
            decimal_to_string(&make_decimal(u32::MAX, u64::MAX, 28, 0x80)),
            "-7.9228162514264337593543950335"
        );
    }

    #[test]
    fn oa_date_formatting_matches_dotnet_invariant() {
        assert_eq!(oa_date_to_datetime_string(45000.5).unwrap(), "03/15/2023 12:00:00");
        assert_eq!(oa_date_to_datetime_string(45000.0).unwrap(), "03/15/2023 00:00:00");
        assert_eq!(oa_date_to_datetime_string(0.0).unwrap(), "12/30/1899 00:00:00");
        assert_eq!(oa_date_to_datetime_string(1.0).unwrap(), "12/31/1899 00:00:00");
        assert_eq!(oa_date_to_datetime_string(2.0).unwrap(), "01/01/1900 00:00:00");
        assert_eq!(oa_date_to_datetime_string(-1.5).unwrap(), "12/29/1899 12:00:00");
        assert_eq!(oa_date_to_datetime_string(-1.25).unwrap(), "12/29/1899 06:00:00");
        assert_eq!(
            oa_date_to_datetime_string(43831.9999884259).unwrap(),
            "01/01/2020 23:59:59"
        );
        assert_eq!(
            oa_date_to_datetime_string(45678.123456789).unwrap(),
            "01/21/2025 02:57:46"
        );
    }

    #[test]
    fn oa_date_rejects_out_of_range() {
        assert!(matches!(
            oa_date_to_datetime_string(2_958_466.0),
            Err(UpdateError::Argument(ref m)) if m == "Not a legal OleAut date."
        ));
        assert!(matches!(
            oa_date_to_datetime_string(-657_435.0),
            Err(UpdateError::Argument(ref m)) if m == "Not a legal OleAut date."
        ));
    }
}
