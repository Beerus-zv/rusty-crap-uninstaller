//! Port of `UninstallTools/UninstallerType.cs`.

/// C# `UninstallerType`. Values keep the C# ordinal order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(i32)]
pub enum UninstallerType {
    #[default]
    Unknown = 0,
    Msiexec = 1,
    InnoSetup = 2,
    Steam = 3,
    Nsis = 4,
    InstallShield = 5,
    SdbInst = 6,
    WindowsFeature = 7,
    WindowsUpdate = 8,
    StoreApp = 9,
    SimpleDelete = 10,
    Chocolatey = 11,
    Oculus = 12,
    PowerShell = 13,
}

impl UninstallerType {
    pub fn as_str(self) -> &'static str {
        match self {
            UninstallerType::Unknown => "Unknown",
            UninstallerType::Msiexec => "Msiexec",
            UninstallerType::InnoSetup => "InnoSetup",
            UninstallerType::Steam => "Steam",
            UninstallerType::Nsis => "Nsis",
            UninstallerType::InstallShield => "InstallShield",
            UninstallerType::SdbInst => "SdbInst",
            UninstallerType::WindowsFeature => "WindowsFeature",
            UninstallerType::WindowsUpdate => "WindowsUpdate",
            UninstallerType::StoreApp => "StoreApp",
            UninstallerType::SimpleDelete => "SimpleDelete",
            UninstallerType::Chocolatey => "Chocolatey",
            UninstallerType::Oculus => "Oculus",
            UninstallerType::PowerShell => "PowerShell",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "Unknown" => UninstallerType::Unknown,
            "Msiexec" => UninstallerType::Msiexec,
            "InnoSetup" => UninstallerType::InnoSetup,
            "Steam" => UninstallerType::Steam,
            "Nsis" => UninstallerType::Nsis,
            "InstallShield" => UninstallerType::InstallShield,
            "SdbInst" => UninstallerType::SdbInst,
            "WindowsFeature" => UninstallerType::WindowsFeature,
            "WindowsUpdate" => UninstallerType::WindowsUpdate,
            "StoreApp" => UninstallerType::StoreApp,
            "SimpleDelete" => UninstallerType::SimpleDelete,
            "Chocolatey" => UninstallerType::Chocolatey,
            "Oculus" => UninstallerType::Oculus,
            "PowerShell" => UninstallerType::PowerShell,
            _ => return None,
        })
    }
}

impl std::fmt::Display for UninstallerType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
