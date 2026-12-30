//! Port of `Klocman.Tools.ProcessStartCommand` (C# `Tools/ProcessStartCommand.cs`).

use super::process_tools;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessStartCommand {
    pub arguments: String,
    pub file_name: String,
}

impl ProcessStartCommand {
    pub fn new(file_name: impl Into<String>) -> Self {
        Self::with_args(file_name, "")
    }

    pub fn with_args(file_name: impl Into<String>, args: impl Into<String>) -> Self {
        let file_name = file_name.into();
        let args = args.into();
        Self {
            file_name: file_name.trim().trim_matches(|c| c == '"' || c == '\'').to_string(),
            arguments: args.trim().to_string(),
        }
    }

    pub fn try_parse(command: &str) -> Option<ProcessStartCommand> {
        process_tools::separate_args_from_command(command).ok()
    }

    pub fn to_command_line(&self) -> String {
        self.to_string()
    }

    pub fn to_process_start_info(&self) -> (String, String) {
        (self.file_name.clone(), self.arguments.clone())
    }
}

impl std::fmt::Display for ProcessStartCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.arguments.is_empty() {
            write!(f, "\"{}\"", self.file_name)
        } else {
            write!(f, "\"{}\" {}", self.file_name, self.arguments)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn construction_trims_and_quotes() {
        let c = ProcessStartCommand::with_args("  \"C:\\app.exe\"  ", "  /S /Q  ");
        assert_eq!(c.file_name, "C:\\app.exe");
        assert_eq!(c.arguments, "/S /Q");
        assert_eq!(c.to_string(), "\"C:\\app.exe\" /S /Q");
        let c = ProcessStartCommand::new("app.exe");
        assert_eq!(c.to_string(), "\"app.exe\"");
    }
}
