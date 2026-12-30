//! Port of `Klocman.Extensions.StringExtensions` (C# `StringExtensions.cs`).

use encoding_rs::WINDOWS_1251;
use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

use crate::string_tools::{invalid_path_chars, new_line_chars, replace_non_characters};

/// Equivalent of `System.StringComparison` values used in the port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    Ordinal,
    OrdinalIgnoreCase,
    InvariantIgnoreCase,
    CurrentCultureIgnoreCase,
    CurrentCulture,
}

impl Comparison {
    pub fn ignore_case(self) -> bool {
        matches!(
            self,
            Comparison::OrdinalIgnoreCase
                | Comparison::InvariantIgnoreCase
                | Comparison::CurrentCultureIgnoreCase
        )
    }

    pub fn ordinal(self) -> bool {
        matches!(self, Comparison::Ordinal | Comparison::OrdinalIgnoreCase)
    }
}

fn find_str(haystack: &str, needle: &str, comparison: Comparison) -> Option<usize> {
    if comparison.ordinal() {
        let h_lower;
        let n_lower;
        let (h, n): (&str, &str) = if comparison.ignore_case() {
            h_lower = haystack.to_lowercase();
            n_lower = needle.to_lowercase();
            (&h_lower, &n_lower)
        } else {
            (haystack, needle)
        };
        h.find(n)
    } else {
        // Culture comparison is approximated with case folding; byte offsets are
        // computed against the original string.
        let h_chars: Vec<(usize, char)> = haystack.char_indices().collect();
        let needle_chars: Vec<char> = needle.chars().collect();
        if needle_chars.is_empty() {
            return Some(0);
        }
        for start in 0..h_chars.len() {
            if start + needle_chars.len() > h_chars.len() {
                break;
            }
            let matches = needle_chars.iter().enumerate().all(|(i, &nc)| {
                let hc = h_chars[start + i].1;
                if comparison.ignore_case() {
                    hc.to_lowercase().eq(nc.to_lowercase())
                } else {
                    hc == nc
                }
            });
            if matches {
                return Some(h_chars[start].0);
            }
        }
        None
    }
}

/// `s.Contains(substring, comparison)`.
pub fn contains_with(value: &str, sub: &str, comparison: Comparison) -> bool {
    find_str(value, sub, comparison).is_some()
}

pub fn contains_all(s: &str, items: &[&str], comparison: Comparison) -> bool {
    items.iter().all(|item| contains_with(s, item, comparison))
}

pub fn contains_any(s: &str, items: &[&str], comparison: Comparison) -> bool {
    items.iter().any(|item| contains_with(s, item, comparison))
}

pub fn starts_with_any(s: &str, items: &[&str], comparison: Comparison) -> bool {
    items.iter().any(|item| starts_with(s, item, comparison))
}

pub fn starts_with(value: &str, prefix: &str, comparison: Comparison) -> bool {
    if comparison.ordinal() {
        if comparison.ignore_case() {
            let v: Vec<char> = value.chars().collect();
            let p: Vec<char> = prefix.chars().collect();
            if p.len() > v.len() {
                return false;
            }
            v.iter()
                .take(p.len())
                .zip(p.iter())
                .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
        } else {
            value.starts_with(prefix)
        }
    } else if !comparison.ignore_case() {
        value.starts_with(prefix)
    } else {
        let v: Vec<char> = value.chars().collect();
        let p: Vec<char> = prefix.chars().collect();
        if p.len() > v.len() {
            return false;
        }
        v.iter()
            .take(p.len())
            .zip(p.iter())
            .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
    }
}

pub fn ends_with(value: &str, suffix: &str, comparison: Comparison) -> bool {
    if comparison.ordinal() || !comparison.ignore_case() {
        if comparison.ignore_case() {
            let v: Vec<char> = value.chars().collect();
            let s: Vec<char> = suffix.chars().collect();
            if s.len() > v.len() {
                return false;
            }
            v[v.len() - s.len()..]
                .iter()
                .zip(s.iter())
                .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
        } else {
            value.ends_with(suffix)
        }
    } else {
        let v: Vec<char> = value.chars().collect();
        let s: Vec<char> = suffix.chars().collect();
        if s.len() > v.len() {
            return false;
        }
        v[v.len() - s.len()..]
            .iter()
            .zip(s.iter())
            .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
    }
}

