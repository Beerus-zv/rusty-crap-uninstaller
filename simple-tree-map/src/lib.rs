//! Port of SimpleTreeMap treemap math

pub mod element;
pub mod slice;
pub mod slice_maker;
pub mod slice_rectangle;
pub mod slice_result;

pub use element::{Color, Element};
pub use slice::Slice;
pub use slice_maker::{
    get_elements_for_slice, get_rectangles, get_rectangles_for_rectangle, get_rectangles_for_slice,
    get_slice,
};
pub use slice_rectangle::{Point, Rectangle, SliceRectangle};
pub use slice_result::SliceResult;
