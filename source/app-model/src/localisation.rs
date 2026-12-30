//! Port of the `UninstallTools.Properties.Localisation` resource strings used by
//! the junk, startup and factory code (en-US neutral resources).

pub const JUNK_REMOVER_CONFIDENCE: &str = "Confidence";

pub const CONFIDENCE_BAD: &str = "Bad";
pub const CONFIDENCE_GOOD: &str = "Good";
pub const CONFIDENCE_QUESTIONABLE: &str = "Questionable";
pub const CONFIDENCE_UNKNOWN: &str = "Unknown";
pub const CONFIDENCE_VERY_GOOD: &str = "Very good";

pub const CONFIDENCE_PART_COMPANY_NAME_DID_NOT_MATCH: &str = "Company name did not match";
pub const CONFIDENCE_PART_COMPANY_NAME_MATCH: &str = "Company name matched";
pub const CONFIDENCE_PART_DIRECTORY_STILL_USED: &str =
    "Directory is used by other installed applications";
pub const CONFIDENCE_PART_EXPLICIT_CONNECTION: &str =
    "Item is explicitly mentioned in the uninstaller";
pub const CONFIDENCE_PART_IS_UNINSTALLER_REGISTRY_KEY: &str = "Registry entry of the uninstaller";
pub const CONFIDENCE_PART_ITEM_NAME_EQUALS_COMPANY_NAME: &str =
    "Item seems to be a whole publisher category";
pub const CONFIDENCE_PART_PRODUCT_NAME_DODGY_MATCH: &str = "Product name did not match very well";
pub const CONFIDENCE_PART_PRODUCT_NAME_PERFECT_MATCH: &str = "Product name matched perfectly";
pub const CONFIDENCE_PART_QUESTIONABLE_DIRECTORY_NAME: &str = "Directory name is questionable";
pub const CONFIDENCE_PART_IS_STORE_APP: &str = "Removal of Store App data is problematic";
pub const CONFIDENCE_PART_ALL_SUBDIRS_MATCHED: &str =
    "Directory is, or will be empty after removing junk.";

pub const CONFIDENCE_PF_EMPTY_FOLDER: &str = "Empty folder";
pub const CONFIDENCE_PF_EXECS_PRESENT: &str = "Executables are present";
pub const CONFIDENCE_PF_FILES_PRESENT: &str = "Files are present";
pub const CONFIDENCE_PF_MANY_FILES_PRESENT: &str = "Many files are present";
pub const CONFIDENCE_PF_NAME_IS_USED: &str = "Program name is recognized";
pub const CONFIDENCE_PF_NO_SUBDIRS: &str = "No sub directories";
pub const CONFIDENCE_PF_PUBLISHER_IS_USED: &str = "Publisher is recognized";

pub const CONFIDENCE_STARTUP_IS_RUN_ONCE: &str = "Entry will be ran only once";
pub const CONFIDENCE_STARTUP_STARTUP_MATCHED: &str = "Entry is matched to the application";

pub const CONFIDENCE_USED_BY_SIMILAR_NAMED_APP: &str =
    "Might belong to a different app with a similar name";
pub const CONFIDENCE_DIRECTLY_INSIDE_KNOWN_FOLDER: &str = "Located directly inside a Known Folder";

pub const JUNK_DRIVE_GROUP_NAME: &str = "Files and directories";
pub const JUNK_PROGRAM_FILES_ORPHANS_GROUP_NAME: &str = "Program Files orphan";
pub const JUNK_REGISTRY_GROUP_NAME: &str = "Registry";
pub const JUNK_STARTUP_GROUP_NAME: &str = "Startup";
pub const JUNK_FIREWALL_RULE_GROUP_NAME: &str = "Firewall rule";
pub const JUNK_USER_ASSIST_GROUP_NAME: &str = "User assist";
pub const JUNK_WER_REPORTS_GROUP_NAME: &str = "Windows Error Reporting reports";
pub const JUNK_APP_COMPAT_GROUP_NAME: &str = "Application compatibility";
pub const JUNK_CLSID_GROUP_NAME: &str = "CLSID classes";
pub const JUNK_UNINSTALLER_KEY_GROUP_NAME: &str = "Uninstaller reference";
pub const JUNK_UNINSTALLER_LOCATION_GROUP_NAME: &str = "Uninstaller location";
pub const JUNK_SHORTCUT_GROUP_NAME: &str = "Shortcut";
pub const JUNK_AUDIO_POLICY_GROUP_NAME: &str = "Audio policy config";
pub const JUNK_EVENT_LOG_GROUP_NAME: &str = "Event Log logs";
pub const JUNK_TRACING_GROUP_NAME: &str = "Tracing information";
pub const JUNK_INSTALLED_FOLDERS_GROUP_NAME: &str = "Installed folder list";
pub const JUNK_DEBUG_TRACING_GROUP_NAME: &str = "Debug Tracing/Logging Configuration";