/// Reverse the string using the specified pattern.
/// Example: String("Tester") Pattern(1,3,2) -> "Ttsere".
pub fn reverse(value: &str, pattern: &[usize]) -> Result<String, String> {
    let chars: Vec<char> = value.chars().collect();
    let total: usize = pattern.iter().sum();
    if chars.len() != total {
        return Err(
            "Pattern doesn't match the string. Sum of the pattern's parts has to have length equal to the length the string."
                .to_string(),
        );
    }
    let mut out = String::new();
    let mut index = 0;
    for &len in pattern {
        for c in chars[index..index + len].iter().rev() {
            out.push(*c);
        }
        index += len;
    }
    Ok(out)
}

pub fn to_hex_string(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

/// Split on `\r\n` and `\n`. `remove_empty` mirrors `StringSplitOptions.RemoveEmptyEntries`.
pub fn split_newlines(value: &str, remove_empty: bool) -> Vec<&str> {
    let mut parts: Vec<&str> = Vec::new();
    let mut rest = value;
    loop {
        let crlf = rest.find("\r\n");
        let lf = rest.find('\n');
        let next = match (crlf, lf) {
            (Some(a), Some(_)) => Some((a, 2, true)),
            (Some(a), None) => Some((a, 2, true)),
            (None, Some(b)) => Some((b, 1, false)),
            (None, None) => None,
        };
        match next {
            Some((idx, sep_len, _)) => {
                parts.push(&rest[..idx]);
                rest = &rest[idx + sep_len..];
            }
            None => {
                parts.push(rest);
                break;
            }
        }
    }
    if remove_empty {
        parts.retain(|p| !p.is_empty());
    }
    parts
}

/// Remove diacritics (accents) from a string.
pub fn strip_accents(input: &str) -> String {
    let text = safe_normalize(input, NormalizationForm::FormD).unwrap_or_else(|_| input.to_string());
    let filtered: String = text
        .chars()
        .filter(|&c| !is_combining_mark(c))
        .collect();
    safe_normalize(&filtered, NormalizationForm::FormC).unwrap_or(filtered)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalizationForm {
    FormC,
    FormD,
    FormKC,
    FormKD,
}

/// Safe version of normalize that doesn't crash on invalid code points.
/// Noncharacters are replaced with `?`.
pub fn safe_normalize(input: &str, form: NormalizationForm) -> Result<String, String> {
    let replaced = replace_non_characters(input, '?');
    Ok(match form {
        NormalizationForm::FormC => replaced.nfc().collect(),
        NormalizationForm::FormD => replaced.nfd().collect(),
        NormalizationForm::FormKC => replaced.nfkc().collect(),
        NormalizationForm::FormKD => replaced.nfkd().collect(),
    })
}

/// Remove any non-ascii characters and replace them with their ascii counterparts
/// (as the original: encode to CP1251 bytes, decode as ASCII).
pub fn downconvert_to_ascii(input: &str) -> String {
    let (bytes, _, _) = WINDOWS_1251.encode(input);
    bytes
        .iter()
        .map(|&b| if b < 0x80 { b as char } else { '?' })
        .collect()
}

/// Trim whitespace and ending punctuation, then remove supplied items from the end.
pub fn extended_trim_end_any(s: &str, trimmers: &[&str], comparison: Comparison) -> String {
    if s.is_empty() {
        return String::new();
    }
    let mut result = trim_ws(s);
    result = result.trim_end_matches([' ', ',', '.']).to_string();
    let mut rerun = true;
    while rerun {
        rerun = false;
        for trimmer in trimmers {
            if !ends_with(&result, trimmer, comparison) {
                continue;
            }
            if result.chars().count() <= trimmer.chars().count() {
                return String::new();
            }
            result = result
                .chars()
                .take(result.chars().count() - trimmer.chars().count())
                .collect();
            result = trim_ws(&result);
            result = result.trim_end_matches([' ', ',', '.']).to_string();
            rerun = true;
            break;
        }
    }
    result
}

/// Trim all whitespace and specified strings from start and end.
pub fn extended_trim(s: &str, trimmers: &[&str], comparison: Comparison) -> String {
    if s.is_empty() {
        return String::new();
    }
    let mut result = trim_ws(s);
    loop {
        let mut rerun = false;
        for trimmer in trimmers {
            if ends_with(&result, trimmer, comparison) {
                let result_len = result.chars().count();
                let trimmer_len = trimmer.chars().count();
                if result_len <= trimmer_len {
                    return String::new();
                }
                result = trim_ws(&result.chars().take(result_len - trimmer_len).collect::<String>());
                rerun = true;
            }
            if starts_with(&result, trimmer, comparison) {
                let result_len = result.chars().count();
                let trimmer_len = trimmer.chars().count();
                if result_len <= trimmer_len {
                    return String::new();
                }
                let after: String = result.chars().skip(trimmer_len).collect();
                result = trim_ws(&after);
                rerun = true;
            }
            if rerun {
                break;
            }
        }
        if !rerun {
            break;
        }
    }
    result
}

/// .NET `String.Trim()` whitespace: all Unicode White_Space characters.
pub fn trim_ws(s: &str) -> String {
    s.trim_matches(|c: char| is_dotnet_whitespace(c)).to_string()
}

pub fn is_dotnet_whitespace(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '\u{0085}' | '\u{00A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}'
                | '\u{202F}' | '\u{205F}' | '\u{3000}'
        )
}

pub fn is_dotnet_whitespace_char(c: char) -> bool {
    matches!(c as u32, 0x09..=0x0D)
        || matches!(c, ' ' | '\u{0085}' | '\u{00A0}' | '\u{1680}')
        || matches!(c as u32, 0x2000..=0x200A)
        || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}')
}

