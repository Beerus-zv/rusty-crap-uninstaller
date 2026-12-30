//! Port of `SimpleTreeMap.Element<T>` (`Element.cs`).

/// RGBA color replacing `System.Drawing.Color` without a drawing dependency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

impl From<[u8; 4]> for Color {
    fn from(value: [u8; 4]) -> Self {
        let [r, g, b, a] = value;
        Self { r, g, b, a }
    }
}

impl From<Color> for [u8; 4] {
    fn from(value: Color) -> Self {
        [value.r, value.g, value.b, value.a]
    }
}

/// A treemap element. Property names mirror the C# class.
#[derive(Debug, Clone, PartialEq)]
pub struct Element<T> {
    pub object: T,
    pub value: f64,
    pub color: Color,
    pub text: Option<String>,
}

impl<T> Element<T> {
    pub fn new(object: T, value: f64, color: Color, text: Option<String>) -> Self {
        Self {
            object,
            value,
            color,
            text,
        }
    }
}
