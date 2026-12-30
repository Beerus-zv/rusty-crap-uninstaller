//! Port of `Klocman.Limited<T>` (C# `Limited.cs`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limited<T: Copy + PartialOrd> {
    value: T,
    minimum: T,
    maximum: T,
    pub throw_out_of_range: bool,
}

impl<T: Copy + PartialOrd> Limited<T> {
    fn get_limited_value(value: T, min: T, max: T, throw: bool) -> Result<T, String> {
        if value > max {
            if throw {
                return Err(
                    "New value must be equal to or in between the minimum and maximum values"
                        .to_string(),
                );
            }
            return Ok(max);
        }
        if value < min {
            if throw {
                return Err(
                    "New value must be equal to or in between the minimum and maximum values"
                        .to_string(),
                );
            }
            return Ok(min);
        }
        Ok(value)
    }

    /// Full constructor `Limited(value, min, max, throwOutOfRange)`.
    pub fn new(value: T, min: T, max: T, throw_out_of_range: bool) -> Result<Self, String> {
        if min > max {
            return Err("Minimum value must be lower than or equal to the maximum value".to_string());
        }
        let v = Self::get_limited_value(value, min, max, throw_out_of_range)?;
        Ok(Self {
            value: v,
            minimum: min,
            maximum: max,
            throw_out_of_range,
        })
    }

    /// `Limited(T value, T min, T max)` — truncates out-of-range silently.
    pub fn new_truncating(value: T, min: T, max: T) -> Result<Self, String> {
        Self::new(value, min, max, false)
    }

    /// `Limited(T max)` with `default(T)` as minimum and initial value.
    pub fn with_max(max: T) -> Result<Self, String>
    where
        T: Default,
    {
        Self::new(T::default(), T::default(), max, false)
    }

    pub fn value(&self) -> T {
        self.value
    }

    pub fn set_value(&mut self, value: T) -> Result<(), String> {
        self.value = Self::get_limited_value(value, self.minimum, self.maximum, self.throw_out_of_range)?;
        Ok(())
    }

    pub fn minimum(&self) -> T {
        self.minimum
    }

    pub fn set_minimum(&mut self, value: T) -> Result<(), String> {
        if value > self.maximum {
            return Err("Minimum value must be lower than or equal to the maximum value".to_string());
        }
        self.minimum = value;
        if value > self.value {
            self.value = value;
        }
        Ok(())
    }

    pub fn maximum(&self) -> T {
        self.maximum
    }

    pub fn set_maximum(&mut self, value: T) -> Result<(), String> {
        if value < self.minimum {
            return Err("Minimum value must be lower than or equal to the maximum value".to_string());
        }
        self.maximum = value;
        if value < self.value {
            self.value = value;
        }
        Ok(())
    }

    pub fn compare_to(&self, other: T) -> std::cmp::Ordering {
        if self.value > other {
            std::cmp::Ordering::Greater
        } else if self.value < other {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    }

    pub fn equals_value(&self, other: T) -> bool {
        self.value == other
    }
}

impl<T: Copy + PartialOrd + Default> Default for Limited<T> {
    fn default() -> Self {
        let d = T::default();
        Self {
            value: d,
            minimum: d,
            maximum: d,
            throw_out_of_range: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_by_default() {
        let mut l = Limited::new(15i32, 0, 10, false).unwrap();
        assert_eq!(l.value(), 10);
        l.set_value(-5).unwrap();
        assert_eq!(l.value(), 0);
        assert_eq!(Limited::new_truncating(7i32, 3, 9).unwrap().value(), 7);
        assert_eq!(Limited::with_max(5i32).unwrap().value(), 0);
    }

    #[test]
    fn throws_when_asked() {
        let mut l = Limited::new(5i32, 0, 10, true).unwrap();
        assert!(l.set_value(11).is_err());
        assert_eq!(l.value(), 5);
        assert!(Limited::new(11i32, 0, 10, true).is_err());
        assert!(Limited::new(1i32, 5, 0, false).is_err());
    }

    #[test]
    fn bounds_clamp() {
        let mut l = Limited::new(5i32, 0, 10, false).unwrap();
        l.set_minimum(7).unwrap();
        assert_eq!(l.value(), 7);
        assert_eq!(l.minimum(), 7);
        assert!(l.set_minimum(11).is_err());
        assert!(l.set_maximum(6).is_err());
        l.set_minimum(2).unwrap();
        l.set_maximum(6).unwrap();
        assert_eq!(l.value(), 6);
        assert_eq!(l.maximum(), 6);
        assert!(l.set_maximum(-1).is_err());
    }
}
