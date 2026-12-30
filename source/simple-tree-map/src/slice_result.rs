//! Port of `SimpleTreeMap.SliceResult<T>` (`SliceResult.cs`).

use crate::element::Element;

#[derive(Debug, Clone, PartialEq)]
pub struct SliceResult<T> {
    pub elements: Vec<Element<T>>,
    pub elements_size: f64,
    pub remaining_elements: Vec<Element<T>>,
}
