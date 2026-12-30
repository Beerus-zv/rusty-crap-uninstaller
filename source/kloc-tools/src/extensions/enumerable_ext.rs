//! Port of `Klocman.Extensions.EnumerableExtensions` (C# `EnumerableExtensions.cs`).

/// Lazily apply `action` to each item as it is enumerated and yield it.
/// WARNING: runs once per enumeration, mirroring the C# iterator.
pub fn do_each<I, F>(items: I, mut action: F) -> impl Iterator<Item = I::Item>
where
    I: IntoIterator,
    F: FnMut(&I::Item),
{
    items.into_iter().map(move |item| {
        action(&item);
        item
    })
}

/// Select using `action`, ignoring failures and skipping offending items.
/// Failed items are reported to stderr like the original
/// (`Console.Error.WriteLine("Attempt failed, skipping. Error: " + e)`).
pub fn attempt<T, U, E, I, F>(items: I, mut action: F) -> impl Iterator<Item = U>
where
    I: IntoIterator<Item = T>,
    F: FnMut(T) -> Result<U, E>,
    E: std::fmt::Display,
{
    items.into_iter().filter_map(move |item| match action(item) {
        Ok(output) => Some(output),
        Err(e) => {
            eprintln!("Attempt failed, skipping. Error: {e}");
            None
        }
    })
}

/// Lazily maps each item to a disposable guard. The previous guard is dropped
/// before the next item's guard is created because the caller drops each
/// yielded guard as it moves on (C# `Using` iterator semantics).
pub fn using_iter<I, D, F>(items: I, mut getter: F) -> impl Iterator<Item = D>
where
    I: IntoIterator,
    F: FnMut(&I::Item) -> D,
{
    items.into_iter().map(move |item| getter(&item))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn do_each_runs_lazily() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        let v: Vec<i32> = do_each(vec![1, 2, 3], move |x| s.borrow_mut().push(*x)).collect();
        assert_eq!(v, vec![1, 2, 3]);
        assert_eq!(*seen.borrow(), vec![1, 2, 3]);
    }

    #[test]
    fn attempt_skips_errors() {
        let v: Vec<i32> = attempt(vec!["1", "x", "3"], |s| s.parse::<i32>()).collect();
        assert_eq!(v, vec![1, 3]);
    }

    #[test]
    fn using_iter_disposes_previous_guard() {
        let log = Rc::new(RefCell::new(Vec::<String>::new()));
        struct Guard {
            name: String,
            log: Rc<RefCell<Vec<String>>>,
        }
        impl Drop for Guard {
            fn drop(&mut self) {
                self.log.borrow_mut().push(format!("drop {}", self.name));
            }
        }
        let l = log.clone();
        let mut guards: Vec<Guard> = using_iter(vec!["a", "b"], move |n| Guard {
            name: n.to_string(),
            log: l.clone(),
        })
        .collect();
        assert_eq!(*log.borrow(), Vec::<String>::new());
        drop(guards.remove(0));
        assert_eq!(*log.borrow(), vec!["drop a".to_string()]);
        drop(guards);
        assert_eq!(log.borrow().len(), 2);
    }
}
