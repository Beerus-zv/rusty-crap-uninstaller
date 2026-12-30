//! Port of `Klocman.Tools.Sift4` (C# `Sift4.cs`).
//!
//! Algorithm by Siderite:
//! <https://siderite.blogspot.com/2014/11/super-fast-and-accurate-string-distance.html>

use std::collections::VecDeque;

struct OffsetPair {
    c1: i32,
    c2: i32,
    is_transposition: bool,
}

/// Options for [`Sift4::general_distance`]. `None` fields use the same defaults
/// as the C# constructor.
#[derive(Clone, Default)]
pub struct Options {
    pub max_distance: Option<i32>,
    pub tokenizer: Option<fn(Option<&str>) -> Vec<String>>,
    pub token_matcher: Option<fn(&str, &str) -> bool>,
    pub matching_evaluator: Option<fn(&str, &str) -> f64>,
    pub local_length_evaluator: Option<fn(f64) -> f64>,
    pub transposition_cost_evaluator: Option<fn(i32, i32) -> f64>,
    pub transpositions_evaluator: Option<fn(f64, f64) -> f64>,
}

pub struct Sift4 {
    max_distance: Option<i32>,
    tokenizer: fn(Option<&str>) -> Vec<String>,
    token_matcher: fn(&str, &str) -> bool,
    matching_evaluator: fn(&str, &str) -> f64,
    local_length_evaluator: fn(f64) -> f64,
    transposition_cost_evaluator: fn(i32, i32) -> f64,
    transpositions_evaluator: fn(f64, f64) -> f64,
}

fn default_tokenizer(s: Option<&str>) -> Vec<String> {
    match s {
        None => Vec::new(),
        Some(s) => s.chars().map(|c| c.to_string()).collect(),
    }
}

fn default_token_matcher(t1: &str, t2: &str) -> bool {
    t1 == t2
}

fn default_matching_evaluator(_t1: &str, _t2: &str) -> f64 {
    1.0
}

fn default_local_length_evaluator(l: f64) -> f64 {
    l
}

fn default_transposition_cost_evaluator(_c1: i32, _c2: i32) -> f64 {
    1.0
}

fn default_transpositions_evaluator(l: f64, t: f64) -> f64 {
    l - t
}

impl Sift4 {
    pub fn new(options: Option<Options>) -> Self {
        let options = options.unwrap_or_default();
        Self {
            max_distance: options.max_distance,
            tokenizer: options.tokenizer.unwrap_or(default_tokenizer),
            token_matcher: options.token_matcher.unwrap_or(default_token_matcher),
            matching_evaluator: options.matching_evaluator.unwrap_or(default_matching_evaluator),
            local_length_evaluator: options
                .local_length_evaluator
                .unwrap_or(default_local_length_evaluator),
            transposition_cost_evaluator: options
                .transposition_cost_evaluator
                .unwrap_or(default_transposition_cost_evaluator),
            transpositions_evaluator: options
                .transpositions_evaluator
                .unwrap_or(default_transpositions_evaluator),
        }
    }

