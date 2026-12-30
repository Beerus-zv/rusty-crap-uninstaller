//! Port of `SimpleTreeMap.SliceRectangle<T>` (`SliceRectangle.cs`).

use std::rc::Rc;

use crate::slice::Slice;

/// Replacement for `System.Drawing.Point`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// Replacement for `System.Drawing.Rectangle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Rectangle {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rectangle {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SliceRectangle<T> {
    pub height: i32,
    pub slice: Option<Rc<Slice<T>>>,
    pub width: i32,
    pub x: i32,
    pub y: i32,
    pub paint_rect: Rectangle,
}

impl<T> Default for SliceRectangle<T> {
    fn default() -> Self {
        Self {
            height: 0,
            slice: None,
            width: 0,
            x: 0,
            y: 0,
            paint_rect: Rectangle::default(),
        }
    }
}

impl<T> SliceRectangle<T> {
    pub fn contains(&self, p: Point) -> bool {
        // C# runs unchecked int arithmetic here, so the bounds wrap on overflow.
        p.x >= self.x
            && p.x <= self.x.wrapping_add(self.width)
            && p.y >= self.y
            && p.y <= self.y.wrapping_add(self.height)
    }
}