pub const JUNK_PROGRESS_STARTUP: &str = "Setting up junk scanners...";
pub const JUNK_PROGRESS_FINISHING: &str = "Finishing up...";

pub const STARTUP_ENTRIES: &str = "Startup commands";
pub const STARTUP_MANAGER_LOADING: &str = "Loading...";
pub const STARTUP_MANAGER_MESSAGE_DELETE_HEADER: &str = "Remove selected programs from startup?";
pub const STARTUP_MANAGER_MESSAGE_DELETE_DETAILS: &str = "They will no longer be opened during boot. Make sure the selected items are not required before removing them.";
pub const STARTUP_MANAGER_MESSAGE_DELETE_TITLE: &str = "Startup Manager";
pub const STARTUP_MANAGER_FAILED_ENABLE_FILE_NOT_FOUND: &str =
    "Failed to enable this entry, the following file was not found:";
pub const STARTUP_SHORT_NAME_TASK: &str = "Task";
pub const STARTUP_SHORT_NAME_BROWSER_HELPER: &str = "Browser Helper Object";
pub const STARTUP_SHORT_NAME_SERVICE: &str = "Service";
pub const ERROR_INVALID_REG_KEYS: &str = "Invalid or unknown startup registry key(s):";

pub const UNINSTALLER_TYPE_STEAM: &str = "Steam";
pub const CHOCOLATEY_FACTORY_UNINSTALL_IN_CHOCOLATEY_JUNK_NAME: &str = "Uninstall in Chocolatey";

pub const PROGRESS_MSI: &str = "Scanning installed MSI products...";
pub const PROGRESS_MSI_SUB: &str = "Found {0} application GUIDs";
pub const PROGRESS_REGISTRY: &str = "Scanning registry for uninstallers...";
pub const PROGRESS_REGISTRY_GATHERING: &str = "Gathering registry keys";
pub const PROGRESS_REGISTRY_PROCESSING: &str = "Processing {0}";
pub const PROGRESS_GATHER_UNINSTALLER_INFO: &str = "Generating missing uninstaller information...";
pub const PROGRESS_DRIVE_SCAN: &str = "Scanning drives for applications...";
pub const PROGRESS_DRIVE_SCAN_GATHERING: &str = "Gathering directories";
pub const PROGRESS_APP_STORES: &str = "Scanning application stores...";
pub const PROGRESS_APP_STORES_TEMPLATES: &str = "Searching for application templates";
pub const PROGRESS_APP_STORES_STEAM: &str = "Searching for Steam Apps";
pub const PROGRESS_APP_STORES_WIN_STORE: &str = "Searching for Windows Store Apps";
pub const PROGRESS_APP_STORES_WIN_FEATURES: &str = "Searching for Windows Features";
pub const PROGRESS_APP_STORES_WIN_UPDATES: &str = "Searching for Windows Updates";
pub const PROGRESS_APP_STORES_CHOCOLATEY: &str = "Searching for Chocolatey packages";
pub const PROGRESS_APP_STORES_OCULUS: &str = "Searching for Oculus Apps";
pub const PROGRESS_APP_STORES_SCOOP: &str = "Searching for Scoop packages";
pub const PROGRESS_MERGING: &str = "Merging discovered applications...";
pub const PROGRESS_MERGING_STORES: &str = "Merging applications from stores";
pub const PROGRESS_MERGING_DRIVES: &str = "Merging applications from drives";
pub const PROGRESS_GENERATING_INFO: &str = "Generating missing information...";
pub const PROGRESS_STARTUP: &str = "Searching for start-up entries";

pub const MANAGER_ERROR_PREMATURE_WORKER_STOP: &str = "Uninstall worker stopped prematurely";
pub const MANAGER_ERROR_SKIPPED: &str = "Skipped by user";

pub const UNINSTALL_ERROR_NOWAYTOUNINSTALL: &str =
    "There is no valid way of uninstalling this entry";
pub const UNINSTALL_ERROR_UNINSTALLER_RETURNED_CODE: &str = "Uninstaller returned error code: ";
pub const UNINSTALL_ERROR_UNINSTALLER_TIMED_OUT: &str = "Uninstaller timed out";

pub const UNINSTALL_STATUS_COMPLETED: &str = "Completed";
pub const UNINSTALL_STATUS_FAILED: &str = "Failed";
pub const UNINSTALL_STATUS_INVALID: &str = "Invalid";
pub const UNINSTALL_STATUS_PAUSED: &str = "Paused";
pub const UNINSTALL_STATUS_PROTECTED: &str = "Protected";
pub const UNINSTALL_STATUS_SKIPPED: &str = "Skipped";
pub const UNINSTALL_STATUS_UNINSTALLING: &str = "Uninstalling";
pub const UNINSTALL_STATUS_WAITING: &str = "Waiting";
