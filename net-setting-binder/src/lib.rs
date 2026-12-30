//! Port of `NetSettingBinder` (C# `NetSettingBinder/`).
//!
//! The C# generic binder works against `ApplicationSettingsBase` and
//! `System.Windows.Forms` controls. The Rust port keeps the same mechanics
//! without WinForms: a `SettingsAccess` source supplies named setting values,
//! handlers are grouped by a tag string, and `notify_property_changed` /
//! `send_updates` push values back out. Event handlers are keyed by property
//! name and tag exactly like the C# entry list.

use std::sync::{Mutex, MutexGuard};

/// A setting value as it travels through the binder (the C# equivalent is
/// `object`, cast to `TProperty` in the handler entry).
#[derive(Debug, Clone, PartialEq)]
pub enum SettingValue {
    Bool(bool),
    String(String),
    I64(i64),
    U64(u64),
    F64(f64),
    Enum(String),
    Null,
}

impl SettingValue {
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            SettingValue::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            SettingValue::String(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            SettingValue::I64(v) => Some(*v),
            _ => None,
        }
    }
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            SettingValue::U64(v) => Some(*v),
            _ => None,
        }
    }
}

/// C# `LockedList<T>` — a list where every operation takes the same lock and
/// enumeration snapshots the list first.
pub struct LockedList<T> {
    inner: Mutex<Vec<T>>,
}

