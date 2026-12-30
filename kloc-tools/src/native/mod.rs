//! Port of `Klocman.Native` (C# `Native/`).

pub mod control_panel_canonical_names;
pub mod csidl;
pub mod msi_wrapper;
pub mod wmi;

pub use control_panel_canonical_names::ControlPanelCanonicalNames;
pub use csidl::Csidl;
