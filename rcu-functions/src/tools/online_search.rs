//! Port of `Functions/Tools/OnlineSearchTools.cs`: URL builders and the
//! exact `HttpUtility.UrlEncode` semantics (spaces become `+`, unreserved
//! characters pass through, lowercase hex escapes).

use app_model::entry::ApplicationUninstallerEntry;
use kloc_tools::tools::windows_tools;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchSeparatorType {
    Plus,
    Escaped,
}

/// `System.Web.HttpUtility.UrlEncode`: UTF-8 bytes, space -> '+', unreserved
/// `A-Z a-z 0-9 - _ . ! * ( )` pass through, everything else `%XX` lowercase.
pub fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len() * 3);
    for &byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'*'
            | b'('
            | b')' => out.push(byte as char),
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02x}")),
        }
    }
    out
}

fn get_trimmed_name(entry: &ApplicationUninstallerEntry) -> String {
    let display_name_trimmed = entry.display_name_trimmed();
    if display_name_trimmed.chars().count() > 3 {
        display_name_trimmed
    } else {
        entry.display_name()
    }
}

fn get_full_name(entry: &ApplicationUninstallerEntry) -> String {
    entry.display_name()
}

/// `OnlineSearchTools.SearchOnline` URL construction half. The caller shows
/// the confirmation message box and launches each URL with ShellExecute.
pub fn build_search_urls(
    selected_uninstallers: &[ApplicationUninstallerEntry],
    search_string: &str,
    search_string_getter: fn(&ApplicationUninstallerEntry) -> String,
    space_replacement: SearchSeparatorType,
) -> Vec<String> {
    selected_uninstallers
        .iter()
        .map(search_string_getter)
        .filter(|x| !x.is_empty())
        .map(|str| match space_replacement {
            SearchSeparatorType::Plus => url_encode(&str),
            SearchSeparatorType::Escaped => url_encode(&str).replace('+', "%20"),
        })
        .map(|encoded| format!("{search_string}{encoded}"))
        .collect()
}

pub fn search_google_urls(items: &[ApplicationUninstallerEntry]) -> Vec<String> {
    build_search_urls(
        items,
        "https://www.google.com/search?q=",
        get_full_name,
        SearchSeparatorType::Plus,
    )
}

pub fn search_filehippo_urls(items: &[ApplicationUninstallerEntry]) -> Vec<String> {
    build_search_urls(
        items,
        "http://filehippo.com/search?q=",
        get_trimmed_name,
        SearchSeparatorType::Plus,
    )
}

pub fn search_sourceforge_urls(items: &[ApplicationUninstallerEntry]) -> Vec<String> {
    build_search_urls(
        items,
        "https://sourceforge.net/directory/?q=",
        get_trimmed_name,
        SearchSeparatorType::Escaped,
    )
}

pub fn search_fosshub_urls(items: &[ApplicationUninstallerEntry]) -> Vec<String> {
    build_search_urls(
        items,
        "https://www.fosshub.com/search/",
        get_trimmed_name,
        SearchSeparatorType::Escaped,
    )
}

pub fn search_alternativeto_urls(items: &[ApplicationUninstallerEntry]) -> Vec<String> {
    build_search_urls(
        items,
        "https://alternativeto.net/browse/search/?q=",
        get_trimmed_name,
        SearchSeparatorType::Plus,
    )
}

pub fn search_github_urls(items: &[ApplicationUninstallerEntry]) -> Vec<String> {
    build_search_urls(
        items,
        "https://github.com/search?q=",
        get_trimmed_name,
        SearchSeparatorType::Plus,
    )
}

pub fn search_slantco_urls(items: &[ApplicationUninstallerEntry]) -> Vec<String> {
    build_search_urls(
        items,
        "https://www.slant.co/search?query=",
        get_trimmed_name,
        SearchSeparatorType::Escaped,
    )
}

/// Gate used by `SearchOnline`.
pub fn is_network_available() -> bool {
    windows_tools::is_network_available_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encode_matches_httputility() {
        assert_eq!(url_encode("hello world"), "hello+world");
        assert_eq!(url_encode("a+b/c?d"), "a%2bb%2fc%3fd");
        assert_eq!(url_encode("Café & Co."), "Caf%c3%a9+%26+Co.");
        // .NET Framework HttpUtility leaves `*`, `(`, `)`, `!` unescaped.
        assert_eq!(url_encode("x*y_(z)!-."), "x*y_(z)!-.");
    }

    #[test]
    fn search_url_builders() {
        let mut entry = ApplicationUninstallerEntry::new();
        entry.set_display_name(Some("Xylophone"));
        let entries = [entry];
        assert_eq!(
            search_google_urls(&entries),
            vec!["https://www.google.com/search?q=Xylophone"]
        );
        assert_eq!(
            search_sourceforge_urls(&entries),
            vec!["https://sourceforge.net/directory/?q=Xylophone"]
        );
    }
}
