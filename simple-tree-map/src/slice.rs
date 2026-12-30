//! Port of `SimpleTreeMap.Slice<T>` (`Slice.cs`).

use std::rc::Rc;

use crate::element::Element;

/// A slice of elements. `sub_slices: None` represents C# `SubSlices == null`;
/// `Some` may contain `None` entries because `GetSlice` returns null for an
/// empty collection and C# stores that null directly in the sub-slice array.
#[derive(Debug, Clone, PartialEq)]
pub struct Slice<T> {
    pub elements: Vec<Element<T>>,
    pub size: f64,
    pub sub_slices: Option<Vec<Option<Rc<Slice<T>>>>>,
}

impl<T> Slice<T> {
    /// Joins element texts with `"\n"`. Like `string.Join`, null texts become
    /// empty strings.
    pub fn to_element_names(&self) -> String {
        self.elements
            .iter()
            .map(|element| element.text.as_deref().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n")
    }
}
