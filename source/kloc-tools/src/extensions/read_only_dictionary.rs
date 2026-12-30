//! Port of `Klocman.Extensions.ReadOnlyDictionaryWrapper`
//! (C# `ReadOnlyDictionaryWrapper.cs`).

use std::collections::HashMap;
use std::fmt;

/// Read-only error thrown by mutating the wrapper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidOperationError;

impl fmt::Display for InvalidOperationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Collection is read-only")
    }
}

impl std::error::Error for InvalidOperationError {}

/// Read-only view over a dictionary. Mutation methods fail like the C#
/// wrapper's `InvalidOperationException`.
pub struct ReadOnlyDictionaryWrapper<K, V> {
    base: HashMap<K, V>,
}

impl<K: Eq + std::hash::Hash, V> ReadOnlyDictionaryWrapper<K, V> {
    pub fn new(base: HashMap<K, V>) -> Self {
        Self { base }
    }

    pub fn len(&self) -> usize {
        self.base.len()
    }

    pub fn is_empty(&self) -> bool {
        self.base.is_empty()
    }

    pub fn contains_key(&self, key: &K) -> bool {
        self.base.contains_key(key)
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        self.base.get(key)
    }

    pub fn get_cloned(&self, key: &K) -> Result<V, InvalidOperationError>
    where
        V: Clone,
    {
        self.base.get(key).cloned().ok_or(InvalidOperationError)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.base.iter()
    }

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.base.keys()
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.base.values()
    }

    /// Explicitly mutating methods that throw in the original.
    pub fn add(&mut self, _key: K, _value: V) -> Result<(), InvalidOperationError> {
        Err(InvalidOperationError)
    }

    pub fn clear(&mut self) -> Result<(), InvalidOperationError> {
        Err(InvalidOperationError)
    }

    pub fn remove(&mut self, _key: &K) -> Result<(), InvalidOperationError> {
        Err(InvalidOperationError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_through_and_mutation_rejected() {
        let mut base = HashMap::new();
        base.insert(1, "a");
        let mut ro = ReadOnlyDictionaryWrapper::new(base);
        assert_eq!(ro.len(), 1);
        assert!(ro.contains_key(&1));
        assert_eq!(ro.get(&1), Some(&"a"));
        assert_eq!(ro.get(&2), None);
        assert_eq!(ro.add(2, "b"), Err(InvalidOperationError));
        assert_eq!(ro.clear(), Err(InvalidOperationError));
        assert_eq!(ro.remove(&1), Err(InvalidOperationError));
        assert_eq!(ro.len(), 1);
    }
}
