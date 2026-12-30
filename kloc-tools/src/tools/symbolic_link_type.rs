//! Port of `Klocman.Tools.SymbolicLinkType` (C# `Tools/SymbolicLinkType.cs`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolicLinkType {
    File = 0,
    Directory = 1,
}
