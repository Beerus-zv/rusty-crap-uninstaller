//! Port of `Klocman.Tools.MachineType` (C# `Tools/MachineType.cs`).

use crate::properties::COMMON_UNKNOWN;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MachineType {
    Unknown,
    X86,
    X64,
    Ia64,
    Arm64,
}

impl MachineType {
    /// Localised display name (`CommonStrings.Unknown` for `Unknown`, the enum
    /// name otherwise — the C# `[LocalisedName]` attribute only overrides Unknown).
    pub fn localised_name(self) -> &'static str {
        match self {
            MachineType::Unknown => COMMON_UNKNOWN,
            MachineType::X86 => "X86",
            MachineType::X64 => "X64",
            MachineType::Ia64 => "Ia64",
            MachineType::Arm64 => "ARM64",
        }
    }
}