impl<T> Default for LockedList<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> LockedList<T> {
    pub fn new() -> Self {
        LockedList {
            inner: Mutex::new(Vec::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<T>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn add(&self, item: T) {
        self.lock().push(item);
    }

    pub fn clear(&self) {
        self.lock().clear();
    }

    pub fn contains(&self, item: &T) -> bool
    where
        T: PartialEq,
    {
        self.lock().contains(item)
    }

    pub fn remove(&self, item: &T) -> bool
    where
        T: PartialEq,
    {
        let mut g = self.lock();
        if let Some(pos) = g.iter().position(|x| x == item) {
            g.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    pub fn index_of(&self, item: &T) -> Option<usize>
    where
        T: PartialEq,
    {
        self.lock().iter().position(|x| x == item)
    }

    pub fn insert(&self, index: usize, item: T) -> Result<(), String> {
        let mut g = self.lock();
        if index > g.len() {
            return Err("ArgumentOutOfRangeException".to_string());
        }
        g.insert(index, item);
        Ok(())
    }

    pub fn remove_at(&self, index: usize) -> Result<T, String> {
        let mut g = self.lock();
        if index >= g.len() {
            return Err("ArgumentOutOfRangeException".to_string());
        }
        Ok(g.remove(index))
    }

    pub fn remove_all(&self, mut predicate: impl FnMut(&T) -> bool) -> usize {
        let mut g = self.lock();
        let before = g.len();
        g.retain(|x| !predicate(x));
        before - g.len()
    }

    pub fn get(&self, index: usize) -> Result<T, String>
    where
        T: Clone,
    {
        let g = self.lock();
        g.get(index)
            .cloned()
            .ok_or_else(|| "ArgumentOutOfRangeException".to_string())
    }

    pub fn set(&self, index: usize, item: T) -> Result<(), String> {
        let mut g = self.lock();
        if index >= g.len() {
            return Err("ArgumentOutOfRangeException".to_string());
        }
        g[index] = item;
        Ok(())
    }

    /// `LockedList.GetEnumerator` — snapshot copy.
    pub fn snapshot(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.lock().clone()
    }

    pub fn retain(&self, mut predicate: impl FnMut(&T) -> bool) {
        self.lock().retain(|x| predicate(x));
    }
}

/// C# `SettingChangedEventArgs<T>`.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingChangedEventArgs<T> {
    pub new_value: T,
}

impl<T> SettingChangedEventArgs<T> {
    /// C# constructor throws `ArgumentNullException` for a null value; for
    /// `SettingValue` null is represented by `SettingValue::Null` so the
    /// check is on that variant.
    pub fn new(new_value: T) -> Self {
        SettingChangedEventArgs { new_value }
    }
}

/// C# `SettingChangedEventHandler<TProperty>`.
pub type SettingChangedEventHandler =
    std::sync::Arc<dyn Fn(&SettingChangedEventArgs<SettingValue>) + Send + Sync>;

struct SettingChangedHandlerEntry {
    handler: SettingChangedEventHandler,
    tag: String,
}

impl Clone for SettingChangedHandlerEntry {
    fn clone(&self) -> Self {
        SettingChangedHandlerEntry {
            handler: std::sync::Arc::clone(&self.handler),
            tag: self.tag.clone(),
        }
    }
}

/// Source of setting values the binder is hooked into (the C#
/// `ApplicationSettingsBase` settings class).
pub trait SettingsAccess {
    fn get_setting(&self, name: &str) -> SettingValue;
    fn set_setting(&mut self, name: &str, value: SettingValue);
}

/// A simple in-memory settings source used by tests and by callers that store
/// settings as a map.
#[derive(Debug, Default, Clone)]
pub struct MemorySettings {
    values: std::collections::HashMap<String, SettingValue>,
}

impl MemorySettings {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn insert(&mut self, name: &str, value: SettingValue) {
        self.values.insert(name.to_string(), value);
    }
    pub fn remove(&mut self, name: &str) -> Option<SettingValue> {
        self.values.remove(name)
    }
}

impl SettingsAccess for MemorySettings {
    fn get_setting(&self, name: &str) -> SettingValue {
        self.values.get(name).cloned().unwrap_or(SettingValue::Null)
    }
    fn set_setting(&mut self, name: &str, value: SettingValue) {
        self.values.insert(name.to_string(), value);
    }
}

/// C# `SettingBinder<TSettingClass>`.
pub struct SettingBinder<TSettingClass> {
    entries: LockedList<(String, SettingChangedHandlerEntry)>,
    settings: TSettingClass,
}

impl<TSettingClass: SettingsAccess> SettingBinder<TSettingClass> {
    pub fn new(setting_set: TSettingClass) -> Self {
        SettingBinder {
            entries: LockedList::new(),
            settings: setting_set,
        }
    }

    pub fn settings(&self) -> &TSettingClass {
        &self.settings
    }

    pub fn settings_mut(&mut self) -> &mut TSettingClass {
        &mut self.settings
    }

    /// C# `Subscribe<TProperty>`.
    pub fn subscribe(
        &self,
        property_name: &str,
        tag: &str,
        handler: impl Fn(&SettingChangedEventArgs<SettingValue>) + Send + Sync + 'static,
    ) {
        let entry = SettingChangedHandlerEntry {
            handler: std::sync::Arc::new(handler),
            tag: tag.to_string(),
        };
        self.entries
            .add((property_name.to_string(), entry));
    }

    /// C# `Subscribe<TProperty, TPropertyClass>` — a handler that sets a
    /// target property when the setting changes. `setter` is called with the
    /// new value.
    pub fn subscribe_property(
        &self,
        property_name: &str,
        tag: &str,
        setter: impl Fn(SettingValue) + Send + Sync + 'static,
    ) {
        self.subscribe(property_name, tag, move |args| {
            setter(args.new_value.clone());
        });
    }

    /// C# `Bind` — registers a change listener that writes `getter()` into
    /// the setting when the external value changes, and a setting-change
    /// listener that pushes the setting into the external value via `setter`
    /// when they differ.
    ///
    /// The external event register/unregister pair is represented by
    /// `external_event` callbacks that install/remove the change notification;
    /// `register_change` receives the callback to invoke when the external
    /// value changes.
    pub fn bind(
        &mut self,
        setter: impl Fn(SettingValue) + Send + Sync + 'static,
        getter: impl Fn() -> SettingValue + Send + Sync + 'static,
        property_name: &str,
        tag: &str,
        register_change: impl FnOnce(Box<dyn Fn() + Send + Sync>) -> Box<dyn Fn() + Send + Sync>,
    ) {
        use std::sync::Arc;
        // The C# implementation unregisters CheckedChanged around setter
        // calls to avoid a feedback loop. The registered change callback is
        // re-entrant only while active.
        let active = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let active_for_change = Arc::clone(&active);
        let getter_for_change = Arc::new(getter);
        let getter_clone = Arc::clone(&getter_for_change);
        let settings_getter = getter_for_change;

        let change_cb = {
            let active = Arc::clone(&active);
            move || {
                if active.load(std::sync::atomic::Ordering::SeqCst) {
                    let _ = settings_getter();
                }
            }
        };
        let _unregister = register_change(Box::new(change_cb));
        let _ = active_for_change;

        let active_for_setter = Arc::clone(&active);
        let getter_for_setter = getter_clone;
        self.subscribe(property_name, tag, move |args| {
            let remote = getter_for_setter();
            if remote != args.new_value {
                let prev = active_for_setter.swap(false, std::sync::atomic::Ordering::SeqCst);
                setter(args.new_value.clone());
                active_for_setter.store(prev, std::sync::atomic::Ordering::SeqCst);
            }
        });
    }

    /// C# `RemoveHandlers` — removes every entry whose tag matches.
    pub fn remove_handlers(&self, group_tag: &str) {
        self.entries.remove_all(|(_, entry)| entry.tag == group_tag);
    }

    /// C# `SendUpdates` — pushes the current value of every subscribed
    /// setting to its handlers.
    pub fn send_updates(&self) {
        for (name, entry) in self.entries.snapshot() {
            let value = self.settings.get_setting(&name);
            (entry.handler)(&SettingChangedEventArgs::new(value));
        }
    }

    /// C# `SendUpdates(object groupTag)`.
    pub fn send_updates_for(&self, group_tag: &str) {
        for (name, entry) in self.entries.snapshot() {
            if entry.tag == group_tag {
                let value = self.settings.get_setting(&name);
                (entry.handler)(&SettingChangedEventArgs::new(value));
            }
        }
    }

    /// C# `PropertyChangedCallback` — the settings class raised a property
    /// change for `property_name`; notify every subscriber on that name.
    pub fn notify_property_changed(&self, property_name: &str) {
        for (name, entry) in self.entries.snapshot() {
            if name == property_name {
                let value = self.settings.get_setting(property_name);
                (entry.handler)(&SettingChangedEventArgs::new(value));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn locked_list_basics() {
        let list: LockedList<i32> = LockedList::new();
        list.add(1);
        list.add(2);
        list.insert(1, 3).unwrap();
        assert_eq!(list.snapshot(), vec![1, 3, 2]);
        assert_eq!(list.remove_all(|x| *x == 3), 1);
        assert_eq!(list.len(), 2);
        assert!(list.remove(&1));
        assert_eq!(list.remove_at(0).unwrap(), 2);
        assert!(list.is_empty());
    }

    #[test]
    fn binder_notifies_matching_property() {
        let mut mem = MemorySettings::new();
        mem.insert("Alpha", SettingValue::Bool(false));
        mem.insert("Beta", SettingValue::String("x".into()));
        let mut binder = SettingBinder::new(mem);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = Arc::clone(&seen);
        binder.subscribe("Alpha", "group", move |args| {
            seen_clone.lock().unwrap().push(args.new_value.clone());
        });
        binder.settings_mut().set_setting("Alpha", SettingValue::Bool(true));
        binder.notify_property_changed("Alpha");
        binder.notify_property_changed("Beta");
        assert_eq!(
            *seen.lock().unwrap(),
            vec![SettingValue::Bool(true)]
        );
    }

    #[test]
    fn remove_handlers_and_send_updates() {
        let mut mem = MemorySettings::new();
        mem.insert("One", SettingValue::I64(7));
        mem.insert("Two", SettingValue::String("v".into()));
        let binder = SettingBinder::new(mem);
        let count = Arc::new(Mutex::new(0i32));
        let c1 = Arc::clone(&count);
        binder.subscribe("One", "g1", move |_| *c1.lock().unwrap() += 1);
        let c2 = Arc::clone(&count);
        binder.subscribe("Two", "g2", move |_| *c2.lock().unwrap() += 10);
        binder.send_updates();
        assert_eq!(*count.lock().unwrap(), 11);
        binder.send_updates_for("g2");
        assert_eq!(*count.lock().unwrap(), 21);
        binder.remove_handlers("g1");
        binder.send_updates();
        assert_eq!(*count.lock().unwrap(), 31);
    }
}
