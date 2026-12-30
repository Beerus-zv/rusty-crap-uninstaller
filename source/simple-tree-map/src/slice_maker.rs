//! Port of `SimpleTreeMap.SliceMaker` (`SliceMaker.cs`).
//!
//! Based on https://pascallaurin42.blogspot.com/2013/12/implementing-treemap-in-c.html

use std::rc::Rc;

use crate::element::Element;
use crate::slice::Slice;
use crate::slice_rectangle::SliceRectangle;
use crate::slice_result::SliceResult;

/// Partitions elements into the part that fits in `slice_width` and the rest,
/// mirroring `GetElementsForSlice`. The `current > slice_width` comparison and
/// floating-point accumulation are kept exactly as in the C# source.
pub fn get_elements_for_slice<T: Clone>(
    elements: &[Element<T>],
    slice_width: f64,
) -> SliceResult<T> {
    let mut elements_in_slice = Vec::new();
    let mut remaining_elements = Vec::new();
    let mut current: f64 = 0.0;
    let total: f64 = elements.iter().map(|element| element.value).sum();

    for element in elements {
        if current > slice_width {
            remaining_elements.push(element.clone());
        } else {
            elements_in_slice.push(element.clone());
            current += element.value / total;
        }
    }

    SliceResult {
        elements: elements_in_slice,
        elements_size: current,
        remaining_elements,
    }
}

/// Lays out a slice inside `width` by `height`, clamping each rectangle to the
/// original area. A null slice yields an empty result.
pub fn get_rectangles<T>(
    slice: Option<&Rc<Slice<T>>>,
    width: i32,
    height: i32,
) -> Vec<SliceRectangle<T>> {
    let mut result = Vec::new();
    let Some(slice) = slice else {
        return result;
    };

    let area = SliceRectangle {
        slice: Some(Rc::clone(slice)),
        width,
        height,
        ..SliceRectangle::default()
    };

    // Handle single-item lists
    if slice.sub_slices.is_none() && slice.elements.len() == 1 {
        result.push(SliceRectangle {
            x: 0,
            y: 0,
            height,
            width,
            slice: Some(Rc::clone(slice)),
            ..SliceRectangle::default()
        });
        return result;
    }

    for mut rect in get_rectangles_for_rectangle(&area) {
        // Make sure no rectangle goes outside the original area.
        if rect.x.wrapping_add(rect.width) > area.width {
            rect.width = area.width.wrapping_sub(rect.x);
        }
        if rect.y.wrapping_add(rect.height) > area.height {
            rect.height = area.height.wrapping_sub(rect.y);
        }
        result.push(rect);
    }

    result
}

/// Convenience wrapper around `get_rectangles` for a non-null slice.
pub fn get_rectangles_for_slice<T>(
    slice: &Rc<Slice<T>>,
    width: i32,
    height: i32,
) -> Vec<SliceRectangle<T>> {
    get_rectangles(Some(slice), width, height)
}

/// Recursive layout over an existing rectangle. This is the
/// `GetRectangles(SliceRectangle<T>)` overload of the C# class.
pub fn get_rectangles_for_rectangle<T>(
    slice_rectangle: &SliceRectangle<T>,
) -> Vec<SliceRectangle<T>> {
    let mut result = Vec::new();
    let is_horizontal_split = slice_rectangle.width >= slice_rectangle.height;
    let mut current_pos: i32 = 0;

    let Some(slice) = slice_rectangle.slice.as_ref() else {
        return result;
    };
    let Some(sub_slices) = slice.sub_slices.as_ref() else {
        return result;
    };

    for sub_slice in sub_slices {
        // C# would dereference a null sub-slice and throw NullReferenceException;
        // Rust represents that entry as None and skips it.
        let Some(sub_slice) = sub_slice else {
            continue;
        };

        let mut sub_rect = SliceRectangle {
            slice: Some(Rc::clone(sub_slice)),
            ..SliceRectangle::default()
        };
        let rect_size: i32;

        if is_horizontal_split {
            rect_size = ((slice_rectangle.width as f64) * sub_slice.size).round_ties_even()
                as i32;
            sub_rect.x = slice_rectangle.x.wrapping_add(current_pos);
            sub_rect.y = slice_rectangle.y;
            sub_rect.width = rect_size;
            sub_rect.height = slice_rectangle.height;
        } else {
            rect_size = ((slice_rectangle.height as f64) * sub_slice.size).round_ties_even()
                as i32;
            sub_rect.x = slice_rectangle.x;
            sub_rect.y = slice_rectangle.y.wrapping_add(current_pos);
            sub_rect.width = slice_rectangle.width;
            sub_rect.height = rect_size;
        }

        current_pos = current_pos.wrapping_add(rect_size);

        if sub_slice.elements.len() > 1 {
            result.extend(get_rectangles_for_rectangle(&sub_rect));
        } else if sub_slice.elements.len() == 1 {
            result.push(sub_rect);
        }
    }

    result
}

/// Builds the recursive slice tree for `elements`. Returns `None` for an empty
/// input, exactly like the C# method returning null.
pub fn get_slice<T: Clone>(
    elements: &[Element<T>],
    total_size: f64,
    slice_width: f64,
) -> Option<Rc<Slice<T>>> {
    if elements.is_empty() {
        return None;
    }
    if elements.len() == 1 {
        return Some(Rc::new(Slice {
            elements: elements.to_vec(),
            size: total_size,
            sub_slices: None,
        }));
    }

    let mut slice_result = get_elements_for_slice(elements, slice_width);

    // A last element larger than 1 - slice_width keeps `current` under the
    // cutoff until every element has been consumed, so the C# original would
    // recurse forever on the unchanged element list. Peel the last element
    // off into the remaining half instead (the dominant element gets its own
    // sub-slice; the rest still partition normally).
    if slice_result.remaining_elements.is_empty() {
        let last = slice_result.elements.pop().expect("elements is non-empty");
        let total: f64 = elements.iter().map(|element| element.value).sum();
        let last_size = if total > 0.0 { last.value / total } else { 0.0 };
        slice_result.elements_size = (slice_result.elements_size - last_size).clamp(0.0, 1.0);
        slice_result.remaining_elements.push(last);
    }

    let first = get_slice(
        &slice_result.elements,
        slice_result.elements_size,
        slice_width,
    );
    let second = get_slice(
        &slice_result.remaining_elements,
        1.0 - slice_result.elements_size,
        slice_width,
    );

    Some(Rc::new(Slice {
        elements: elements.to_vec(),
        size: total_size,
        sub_slices: Some(vec![first, second]),
    }))
}
