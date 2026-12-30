//! Port of `Klocman.Native.ControlPanelCanonicalNames`
//! (C# `Native/ControlPanelCanonicalNames.cs`).
//!
//! Enum names are converted to strings verbatim; the enum casts to `i32` in
//! declaration order starting at 0.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ControlPanelCanonicalNames {
    ActionCenter = 0,
    AdministrativeTools,
    AutoPlay,
    BiometricDevices,
    BitLockerDriveEncryption,
    ColorManagement,
    CredentialManager,
    DateAndTime,
    DefaultPrograms,
    DeviceManager,
    DevicesAndPrinters,
    Display,
    EaseOfAccessCenter,
    ParentalControls,
    FileHistory,
    FolderOptions,
    Fonts,
    HomeGroup,
    IndexingOptions,
    Infrared,
    InternetOptions,
    IscsiInitiator,
    IsnsServer,
    Keyboard,
    Language,
    LocationSettings,
    Mouse,
    MpioConfiguration,
    NetworkAndSharingCenter,
    NotificationAreaIcons,
    PenAndTouch,
    Personalization,
    PhoneAndModem,
    PowerOptions,
    ProgramsAndFeatures,
    Recovery,
    RegionAndLanguage,
    RemoteAppAndDesktopConnections,
    Sound,
    SpeechRecognition,
    StorageSpaces,
    SyncCenter,
    System,
    TabletPcSettings,
    Taskbar,
    Troubleshooting,
    TsAppInstall,
    UserAccounts,
    WindowsAnytimeUpgrade,
    WindowsDefender,
    WindowsFirewall,
    MobilityCenter,
    PortableWorkspaceCreator,
    WindowsUpdate,
    WorkFolders,
}

impl ControlPanelCanonicalNames {
    /// C# `ToString()` — declaration-order name with the original casing.
    pub fn name(self) -> &'static str {
        match self {
            Self::ActionCenter => "ActionCenter",
            Self::AdministrativeTools => "AdministrativeTools",
            Self::AutoPlay => "AutoPlay",
            Self::BiometricDevices => "BiometricDevices",
            Self::BitLockerDriveEncryption => "BitLockerDriveEncryption",
            Self::ColorManagement => "ColorManagement",
            Self::CredentialManager => "CredentialManager",
            Self::DateAndTime => "DateAndTime",
            Self::DefaultPrograms => "DefaultPrograms",
            Self::DeviceManager => "DeviceManager",
            Self::DevicesAndPrinters => "DevicesAndPrinters",
            Self::Display => "Display",
            Self::EaseOfAccessCenter => "EaseOfAccessCenter",
            Self::ParentalControls => "ParentalControls",
            Self::FileHistory => "FileHistory",
            Self::FolderOptions => "FolderOptions",
            Self::Fonts => "Fonts",
            Self::HomeGroup => "HomeGroup",
            Self::IndexingOptions => "IndexingOptions",
            Self::Infrared => "Infrared",
            Self::InternetOptions => "InternetOptions",
            Self::IscsiInitiator => "iSCSIInitiator",
            Self::IsnsServer => "iSNSServer",
            Self::Keyboard => "Keyboard",
            Self::Language => "Language",
            Self::LocationSettings => "LocationSettings",
            Self::Mouse => "Mouse",
            Self::MpioConfiguration => "MPIOConfiguration",
            Self::NetworkAndSharingCenter => "NetworkAndSharingCenter",
            Self::NotificationAreaIcons => "NotificationAreaIcons",
            Self::PenAndTouch => "PenAndTouch",
            Self::Personalization => "Personalization",
            Self::PhoneAndModem => "PhoneAndModem",
            Self::PowerOptions => "PowerOptions",
            Self::ProgramsAndFeatures => "ProgramsAndFeatures",
            Self::Recovery => "Recovery",
            Self::RegionAndLanguage => "RegionAndLanguage",
            Self::RemoteAppAndDesktopConnections => "RemoteAppAndDesktopConnections",
            Self::Sound => "Sound",
            Self::SpeechRecognition => "SpeechRecognition",
            Self::StorageSpaces => "StorageSpaces",
            Self::SyncCenter => "SyncCenter",
            Self::System => "System",
            Self::TabletPcSettings => "TabletPCSettings",
            Self::Taskbar => "Taskbar",
            Self::Troubleshooting => "Troubleshooting",
            Self::TsAppInstall => "TSAppInstall",
            Self::UserAccounts => "UserAccounts",
            Self::WindowsAnytimeUpgrade => "WindowsAnytimeUpgrade",
            Self::WindowsDefender => "WindowsDefender",
            Self::WindowsFirewall => "WindowsFirewall",
            Self::MobilityCenter => "MobilityCenter",
            Self::PortableWorkspaceCreator => "PortableWorkspaceCreator",
            Self::WindowsUpdate => "WindowsUpdate",
            Self::WorkFolders => "WorkFolders",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_values() {
        assert_eq!(ControlPanelCanonicalNames::ActionCenter as i32, 0);
        assert_eq!(ControlPanelCanonicalNames::WorkFolders as i32, 54);
        assert_eq!(ControlPanelCanonicalNames::IscsiInitiator.name(), "iSCSIInitiator");
        assert_eq!(ControlPanelCanonicalNames::IsnsServer.name(), "iSNSServer");
        assert_eq!(ControlPanelCanonicalNames::TabletPcSettings.name(), "TabletPCSettings");
        assert_eq!(
            ControlPanelCanonicalNames::ProgramsAndFeatures.name(),
            "ProgramsAndFeatures"
        );
    }
}
