//! Port of `Klocman.IO.Arguments` (C# `IO/Arguments.cs`).

use std::collections::HashMap;


/// Splits the command line. Matches the C# implementation: the builder
/// starts as a copy of `command_line`, `"` toggles `escaped`, unescaped
/// spaces become `\n`, then the string is split on `\n` dropping empty
/// entries, and (if requested) matching quote pairs are removed.
pub fn split_command_line(command_line: &str, remove_matching_quotes: bool) -> Vec<String> {
    let mut translated: Vec<char> = command_line.chars().collect();
    let mut escaped = false;
    for ch in translated.iter_mut() {
        if *ch == '"' {
            escaped = !escaped;
        }
        if *ch == ' ' && !escaped {
            *ch = '\n';
        }
    }
    let joined: String = translated.into_iter().collect();
    let mut to_return: Vec<String> = joined
        .split('\n')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if remove_matching_quotes {
        for s in to_return.iter_mut() {
            *s = self::remove_matching_quotes(s);
        }
    }
    to_return
}

/// Removes matching quote pairs by repeatedly deleting the first and last
/// `"` until the indices are equal (or only one quote remains).
pub fn remove_matching_quotes(string_to_trim: &str) -> String {
    let chars: Vec<char> = string_to_trim.chars().collect();
    let mut s: Vec<char> = chars;
    loop {
        let first = s.iter().position(|&c| c == '"');
        let last = s.iter().rposition(|&c| c == '"');
        match (first, last) {
            (Some(f), Some(l)) if f != l => {
                // Remove the last index first so the first index isn't shifted.
                s.remove(l);
                s.remove(f);
            }
            _ => break,
        }
    }
    s.into_iter().collect()
}

#[derive(Debug, Clone, Default)]
pub struct Arguments {
    parameters: HashMap<String, Vec<String>>,
    waiting_parameter: Option<String>,
}

impl Arguments {
    /// Creates an argument parser. C# splits each argument with
    /// `Regex("^-{1,2}|^/|=|:")` limited to 3 parts. The Rust `regex` crate
    /// has no lookbehind; `^` alternation is replicated by checking the
    /// prefix manually on each call.
    pub fn new<I, S>(arguments: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut result = Self::default();
        for argument in arguments {
            let argument = argument.as_ref();
            let parts = split_argument(argument);
            match parts.len() {
                1 => result.add_value_to_waiting_argument(&parts[0]),
                2 => {
                    result.add_waiting_argument_as_flag();
                    result.waiting_parameter = Some(parts[1].clone());
                }
                3 => {
                    result.add_waiting_argument_as_flag();
                    let values_without_quotes = remove_matching_quotes(&parts[2]);
                    let values: Vec<String> = values_without_quotes
                        .split(',')
                        .map(str::to_string)
                        .collect();
                    result.add_list_values(&parts[1], &values);
                }
                _ => {}
            }
        }
        result.add_waiting_argument_as_flag();
        result
    }

    fn add_list_values(&mut self, argument: &str, values: &[String]) {
        for list_value in values {
            self.add(argument, list_value);
        }
    }

    fn add_waiting_argument_as_flag(&mut self) {
        if let Some(waiting) = self.waiting_parameter.take() {
            let _ = self.add_single(&waiting, "true");
        }
    }

    fn add_value_to_waiting_argument(&mut self, value: &str) {
        if let Some(waiting) = self.waiting_parameter.take() {
            let value = remove_matching_quotes(value);
            self.add(&waiting, &value);
        }
    }

    pub fn count(&self) -> usize {
        self.parameters.len()
    }

    /// Adds the value to the argument's list.
    pub fn add(&mut self, argument: &str, value: &str) {
        self.parameters
            .entry(argument.to_string())
            .or_default()
            .push(value.to_string());
    }

    /// Adds a single value; fails if the argument was already defined.
    pub fn add_single(&mut self, argument: &str, value: &str) -> Result<(), String> {
        if self.parameters.contains_key(argument) {
            return Err(format!("Argument {argument} has already been defined"));
        }
        self.parameters
            .entry(argument.to_string())
            .or_default()
            .push(value.to_string());
        Ok(())
    }

    pub fn remove(&mut self, argument: &str) {
        self.parameters.remove(argument);
    }

    pub fn is_true(&self, argument: &str) -> Result<bool, String> {
        self.assert_single(argument)?;
        let arg = self.get(argument);
        Ok(match arg {
            Some(values) => values
                .first()
                .map(|v| v.eq_ignore_ascii_case("true"))
                .unwrap_or(false),
            None => false,
        })
    }

    fn assert_single(&self, argument: &str) -> Result<(), String> {
        if let Some(values) = self.get(argument) {
            if values.len() > 1 {
                return Err(format!(
                    "{argument} has been specified more than once, expecting single value"
                ));
            }
        }
        Ok(())
    }