    /// General distance algorithm working on tokens.
    pub fn general_distance(&self, s1: Option<&str>, s2: Option<&str>, max_offset: i32) -> f64 {
        let t1 = (self.tokenizer)(s1);
        let t2 = (self.tokenizer)(s2);

        let l1 = t1.len() as i32;
        let l2 = t2.len() as i32;

        if l1 == 0 {
            return (self.local_length_evaluator)(l2 as f64);
        }
        if l2 == 0 {
            return (self.local_length_evaluator)(l1 as f64);
        }

        let mut c1: i32 = 0;
        let mut c2: i32 = 0;
        let mut lcss: f64 = 0.0;
        let mut local_cs: f64 = 0.0;
        let mut trans: f64 = 0.0;
        let mut offset_arr: VecDeque<OffsetPair> = VecDeque::new();

        while c1 < l1 && c2 < l2 {
            let i1 = c1 as usize;
            let i2 = c2 as usize;
            if (self.token_matcher)(&t1[i1], &t2[i2]) {
                local_cs += (self.matching_evaluator)(&t1[i1], &t2[i2]);
                let mut is_transposition = false;
                let mut idx = 0usize;
                while idx < offset_arr.len() {
                    let ofs_c1 = offset_arr[idx].c1;
                    let ofs_c2 = offset_arr[idx].c2;
                    if c1 <= ofs_c1 || c2 <= ofs_c2 {
                        is_transposition = (c2 - c1).abs() >= (ofs_c2 - ofs_c1).abs();
                        if is_transposition {
                            trans += (self.transposition_cost_evaluator)(c1, c2);
                        } else if !offset_arr[idx].is_transposition {
                            offset_arr[idx].is_transposition = true;
                            trans += (self.transposition_cost_evaluator)(ofs_c1, ofs_c2);
                        }
                        break;
                    }
                    let remove = c1 > ofs_c2 && c2 > ofs_c1;
                    if remove {
                        offset_arr.remove(idx);
                    } else {
                        idx += 1;
                    }
                }
                offset_arr.push_back(OffsetPair {
                    c1,
                    c2,
                    is_transposition,
                });
            } else {
                lcss += (self.local_length_evaluator)(local_cs);
                local_cs = 0.0;
                if c1 != c2 {
                    let m = c1.min(c2);
                    c1 = m;
                    c2 = m;
                }
                let mut i = 0;
                while i < max_offset && (c1 + i < l1 || c2 + i < l2) {
                    if c1 + i < l1
                        && (self.token_matcher)(&t1[(c1 + i) as usize], &t2[c2 as usize])
                    {
                        c1 += i - 1;
                        c2 -= 1;
                        break;
                    }
                    if c2 + i < l2
                        && (self.token_matcher)(&t1[c1 as usize], &t2[(c2 + i) as usize])
                    {
                        c1 -= 1;
                        c2 += i - 1;
                        break;
                    }
                    i += 1;
                }
            }
            c1 += 1;
            c2 += 1;
            if let Some(max_distance) = self.max_distance {
                let temporary_distance = (self.local_length_evaluator)(c1.max(c2) as f64)
                    - (self.transpositions_evaluator)(lcss, trans);
                if temporary_distance >= max_distance as f64 {
                    return temporary_distance.round();
                }
            }
            if c1 >= l1 || c2 >= l2 {
                lcss += (self.local_length_evaluator)(local_cs);
                local_cs = 0.0;
                let m = c1.min(c2);
                c1 = m;
                c2 = m;
            }
        }
        lcss += (self.local_length_evaluator)(local_cs);
        ((self.local_length_evaluator)(l1.max(l2) as f64)
            - (self.transpositions_evaluator)(lcss, trans))
            .round()
    }

    /// Static distance algorithm working on strings, computing transpositions.
    pub fn common_distance(
        s1: Option<&str>,
        s2: Option<&str>,
        max_offset: i32,
        max_distance: i32,
    ) -> f64 {
        let s1: Vec<char> = s1.map(|s| s.chars().collect()).unwrap_or_default();
        let s2: Vec<char> = s2.map(|s| s.chars().collect()).unwrap_or_default();
        let l1 = s1.len() as i32;
        let l2 = s2.len() as i32;

        if l1 == 0 {
            return l2 as f64;
        }
        if l2 == 0 {
            return l1 as f64;
        }

        let mut c1: i32 = 0;
        let mut c2: i32 = 0;
        let mut lcss: i32 = 0;
        let mut local_cs: i32 = 0;
        let mut trans: i32 = 0;
        let mut offset_arr: VecDeque<OffsetPair> = VecDeque::new();

        while c1 < l1 && c2 < l2 {
            if s1[c1 as usize] == s2[c2 as usize] {
                local_cs += 1;
                let mut is_transposition = false;
                let mut idx = 0usize;
                while idx < offset_arr.len() {
                    let ofs_c1 = offset_arr[idx].c1;
                    let ofs_c2 = offset_arr[idx].c2;
                    if c1 <= ofs_c1 || c2 <= ofs_c2 {
                        is_transposition = (c2 - c1).abs() >= (ofs_c2 - ofs_c1).abs();
                        if is_transposition {
                            trans += 1;
                        } else if !offset_arr[idx].is_transposition {
                            offset_arr[idx].is_transposition = true;
                            trans += 1;
                        }
                        break;
                    }
                    let remove = c1 > ofs_c2 && c2 > ofs_c1;
                    if remove {
                        offset_arr.remove(idx);
                    } else {
                        idx += 1;
                    }
                }
                offset_arr.push_back(OffsetPair {
                    c1,
                    c2,
                    is_transposition,
                });
            } else {
                lcss += local_cs;
                local_cs = 0;
                if c1 != c2 {
                    let m = c1.min(c2);
                    c1 = m;
                    c2 = m;
                }
                let mut i = 0;
                while i < max_offset && (c1 + i < l1 || c2 + i < l2) {
                    if c1 + i < l1 && s1[(c1 + i) as usize] == s2[c2 as usize] {
                        c1 += i - 1;
                        c2 -= 1;
                        break;
                    }
                    if c2 + i < l2 && s1[c1 as usize] == s2[(c2 + i) as usize] {
                        c1 -= 1;
                        c2 += i - 1;
                        break;
                    }
                    i += 1;
                }
            }
            c1 += 1;
            c2 += 1;
            if max_distance > 0 {
                let temporary_distance = c1.max(c2) - (lcss - trans);
                if temporary_distance >= max_distance {
                    return temporary_distance as f64;
                }
            }
            if c1 >= l1 || c2 >= l2 {
                lcss += local_cs;
                local_cs = 0;
                let m = c1.min(c2);
                c1 = m;
                c2 = m;
            }
        }
        lcss += local_cs;
        (l1.max(l2) - (lcss - trans)) as f64
    }