/// Index of the earliest occurrence of any of `chars` at or after `start_index`.
pub fn index_of_any_chars(s: &str, chars: &[char], start_index: usize) -> Option<usize> {
    let mut result: Option<usize> = None;
    for c in chars {
        if let Some(byte_idx) = s.get(start_index..) {
            if let Some(rel) = byte_idx.find(*c) {
                let idx = start_index + byte_idx[..rel].len();
                if result.is_none() || idx < result.unwrap() {
                    result = Some(idx);
                }
            }
        }
    }
    result
}

pub fn is_not_empty(input: Option<&str>) -> bool {
    input.map(|s| !s.is_empty()).unwrap_or(false)
}

pub fn remove_invalid_path_chars(value: &str) -> String {
    let invalid = invalid_path_chars();
    value.chars().filter(|c| !invalid.contains(c)).collect()
}

pub fn remove_new_lines(value: &str) -> String {
    let mut current = value.to_string();
    for nl in new_line_chars() {
        current = current.replace(nl, "");
    }
    current
}

/// Removes all non-word characters using Regex `[^\w ]`.
pub fn remove_special_characters(value: &str) -> String {
    // INFALLIBLE: literal pattern is valid regex syntax.
    static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\w ]").unwrap());
    RE.replace_all(value, "").into_owned()
}

fn is_all_upper(word: &str) -> bool {
    let mut has_cased = false;
    for c in word.chars() {
        if c.is_uppercase() {
            has_cased = true;
        } else if c.is_lowercase() {
            return false;
        }
    }
    has_cased
}

fn capitalize_word(word: &str, lower_rest: bool) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::new();
    out.extend(first.to_uppercase());
    if lower_rest {
        out.push_str(&chars.as_str().to_lowercase());
    } else {
        out.push_str(chars.as_str());
    }
    out
}

