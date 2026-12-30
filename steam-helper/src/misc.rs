//! Port of `SteamHelper.Misc` (`Misc.cs`).

/// `Misc.SeparateArgsFromCommand`: returns `(filename, arguments)`.
/// `Err(())` mirrors the C# `FormatException`/`ArgumentException` cases.
pub fn separate_args_from_command(full_command: Option<&str>) -> Result<(String, String), ()> {
    let full_command = full_command.ok_or(())?.trim();
    if full_command.is_empty() {
        return Err(());
    }
    let chars: Vec<char> = full_command.chars().collect();
    let first_dot = match chars.iter().position(|&c| c == '.') {
        Some(i) => i,
        None => return Err(()),
    };

    let mut path_end: Option<usize> = chars[..first_dot].iter().position(|&c| c == '"');
    if let Some(open) = path_end {
        let close = match chars[open + 1..].iter().position(|&c| c == '"') {
            Some(i) => open + 1 + i,
            None => return Err(()),
        };
        path_end = Some(close + 1);
    }

    if path_end.is_none() {
        let mut end_index = 0usize;
        loop {
            let dot = match chars[end_index..].iter().position(|&c| c == '.') {
                Some(i) => end_index + i,
                None => break,
            };
            let space = index_of_any(&chars, " ,:;?-=", dot);
            let dash = index_of_any(&chars, "\\/", dot);
            let space = match space {
                Some(s) => s,
                None => break,
            };
            if dash.is_none() || space < dash.unwrap() {
                path_end = Some(space);
                break;
            }
            end_index = dash.unwrap();
        }
    }

    let (filename, args) = match path_end {
        Some(pe) if pe < chars.len() => {
            let f: String = chars[..pe].iter().collect();
            let a: String = chars[pe..].iter().collect();
            (f.trim_end().to_string(), a.trim_start().to_string())
        }
        _ => (full_command.to_string(), String::new()),
    };
    let filename = filename.trim_matches('"').to_string();
    Ok((filename, args))
}

fn index_of_any(chars: &[char], set: &str, start: usize) -> Option<usize> {
    if start >= chars.len() {
        return None;
    }
    chars[start..]
        .iter()
        .position(|c| set.contains(*c))
        .map(|i| start + i)
}
