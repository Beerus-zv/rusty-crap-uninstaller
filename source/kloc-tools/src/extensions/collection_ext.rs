//! Port of `Klocman.Extensions.CollectionExtensions` (C# `CollectionExtensions.cs`).

use crate::extensions::string_ext::Comparison;

/// Wrap `obj` in an iterator that yields it once.
pub fn to_enumerable<T>(obj: T) -> std::iter::Once<T> {
    std::iter::once(obj)
}

/// Recursively select all subitems based on `subitem_selector`
/// (pre-order: item itself, then recursive children).
pub fn select_many_recursively<T, F, I>(enumerable: I, mut subitem_selector: F) -> Vec<T>
where
    I: IntoIterator<Item = T>,
    F: FnMut(&T) -> Vec<T>,
{
    let mut out = Vec::new();
    fn rec<T, F: FnMut(&T) -> Vec<T>>(item: T, selector: &mut F, out: &mut Vec<T>) {
        let children = selector(&item);
        out.push(item);
        for child in children {
            rec(child, selector, out);
        }
    }
    for item in enumerable {
        rec(item, &mut subitem_selector, &mut out);
    }
    out
}

/// Move item at `old_index` to `new_index`.
pub fn move_item<T>(list: &mut Vec<T>, old_index: usize, new_index: usize) {
    let item = list.remove(old_index);
    list.insert(new_index, item);
}

/// Move item at `old_index` to `old_index + 1`; no-op if already last.
pub fn move_up<T>(list: &mut Vec<T>, old_index: usize) {
    if list.len().saturating_sub(1) > old_index {
        move_item(list, old_index, old_index + 1);
    }
}

/// Move item at `old_index` to `old_index - 1`; no-op if already first.
pub fn move_down<T>(list: &mut Vec<T>, old_index: usize) {
    if old_index > 0 {
        move_item(list, old_index, old_index - 1);
    }
}

/// `CountEquals`: enumerate at most count+1 elements.
pub fn count_equals<T, I: IntoIterator<Item = T>>(collection: I, count: i64) -> bool {
    let mut i: i64 = 0;
    for _ in collection {
        i += 1;
        if i > count {
            return false;
        }
    }
    i == count
}

/// Distinct using a custom equality comparator (keeps first occurrence).
pub fn distinct_by<T, I, F>(source: I, mut equality: F) -> Vec<T>
where
    I: IntoIterator<Item = T>,
    F: FnMut(&T, &T) -> bool,
{
    let mut seen: Vec<T> = Vec::new();
    for item in source {
        if seen.iter().any(|x| equality(&item, x)) {
            continue;
        }
        seen.push(item);
    }
    seen
}

/// Run `action` on each item as enumerated and yield it (lazy).
pub fn do_for_each<T, I, F>(collection: I, mut action: F) -> impl Iterator<Item = T>
where
    I: IntoIterator<Item = T>,
    F: FnMut(&T),
{
    collection.into_iter().map(move |item| {
        action(&item);
        item
    })
}

/// Eager `ForEach`.
pub fn for_each<T, I, F>(collection: I, mut action: F)
where
    I: IntoIterator<Item = T>,
    F: FnMut(T),
{
    for item in collection {
        action(item);
    }
}

/// Index of `element` in the array, or -1.
pub fn get_position_of_element<T: PartialEq>(array: &[T], element: &T) -> i32 {
    match array.iter().position(|x| x == element) {
        Some(i) => i as i32,
        None => -1,
    }
}

/// Random element or `None` when empty (C# returns `default(T)`).
pub fn get_random_element<T: Clone>(items: &[T]) -> Option<T> {
    match items.len() {
        0 => None,
        1 => Some(items[0].clone()),
        n => {
            // Mirrors Random.Next(0, n); use std::time-based simple xorshift.
            let mut x = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x9E3779B97F4A7C15)
                ^ 0x9E3779B97F4A7C15;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            Some(items[(x as usize) % n].clone())
        }
    }
}

