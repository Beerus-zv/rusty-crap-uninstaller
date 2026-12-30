//! Port of `Klocman.DisplayMode` and `Klocman.YesNoAsk` (C# `DisplayMode.cs`, `YesNoAsk.cs`).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DisplayMode {
    #[default]
    Closed,
    Simple,
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum YesNoAsk {
    #[default]
    Ask = 0,
    Yes = 1,
    No = 2,
}

impl YesNoAsk {
    /// Localised display name via `Localisation.Enums_YesNoAsk_*`.
    pub fn localised_name(self) -> &'static str {
        match self {
            YesNoAsk::Ask => "Ask",
            YesNoAsk::Yes => "Yes",
            YesNoAsk::No => "No",
        }
    }
}
