//! Port of `Klocman.IO` (C# `IO/`).

pub mod arguments;
pub mod dism_tools;
pub mod file_size;
pub mod msi_tools;
pub mod net_framework_tools;
pub mod sys_restore;
pub mod wmi_queries;
pub mod windows_feature_info;

pub use file_size::{FileSize, SizeRange};