/// Remove every item contained in `items`.
pub fn remove_all<T: PartialEq + Clone>(collection: &mut Vec<T>, items: &[T]) {
    for item in items {
        if let Some(pos) = collection.iter().position(|x| x == item) {
            collection.remove(pos);
        }
    }
}

/// Remove every item for which `predicate` returns true.
pub fn remove_all_where<T: Clone + PartialEq>(collection: &mut Vec<T>, predicate: impl Fn(&T) -> bool) {
    let doomed: Vec<T> = collection.iter().filter(|x| predicate(x)).cloned().collect();
    remove_all(collection, &doomed);
}

/// `SubArray`: copy `length` items starting at `index`.
pub fn sub_array<T: Clone>(data: &[T], index: usize, length: usize) -> Vec<T> {
    data[index..index + length].to_vec()
}

/// `Contains(string, StringComparison)`.
pub fn contains_with_comparison(data: &[String], value: &str, options: Comparison) -> bool {
    data.iter().any(|x| {
        crate::extensions::string_ext::contains_with(x, value, options)
            && x.chars().count() == value.chars().count()
    })
}

/// Rotate left so `start_index` becomes index 0.
pub fn rotate<T: Clone>(targets: &[T], start_index: usize) -> Vec<T> {
    let n = targets.len();
    if n == 0 {
        return Vec::new();
    }
    let s = start_index % n;
    let mut out = targets[s..].to_vec();
    out.extend_from_slice(&targets[..s]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_ops() {
        let mut v = vec![1, 2, 3];
        move_up(&mut v, 0);
        assert_eq!(v, vec![2, 1, 3]);
        move_up(&mut v, 2); // already last
        assert_eq!(v, vec![2, 1, 3]);
        move_down(&mut v, 1);
        assert_eq!(v, vec![1, 2, 3]);
        move_down(&mut v, 0);
        assert_eq!(v, vec![1, 2, 3]);
    }

    #[test]
    fn counts() {
        assert!(count_equals(vec![1, 2, 3], 3));
        assert!(!count_equals(vec![1, 2, 3], 2));
        assert!(!count_equals(vec![1, 2, 3], 4));
        assert!(count_equals(Vec::<i32>::new(), 0));
    }

    #[test]
    fn recursive_select() {
        // tree: 1 -> [2 -> [4], 3]
        let v = select_many_recursively(vec![1], |x| match x {
            1 => vec![2, 3],
            2 => vec![4],
            _ => vec![],
        });
        assert_eq!(v, vec![1, 2, 4, 3]);
    }

    #[test]
    fn distinct_and_remove() {
        let v = distinct_by(vec![1, 2, 2, 3, 1], |a, b| a == b);
        assert_eq!(v, vec![1, 2, 3]);
        let mut v = vec![1, 2, 3, 4];
        remove_all(&mut v, &[2, 4]);
        assert_eq!(v, vec![1, 3]);
        remove_all_where(&mut v, |x| *x == 1);
        assert_eq!(v, vec![3]);
    }

    #[test]
    fn positions_and_rotate() {
        assert_eq!(get_position_of_element(&[1, 2, 3], &2), 1);
        assert_eq!(get_position_of_element(&[1, 2, 3], &9), -1);
        assert_eq!(rotate(&[1, 2, 3, 4], 2), vec![3, 4, 1, 2]);
        assert_eq!(rotate(&[1, 2, 3, 4], 0), vec![1, 2, 3, 4]);
        assert_eq!(rotate(&[1, 2], 5), vec![2, 1]);
        assert!(get_random_element::<i32>(&[]).is_none());
    }

    #[test]
    fn subarrays() {
        assert_eq!(sub_array(&[1, 2, 3, 4], 1, 2), vec![2, 3]);
        assert_eq!(to_enumerable(9).collect::<Vec<_>>(), vec![9]);
    }
}