/// Approximation of `CultureInfo("en-US").TextInfo.ToTitleCase`: words that
/// contain a lowercase letter get their first letter upper-cased and the rest
/// lowered; all-uppercase words (including mixed letter/digit tokens like
/// `3D` or `PC`) are left untouched.
fn text_info_title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.is_empty() {
            return;
        }
        if is_all_upper(word) {
            out.push_str(word);
        } else {
            out.push_str(&capitalize_word(word, true));
        }
        word.clear();
    };
    for c in s.chars() {
        if c.is_alphanumeric() || c == '\'' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

pub fn to_pascal_case(base: &str) -> String {
    let base = trim_ws(base);
    if base.is_empty() {
        return String::new();
    }
    if !base.contains(' ') {
        return base;
    }
    let titled = text_info_title_case(&base);
    // String.Join("", split by whitespace with RemoveEmptyEntries)
    titled
        .split(|c: char| is_dotnet_whitespace(c))
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("")
}

pub fn to_camel_case(base: &str) -> String {
    if base.is_empty() {
        return String::new();
    }
    let pascal = to_pascal_case(base);
    let mut chars = pascal.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out: String = first.to_lowercase().collect();
    out.push_str(chars.as_str());
    out
}

pub fn to_title_case(base: &str) -> String {
    if base.is_empty() {
        return String::new();
    }
    let pascal = to_pascal_case(base);
    // C# pattern `(?<=\w)(?=[A-Z])`: insert a space before every ASCII uppercase
    // letter whose preceding character is a word character. The regex crate has
    // no lookaround, so the same rule is applied directly over chars.
    let spaced: String = {
        let mut out = String::with_capacity(pascal.len() + 4);
        let mut prev_is_word = false;
        for c in pascal.chars() {
            if c.is_ascii_uppercase() && prev_is_word {
                out.push(' ');
            }
            out.push(c);
            prev_is_word = c.is_alphanumeric() || c == '_';
        }
        out
    };
    let mut chars = spaced.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out: String = first.to_uppercase().collect();
    out.push_str(chars.as_str());
    out
}

pub fn to_normal_case(base: &str) -> String {
    if base.is_empty() {
        return String::new();
    }
    let lowered = to_title_case(base).to_lowercase();
    let mut chars = lowered.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out: String = first.to_uppercase().collect();
    out.push_str(chars.as_str());
    out
}

pub fn append(a: &str, b: &str) -> String {
    let mut out = String::with_capacity(a.len() + b.len());
    out.push_str(a);
    out.push_str(b);
    out
}

pub fn append_join(a: &str, parts: &[&str]) -> String {
    let mut out = a.to_string();
    for p in parts {
        out.push_str(p);
    }
    out
}

pub fn append_if(a: &str, expression: bool, parts: &[&str]) -> String {
    if expression {
        append_join(a, parts)
    } else {
        a.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_pattern() {
        // INFALLIBLE: pattern sum matches input length.
        assert_eq!(reverse("Tester", &[1, 3, 2]).unwrap(), "Ttsere");
        assert!(reverse("abc", &[1, 1]).is_err());
    }

    #[test]
    fn hex_string() {
        assert_eq!(to_hex_string(&[0xde, 0xad, 0xbe, 0xef]), "DEADBEEF");
        assert_eq!(to_hex_string(&[0, 1]), "0001");
    }

    #[test]
    fn split_newlines_basic() {
        assert_eq!(split_newlines("a\r\nb\nc", false), vec!["a", "b", "c"]);
        assert_eq!(split_newlines("a\r\n\r\nb", true), vec!["a", "b"]);
        assert_eq!(split_newlines("a\r\n\r\nb", false), vec!["a", "", "b"]);
    }

    #[test]
    fn accents() {
        assert_eq!(strip_accents("café"), "cafe");
        assert_eq!(strip_accents("ÁÉÍÓÚ"), "AEIOU");
        assert_eq!(strip_accents("plain"), "plain");
    }

    #[test]
    fn extended_trim_end_trims() {
        let trimmers = ["corp", "inc"];
        assert_eq!(
            extended_trim_end_any("Acme Corp, Inc.", &trimmers, Comparison::InvariantIgnoreCase),
            "Acme"
        );
        assert_eq!(
            extended_trim_end_any("Acme", &trimmers, Comparison::InvariantIgnoreCase),
            "Acme"
        );
        assert_eq!(
            extended_trim_end_any("Corp", &trimmers, Comparison::InvariantIgnoreCase),
            ""
        );
    }

    #[test]
    fn extended_trim_both_ends() {
        // "xx hellox" ends with 'x', so the trailing "o" trimmer does not fire.
        assert_eq!(
            extended_trim("xx hellox", &["xx", "o"], Comparison::InvariantIgnoreCase),
            "hellox"
        );
        assert_eq!(
            extended_trim("xx hello", &["xx", "o"], Comparison::InvariantIgnoreCase),
            "hell"
        );
    }

    #[test]
    fn case_conversions() {
        assert_eq!(to_pascal_case("hello world"), "HelloWorld");
        assert_eq!(to_pascal_case("helloWorld"), "helloWorld");
        assert_eq!(to_camel_case("hello world"), "helloWorld");
        assert_eq!(to_title_case("helloWorld"), "Hello World");
        assert_eq!(to_normal_case("helloWorld"), "Hello world");
    }

    #[test]
    fn title_case_preserves_all_uppercase_words() {
        // TextInfo.ToTitleCase leaves all-uppercase words untouched.
        assert_eq!(
            to_pascal_case("Showing 3D Objects under This PC"),
            "Showing3DObjectsUnderThisPC"
        );
        assert_eq!(to_pascal_case("hello WORLD"), "HelloWORLD");
    }

    #[test]
    fn special_chars() {
        assert_eq!(remove_special_characters("Hello, World!"), "Hello World");
        assert_eq!(remove_new_lines("a\r\nb\nc\rd"), "abcd");
    }
}
