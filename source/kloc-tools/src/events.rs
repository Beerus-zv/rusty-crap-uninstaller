//! Port of `Klocman.Events` (C# `Events/CountingUpdateEventArgs.cs`,
//! `Events/PropertyChangedEventArgs.cs`).

/// C# `Klocman.Events.CountingUpdateEventArgs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountingUpdateEventArgs {
    pub finished: bool,
    pub is_valid: bool,
    pub maximum: i32,
    pub minimum: i32,
    pub tag: Option<String>,
    pub value: i32,
}

impl CountingUpdateEventArgs {
    /// C# constructor throws when either bound is negative.
    pub fn new(minimum: i32, maximum: i32, value: i32) -> Result<Self, &'static str> {
        if minimum < 0 || maximum < 0 {
            return Err("min and max values can't be negative");
        }
        Ok(Self {
            finished: value == maximum,
            is_valid: value >= minimum && value <= maximum,
            maximum,
            minimum,
            tag: None,
            value,
        })
    }

    /// `(100 * Value) / Maximum`; 0 when out of bounds. C# integer division
    /// throws on a zero maximum while valid, surfaced here as an error.
    pub fn get_percentage(&self) -> Result<i32, &'static str> {
        if self.is_valid {
            if self.maximum == 0 {
                return Err("attempted to divide by zero");
            }
            return Ok(self.value.wrapping_mul(100) / self.maximum);
        }
        Ok(0)
    }
}

/// C# `Klocman.Events.PropertyChangedEventArgs<T>` (extends the WinForms
/// `PropertyChangedEventArgs`, so it carries `property_name`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyChangedEventArgs<T> {
    pub new_value: T,
    pub property_name: String,
}

impl<T> PropertyChangedEventArgs<T> {
    pub fn new(new_value: T) -> Self {
        Self {
            new_value,
            property_name: String::new(),
        }
    }

    pub fn with_name(new_value: T, property_name: impl Into<String>) -> Self {
        Self {
            new_value,
            property_name: property_name.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counting_progress() {
        let e = CountingUpdateEventArgs::new(0, 10, 5).unwrap();
        assert!(!e.finished);
        assert!(e.is_valid);
        assert_eq!(e.get_percentage().unwrap(), 50);
        let last = CountingUpdateEventArgs::new(0, 10, 10).unwrap();
        assert!(last.finished);
        assert_eq!(last.get_percentage().unwrap(), 100);
        let bad = CountingUpdateEventArgs::new(0, 10, 11).unwrap();
        assert!(!bad.is_valid);
        assert_eq!(bad.get_percentage().unwrap(), 0);
        assert!(CountingUpdateEventArgs::new(-1, 10, 0).is_err());
        let zero = CountingUpdateEventArgs::new(0, 0, 0).unwrap();
        assert!(zero.get_percentage().is_err());
    }

    #[test]
    fn property_changed() {
        let e = PropertyChangedEventArgs::new(42u8);
        assert_eq!(e.property_name, "");
        assert_eq!(e.new_value, 42);
        let e = PropertyChangedEventArgs::with_name("x", "Name");
        assert_eq!(e.property_name, "Name");
    }
}
