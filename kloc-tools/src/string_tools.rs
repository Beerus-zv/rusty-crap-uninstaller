//! Port of `Klocman.Tools.StringTools` (C# `StringTools.cs`).

use std::path::MAIN_SEPARATOR;

use crate::extensions::string_ext::{
    extended_trim_end_any, safe_normalize, strip_accents, Comparison, NormalizationForm,
};
use crate::string_tools::private::*;

mod private {
    pub fn is_valid_code_point(point: u32) -> bool {
        point < 0xfdd0
            || (point >= 0xfdf0
                && (point & 0xffff) != 0xffff
                && (point & 0xfffe) != 0xfffe
                && point <= 0x10ffff)
    }
}

/// Windows `Path.GetInvalidFileNameChars()`: all control characters and `<>:"/\|?*`.
pub fn invalid_file_name_chars() -> Vec<char> {
    let mut v: Vec<char> = (0u8..32).map(|b| b as char).collect();
    v.extend(['<', '>', ':', '"', '/', '\\', '|', '?', '*']);
    v
}

/// Windows `Path.GetInvalidPathChars()`: control characters `0..31`.
pub fn invalid_path_chars() -> Vec<char> {
    (0u8..32).map(|b| b as char).collect()
}

/// `Environment.NewLine` on Windows is `\r\n`.
pub fn new_line_chars() -> [&'static str; 3] {
    ["\r\n", "\n", "\r"]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StringToolsError {
    ArgumentNull(&'static str),
    Argument(&'static str),
    Format(String),
    ArgumentOutOfRange(&'static str),
}

impl std::fmt::Display for StringToolsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StringToolsError::ArgumentNull(name) => write!(f, "Value cannot be null. (Parameter '{name}')"),
            StringToolsError::Argument(msg) => write!(f, "{msg}"),
            StringToolsError::Format(msg) => write!(f, "{msg}"),
            StringToolsError::ArgumentOutOfRange(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for StringToolsError {}

/// Atetmpt to extract percentage from a string. "Test 63% of tests" returns 63. "Nope 11" returns -1;
/// Only the first percent sign is parsed.
pub fn try_extract_percentage(to_parse: &str) -> i32 {
    let chars: Vec<char> = to_parse.chars().collect();
    let Some(index) = chars.iter().position(|&c| c == '%') else {
        return -1;
    };
    if index == 0 {
        return -1;
    }

    let mut num_index: i32 = -1;
    let mut i = index as i32 - 1;
    while i >= 0 {
        let c = chars[i as usize];
        if c.is_ascii_digit() {
            num_index = i;
        } else {
            break;
        }
        i -= 1;
    }

    if num_index < index as i32 && num_index >= 0 {
        let number: String = chars[num_index as usize..index].iter().collect();
        if let Ok(result) = number.parse::<i32>() {
            return result;
        }
    }
    -1
}

/// Damerau-Levenshtein distance (as implemented in the original — plain
/// Levenshtein recurrence). Lower is more similar.
pub fn compare_similarity(s: &str, t: &str) -> i32 {
    let s: Vec<char> = s.chars().collect();
    let t: Vec<char> = t.chars().collect();
    if s.is_empty() {
        return t.len() as i32;
    }
    if t.is_empty() {
        return s.len() as i32;
    }
    let n = s.len();
    let m = t.len();
    let mut d = vec![vec![0i32; m + 1]; n + 1];
    for i in 0..=n {
        d[i][0] = i as i32;
    }
    for j in 0..=m {
        d[0][j] = j as i32;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = if t[j - 1] == s[i - 1] { 0 } else { 1 };
            let min1 = d[i - 1][j] + 1;
            let min2 = d[i][j - 1] + 1;
            let min3 = d[i - 1][j - 1] + cost;
            d[i][j] = min1.min(min2).min(min3);
        }
    }
    d[n][m]
}

/// Get a unique name based on the supplied baseName. If baseName is found in
/// otherItems it is postfixed by a number `(1)`, `(2)`, …
pub fn get_unique_name<S: AsRef<str>>(
    base_name: &str,
    other_items: Option<&[S]>,
) -> Result<String, StringToolsError> {
    let base_name = base_name.trim();
    let base_name = safe_normalize(base_name, NormalizationForm::FormC).map_err(|_| {
        StringToolsError::Argument("String contains invalid characters.")
    })?;

    let Some(other_items) = other_items else {
        return Ok(base_name);
    };

    let other_list: Vec<String> = other_items
        .iter()
        .map(|x| x.as_ref().to_lowercase())
        .collect();

    for i in 0..i32::MAX {
        let counted = if i != 0 {
            format!("{base_name} ({i})")
        } else {
            base_name.clone()
        };
        if !other_list.contains(&counted.to_lowercase()) {
            return Ok(counted);
        }
    }
    Err(StringToolsError::ArgumentOutOfRange(
        "Unique name reached int.MaxValue",
    ))
}

pub fn string_contains_filter(input: &str, filter: &str) -> bool {
    let input = strip_accents(input);
    let filter = strip_accents(filter);
    filter
        .split(' ')
        .all(|str_| input.to_lowercase().contains(&str_.to_lowercase()))
}

/// Strip version number from the end of a string: "MyApp 1.023.1" -> "MyApp".
pub fn strip_string_from_version_number(input: &str) -> String {
    let mut input = input.to_string();
    loop {
        let previous_len = input.chars().count();
        input = input.trim().to_string();

        if input.is_empty() {
            return String::new();
        }

        if input.ends_with(')') {
            if let Some(bracket) = input.rfind('(') {
                if input[..bracket].chars().count() > 4 {
                    input = input[..bracket].trim_end().to_string();
                }
            }
        }

        input = extended_trim_end_any(
            &input,
            &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", ".", ",", "-", "_"],
            Comparison::InvariantIgnoreCase,
        )
        .trim_end()
        .to_string();

        if input.to_lowercase().ends_with(" v") {
            let cut = input.chars().count() - 2;
            input = input.chars().take(cut).collect();
        }

        input = extended_trim_end_any(
            &input,
            &["Application", "Helper", " v", " CE"],
            Comparison::InvariantIgnoreCase,
        )
        .trim_end()
        .to_string();

        if input.chars().count() == previous_len {
            break;
        }
    }
    input
}

/// Replace Unicode noncharacters with `replacement`.
pub fn replace_non_characters(input: &str, replacement: char) -> String {
    let mut sb = String::with_capacity(input.len());
    for c in input.chars() {
        let point = c as u32;
        if is_valid_code_point(point) {
            sb.push(c);
        } else {
            sb.push(replacement);
        }
    }
    sb
}

/// Replacement honoring `StringComparison` (ordinal variants and invariant
/// case-insensitive, matching how the original uses it).
pub fn replace_with_comparison(
    source: &str,
    old_value: &str,
    new_value: &str,
    comparison: Comparison,
) -> String {
    if old_value.is_empty() {
        return source.to_string();
    }
    let s_chars: Vec<char> = source.chars().collect();
    let o_chars: Vec<char> = old_value.chars().collect();
    let mut sb = String::new();
    let mut previous_index = 0usize;
    let mut search_from = 0usize;
    loop {
        let Some(found) = find_from(&s_chars, &o_chars, search_from, comparison) else {
            break;
        };
        sb.extend(&s_chars[previous_index..found]);
        sb.push_str(new_value);
        let next = found + o_chars.len();
        previous_index = next;
        search_from = next;
    }
    sb.extend(&s_chars[previous_index..]);
    sb
}

fn find_from(
    haystack: &[char],
    needle: &[char],
    from: usize,
    comparison: Comparison,
) -> Option<usize> {
    if needle.is_empty() || from > haystack.len() || needle.len() > haystack.len() {
        return None;
    }
    let last_start = haystack.len() - needle.len();
    for start in from..=last_start {
        let matches = needle.iter().enumerate().all(|(i, &nc)| {
            let hc = haystack[start + i];
            match comparison {
                Comparison::Ordinal => hc == nc,
                Comparison::OrdinalIgnoreCase
                | Comparison::InvariantIgnoreCase
                | Comparison::CurrentCultureIgnoreCase => hc.to_lowercase().eq(nc.to_lowercase()),
                Comparison::CurrentCulture => hc == nc,
            }
        });
        if matches {
            return Some(start);
        }
    }
    None
}

/// `PathTools.GenerousCombine` helper for separator (kept here to avoid cycle).
pub fn directory_separator() -> char {
    MAIN_SEPARATOR
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_percentage() {
        assert_eq!(try_extract_percentage("Test 63% of tests"), 63);
        assert_eq!(try_extract_percentage("Nope 11"), -1);
        assert_eq!(try_extract_percentage("% at start"), -1);
        assert_eq!(try_extract_percentage("100%"), 100);
        assert_eq!(try_extract_percentage("done 12 34%"), 34);
        assert_eq!(try_extract_percentage("x 12345678901%"), -1);
    }

    #[test]
    fn similarity() {
        assert_eq!(compare_similarity("", ""), 0);
        assert_eq!(compare_similarity("abc", ""), 3);
        assert_eq!(compare_similarity("", "abc"), 3);
        assert_eq!(compare_similarity("kitten", "sitting"), 3);
        assert_eq!(compare_similarity("abc", "abc"), 0);
    }

    #[test]
    fn unique_name() {
        assert_eq!(get_unique_name("App", None::<&[String]>).unwrap(), "App");
        let existing = vec!["App".to_string(), "App (1)".to_string()];
        assert_eq!(get_unique_name("App", Some(&existing)).unwrap(), "App (2)");
        let existing = vec!["other".to_string()];
        assert_eq!(get_unique_name("  App  ", Some(&existing)).unwrap(), "App");
    }

    #[test]
    fn version_stripping() {
        assert_eq!(strip_string_from_version_number("MyApp 1.023.1"), "MyApp");
        assert_eq!(strip_string_from_version_number("MyApp"), "MyApp");
        assert_eq!(strip_string_from_version_number("MyApp (1.0)"), "MyApp");
        assert_eq!(strip_string_from_version_number("MyApp Helper 2.0"), "MyApp");
        assert_eq!(strip_string_from_version_number("MyApp v1"), "MyApp");
        assert_eq!(strip_string_from_version_number(""), "");
    }

    #[test]
    fn filter_matching() {
        assert!(string_contains_filter("Café del Mar", "cafe mar"));
        assert!(!string_contains_filter("Café del Mar", "cafe tea"));
        assert!(string_contains_filter("Hello", ""));
    }

    #[test]
    fn non_characters() {
        assert_eq!(replace_non_characters("ok\u{fdd0}x", '?'), "ok?x");
        assert_eq!(replace_non_characters("normal", '?'), "normal");
        assert_eq!(replace_non_characters("a\u{ffff}b", '?'), "a?b");
    }

    #[test]
    fn replace_case_insensitive() {
        assert_eq!(
            replace_with_comparison("Foo foo FOO", "foo", "x", Comparison::InvariantIgnoreCase),
            "x x x"
        );
        assert_eq!(
            replace_with_comparison("Foo foo", "foo", "x", Comparison::Ordinal),
            "Foo x"
        );
    }
}