    pub fn single(&self, argument: &str) -> Result<Option<String>, String> {
        self.assert_single(argument)?;
        if let Some(values) = self.get(argument) {
            if !self.is_true(argument)? && !values.is_empty() {
                return Ok(Some(values[0].clone()));
            }
        }
        Ok(None)
    }

    pub fn exists(&self, argument: &str) -> bool {
        self.get(argument).map(|v| !v.is_empty()).unwrap_or(false)
    }

    pub fn get(&self, parameter: &str) -> Option<&Vec<String>> {
        self.parameters.get(parameter)
    }
}

/// Mirrors `Regex("^-{1,2}|^/|=|:", IgnoreCase).Split(argument, 3)`.
fn split_argument(argument: &str) -> Vec<String> {
    // The regex alternation only matches at the start for dashes/slashes and
    // anywhere for `=` or `:`. `Regex.Split(input, count)` limits the result
    // to at most `count` parts (the remainder stays in the final part).
    let mut parts: Vec<String> = Vec::with_capacity(3);
    let mut rest = argument;
    let mut at_start = true;
    while parts.len() < 2 {
        let Some((pos, len)) = find_first_delimiter(rest, at_start) else {
            break;
        };
        parts.push(rest[..pos].to_string());
        rest = &rest[pos + len..];
        at_start = false;
    }
    parts.push(rest.to_string());
    parts
}

/// Returns the byte offset and length of the first delimiter in `s`. The
/// `^`-anchored alternatives (`-`, `--`, `/`) only match when `at_start` is
/// true, i.e. at the beginning of the original input.
fn find_first_delimiter(s: &str, at_start: bool) -> Option<(usize, usize)> {
    let bytes = s.as_bytes();
    if at_start {
        if bytes.starts_with(b"--") {
            return Some((0, 2));
        }
        if bytes.starts_with(b"-") || bytes.starts_with(b"/") {
            return Some((0, 1));
        }
    }
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'=' || b == b':' {
            return Some((i, 1));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_command_line_quotes_and_spaces() {
        assert_eq!(
            split_command_line(r#""C:\Program Files\app.exe" /S /Q"#, true),
            vec![r"C:\Program Files\app.exe", "/S", "/Q"]
        );
        assert_eq!(
            split_command_line(r#""C:\Program Files\app.exe" /S"#, false),
            vec![r#""C:\Program Files\app.exe""#, "/S"]
        );
        assert_eq!(split_command_line("  a   b  ", true), vec!["a", "b"]);
        assert_eq!(split_command_line("", true), Vec::<String>::new());
    }

    #[test]
    fn remove_quotes_pairs() {
        assert_eq!(remove_matching_quotes(r#""hello""#), "hello");
        assert_eq!(remove_matching_quotes(r#""#), r#""#);
        assert_eq!(remove_matching_quotes("abc"), "abc");
        assert_eq!(remove_matching_quotes(r#"a "b" c"#), r#"a b c"#);
    }

    #[test]
    fn argument_parser_values_and_flags() {
        let args = Arguments::new(["-a", "value", "--flag", "-list=x,y", "-q", "/single:1"]);
        assert_eq!(args.count(), 5);
        assert!(args.is_true("flag").unwrap());
        assert_eq!(args.single("a").unwrap().as_deref(), Some("value"));
        assert_eq!(
            args.get("list").unwrap().clone(),
            vec!["x".to_string(), "y".to_string()]
        );
        assert!(args.is_true("q").unwrap());
        assert_eq!(args.single("q").unwrap(), None);
        assert!(args.exists("single"));
        assert_eq!(args.single("single").unwrap().as_deref(), Some("1"));
    }

    #[test]
    fn argument_parser_single_and_multi_value_errors() {
        let args = Arguments::new(["-multi=1,2"]);
        assert!(args.is_true("multi").is_err());
        assert!(args.single("multi").is_err());
        let mut args = Arguments::new(Vec::<String>::new());
        args.add_single("k", "v").unwrap();
        assert_eq!(
            args.add_single("k", "w").unwrap_err(),
            "Argument k has already been defined"
        );
        args.remove("k");
        assert!(!args.exists("k"));
    }

    #[test]
    fn waiting_parameter_semantics() {
        // A value with no waiting parameter is dropped.
        let args = Arguments::new(["orphan", "-a", "1"]);
        assert_eq!(args.count(), 1);
        assert_eq!(args.get("a").unwrap(), &vec!["1".to_string()]);
        // A second dash while waiting marks the first as a "true" flag.
        let args = Arguments::new(["-first", "-second"]);
        assert!(args.is_true("first").unwrap());
        assert!(args.is_true("second").unwrap());
    }
}
