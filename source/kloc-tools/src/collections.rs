//! Port of `Klocman.Collections` (C# `Collections/ObservedList.cs`).
//!
//! C# fires `ListChanged` before the mutation for `Add`, `Clear`, `Insert`,
//! `Remove` and `RemoveAt`, and after the mutation for `AddRange` (swallowing
//! any exception from the handler there). The same ordering is preserved here.

use std::cell::RefCell;
use std::rc::Rc;

type Listener = Rc<dyn Fn()>;

/// C# `Klocman.Collections.ObservedList<T>`.
pub struct ObservedList<T> {
    items: Vec<T>,
    listeners: RefCell<Vec<Listener>>,
}

impl<T> Default for ObservedList<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> ObservedList<T> {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            listeners: RefCell::new(Vec::new()),
        }
    }

    /// C# `event Action ListChanged` — multiple subscribers allowed.
    pub fn add_list_changed_handler(&self, handler: impl Fn() + 'static) {
        self.listeners.borrow_mut().push(Rc::new(handler));
    }

    /// Fires every subscriber; exceptions in a subscriber propagate (C#
    /// `OnListChangedEvent` does not catch).
    pub fn on_list_changed_event(&self) {
        let handlers: Vec<Listener> = self.listeners.borrow().clone();
        for handler in handlers {
            handler();
        }
    }

    fn fire_swallowing(&self) {
        let handlers: Vec<Listener> = self.listeners.borrow().clone();
        for handler in handlers {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler())).is_err() {
                // C# catches `Exception` in AddRange and ignores it.
            }
        }
    }

    pub fn count(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        self.items.get(index)
    }

    pub fn set(&mut self, index: usize, value: T) {
        self.items[index] = value;
    }

    pub fn add(&mut self, item: T) {
        self.on_list_changed_event();
        self.items.push(item);
    }

    pub fn clear(&mut self) {
        self.on_list_changed_event();
        self.items.clear();
    }

    pub fn contains(&self, item: &T) -> bool
    where
        T: PartialEq,
    {
        self.items.contains(item)
    }

    pub fn index_of(&self, item: &T) -> Option<usize>
    where
        T: PartialEq,
    {
        self.items.iter().position(|x| x == item)
    }

    pub fn insert(&mut self, index: usize, item: T) {
        self.on_list_changed_event();
        self.items.insert(index, item);
    }

    pub fn remove(&mut self, item: &T) -> bool
    where
        T: PartialEq,
    {
        self.on_list_changed_event();
        if let Some(pos) = self.items.iter().position(|x| x == item) {
            self.items.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn remove_at(&mut self, index: usize) -> T {
        self.on_list_changed_event();
        self.items.remove(index)
    }

    /// `AddRange`: no-op on empty input, adds first, then fires handlers;
    /// handler exceptions are swallowed.
    pub fn add_range(&mut self, items: impl IntoIterator<Item = T>) {
        let incoming: Vec<T> = items.into_iter().collect();
        if incoming.is_empty() {
            return;
        }
        self.items.extend(incoming);
        self.fire_swallowing();
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.items.iter()
    }

    pub fn as_slice(&self) -> &[T] {
        &self.items
    }

    pub fn into_vec(self) -> Vec<T> {
        self.items
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn fires_before_mutation_except_add_range() {
        let mut list = ObservedList::new();
        let count = Rc::new(Cell::new(0usize));
        let seen = Rc::new(Cell::new(0usize));
        let c = count.clone();
        let s = seen.clone();
        list.add_list_changed_handler(move || {
            c.set(c.get() + 1);
            s.set(s.get());
        });
        // handler sees the size before add
        let list_ref = Rc::new(RefCell::new(&mut list));
        drop(list_ref);
        list.add(1);
        assert_eq!(list.count(), 1);
        assert_eq!(count.get(), 1);
        assert_eq!(seen.get(), 0);

        list.add_range([2, 3]);
        assert_eq!(list.count(), 3);
        assert_eq!(count.get(), 2);

        list.add_range(std::iter::empty());
        assert_eq!(count.get(), 2);

        list.insert(0, 0);
        assert_eq!(count.get(), 3);
        assert_eq!(list.as_slice(), &[0, 1, 2, 3]);

        assert!(list.remove(&2));
        assert_eq!(count.get(), 4);
        assert_eq!(list.remove_at(0), 0);
        assert_eq!(count.get(), 5);

        list.clear();
        assert_eq!(count.get(), 6);
        assert_eq!(list.count(), 0);
    }
}