    /// Standard Sift algorithm, using strings and taking only maxOffset.
    pub fn simplest_distance(s1: Option<&str>, s2: Option<&str>, max_offset: i32) -> i32 {
        let s1 = s1.unwrap_or("");
        let s2 = s2.unwrap_or("");
        // ASCII fast path: byte equality matches char equality and avoids two
        // temporary Vec<char> allocations per comparison.
        if s1.is_ascii() && s2.is_ascii() {
            return simplest_distance_slice(s1.as_bytes(), s2.as_bytes(), max_offset);
        }
        let a: Vec<char> = s1.chars().collect();
        let b: Vec<char> = s2.chars().collect();
        simplest_distance_slice(&a, &b, max_offset)
    }
}

fn simplest_distance_slice<T: PartialEq + Copy>(s1: &[T], s2: &[T], max_offset: i32) -> i32 {
    let l1 = s1.len() as i32;
    let l2 = s2.len() as i32;

    if l1 == 0 {
        return l2;
    }
    if l2 == 0 {
        return l1;
    }

    let mut c1: i32 = 0;
    let mut c2: i32 = 0;
    let mut lcss: i32 = 0;
    let mut local_cs: i32 = 0;

    while c1 < l1 && c2 < l2 {
        if s1[c1 as usize] == s2[c2 as usize] {
            local_cs += 1;
        } else {
            lcss += local_cs;
            local_cs = 0;
            if c1 != c2 {
                let m = c1.max(c2);
                c1 = m;
                c2 = m;
            }
            let mut i = 0;
            while i < max_offset && (c1 + i < l1 && c2 + i < l2) {
                if c1 + i < l1 && s1[(c1 + i) as usize] == s2[c2 as usize] {
                    c1 += i - 1;
                    c2 -= 1;
                    break;
                }
                if c2 + i < l2 && s1[c1 as usize] == s2[(c2 + i) as usize] {
                    c1 -= 1;
                    c2 += i - 1;
                    break;
                }
                i += 1;
            }
        }
        c1 += 1;
        c2 += 1;
    }
    lcss += local_cs;
    l1.max(l2) - lcss
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplest_empty() {
        assert_eq!(Sift4::simplest_distance(None, None, 5), 0);
        assert_eq!(Sift4::simplest_distance(Some(""), Some("abc"), 5), 3);
        assert_eq!(Sift4::simplest_distance(Some("abc"), None, 5), 3);
    }

    #[test]
    fn simplest_identical() {
        assert_eq!(Sift4::simplest_distance(Some("hello"), Some("hello"), 5), 0);
    }

    #[test]
    fn simplest_basic_distance() {
        assert_eq!(Sift4::simplest_distance(Some("hello"), Some("hallo"), 5), 1);
        assert_eq!(Sift4::simplest_distance(Some("kitten"), Some("sitting"), 5), 3);
        assert!(Sift4::simplest_distance(Some("abc"), Some("xyz"), 5) >= 2);
    }

    #[test]
    fn simplest_transposition() {
        // Matches the C# algorithm trace: "test"/"tset" yields 1.
        assert_eq!(Sift4::simplest_distance(Some("test"), Some("tset"), 5), 1);
    }

    #[test]
    fn common_and_general_match_for_simple_cases() {
        assert_eq!(Sift4::common_distance(Some("hello"), Some("hallo"), 5, 0), 1.0);
        assert_eq!(Sift4::common_distance(Some("test"), Some("tset"), 5, 0), 1.0);
        let g = Sift4::new(None);
        assert_eq!(g.general_distance(Some("hello"), Some("hello"), 5), 0.0);
        assert_eq!(g.general_distance(Some("hello"), Some("hallo"), 5), 1.0);
    }
}
