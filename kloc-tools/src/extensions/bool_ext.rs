//! Port of `Klocman.Extensions.BooleanTools` (C# `BooleanTools.cs`).
//!
//! `CheckState` is WinForms' tri-state value. It is modeled here as an enum
//! so the non-UI core can use the same conversions.

use crate::properties::{COMMON_UNKNOWN, NO, YES};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Unchecked,
    Checked,
    Indeterminate,
}

impl CheckState {
    /// `CheckState.Checked` returns true, everything else returns false.
    pub fn to_bool(self) -> bool {
        self == CheckState::Checked
    }

    /// `CheckState.Indeterminate` being `None`.
    pub fn to_null_bool(self) -> Option<bool> {
        match self {
            CheckState::Indeterminate => None,
            CheckState::Checked => Some(true),
            CheckState::Unchecked => Some(false),
        }
    }
}

pub fn bool_to_check_state(value: bool) -> CheckState {
    if value {
        CheckState::Checked
    } else {
        CheckState::Unchecked
    }
}

pub fn null_bool_to_check_state(value: Option<bool>) -> CheckState {
    match value {
        None => CheckState::Indeterminate,
        Some(true) => CheckState::Checked,
        Some(false) => CheckState::Unchecked,
    }
}

/// Convert boolean to the localisation `Yes`/`No` strings.
pub fn to_yes_no(value: bool) -> &'static str {
    if value {
        YES
    } else {
        NO
    }
}

/// Convert nullable boolean to localisation `Yes`/`No`/`Unknown`.
pub fn null_bool_to_yes_no(value: Option<bool>) -> &'static str {
    match value {
        Some(v) => to_yes_no(v),
        None => COMMON_UNKNOWN,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_state_roundtrips() {
        assert!(CheckState::Checked.to_bool());
        assert!(!CheckState::Unchecked.to_bool());
        assert!(!CheckState::Indeterminate.to_bool());
        assert_eq!(CheckState::Indeterminate.to_null_bool(), None);
        assert_eq!(CheckState::Checked.to_null_bool(), Some(true));
        assert_eq!(CheckState::Unchecked.to_null_bool(), Some(false));
        assert_eq!(bool_to_check_state(true), CheckState::Checked);
        assert_eq!(bool_to_check_state(false), CheckState::Unchecked);
        assert_eq!(null_bool_to_check_state(None), CheckState::Indeterminate);
        assert_eq!(null_bool_to_check_state(Some(true)), CheckState::Checked);
        assert_eq!(null_bool_to_check_state(Some(false)), CheckState::Unchecked);
    }

    #[test]
    fn yes_no_strings() {
        assert_eq!(to_yes_no(true), "Yes");
        assert_eq!(to_yes_no(false), "No");
        assert_eq!(null_bool_to_yes_no(None), "Unknown");
        assert_eq!(null_bool_to_yes_no(Some(true)), "Yes");
    }
}
