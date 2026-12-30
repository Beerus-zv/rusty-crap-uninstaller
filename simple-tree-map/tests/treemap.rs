use std::rc::Rc;

use simple_tree_map::{
    Color, Element, Point, Rectangle, Slice, SliceRectangle, get_elements_for_slice, get_rectangles,
    get_rectangles_for_rectangle, get_rectangles_for_slice, get_slice,
};

fn element(object: i32, value: f64, text: &str) -> Element<i32> {
    Element::new(object, value, Color::new(255, 128, 0, 255), Some(text.to_owned()))
}

fn objects(elements: &[Element<i32>]) -> Vec<i32> {
    elements.iter().map(|element| element.object).collect()
}

fn tuples(rectangles: &[SliceRectangle<i32>]) -> Vec<(i32, i32, i32, i32)> {
    rectangles
        .iter()
        .map(|rect| (rect.x, rect.y, rect.width, rect.height))
        .collect()
}

fn single_slice(object: i32, text: &str, size: f64) -> Rc<Slice<i32>> {
    Rc::new(Slice {
        elements: vec![element(object, 1.0, text)],
        size,
        sub_slices: None,
    })
}

/// Root with two single-element sub-slices carrying explicit sizes.
fn two_sub_slice(first_size: f64, second_size: f64) -> Rc<Slice<i32>> {
    Rc::new(Slice {
        elements: vec![element(0, 1.0, "first"), element(1, 1.0, "second")],
        size: 1.0,
        sub_slices: Some(vec![
            Some(single_slice(0, "first", first_size)),
            Some(single_slice(1, "second", second_size)),
        ]),
    })
}

#[test]
fn slice_to_element_names_joins_newlines_and_handles_nulls() {
    let slice = Slice::<i32> {
        elements: vec![
            Element::new(1, 1.0, Color::default(), Some("alpha".to_owned())),
            Element::new(2, 1.0, Color::default(), None),
            Element::new(3, 1.0, Color::default(), Some("gamma".to_owned())),
        ],
        size: 3.0,
        sub_slices: None,
    };
    assert_eq!(slice.to_element_names(), "alpha\n\ngamma");

    let single = single_slice(0, "only", 1.0);
    assert_eq!(single.to_element_names(), "only");

    let empty = Slice::<i32> {
        elements: Vec::new(),
        size: 0.0,
        sub_slices: None,
    };
    assert_eq!(empty.to_element_names(), "");
}

#[test]
fn color_converts_to_and_from_rgba_bytes() {
    let color = Color::new(10, 20, 30, 40);
    assert_eq!(color.r, 10);
    assert_eq!(color.g, 20);
    assert_eq!(color.b, 30);
    assert_eq!(color.a, 40);
    assert_eq!(<[u8; 4]>::from(color), [10, 20, 30, 40]);
    assert_eq!(Color::from([1, 2, 3, 4]), Color::new(1, 2, 3, 4));
    assert_eq!(Color::default(), Color::new(0, 0, 0, 0));
}

#[test]
fn get_elements_for_slice_partitions_by_width() {
    let elements = vec![
        element(0, 1.0, "a"),
        element(1, 2.0, "b"),
        element(2, 3.0, "c"),
        element(3, 4.0, "d"),
    ];
    let result = get_elements_for_slice(&elements, 0.5);

    assert_eq!(objects(&result.elements), vec![0, 1, 2]);
    assert_eq!(objects(&result.remaining_elements), vec![3]);
    // 1/10 + 2/10 + 3/10 = 0.6 up to floating-point rounding.
    assert!((result.elements_size - 0.6).abs() < 1e-12);
}

#[test]
fn get_elements_for_slice_only_moves_on_when_strictly_greater() {
    // current reaches exactly 0.5 after the second element and is not > 0.5,
    // so the third element still joins the slice (C# uses `current > sliceWidth`).
    let elements = vec![
        element(0, 1.0, "a"),
        element(1, 1.0, "b"),
        element(2, 1.0, "c"),
        element(3, 1.0, "d"),
    ];
    let result = get_elements_for_slice(&elements, 0.5);
    assert_eq!(objects(&result.elements), vec![0, 1, 2]);
    assert_eq!(objects(&result.remaining_elements), vec![3]);
    assert!((result.elements_size - 0.75).abs() < 1e-12);

    // A slice wide enough for everything leaves nothing remaining.
    let all = get_elements_for_slice(&elements, 1.0);
    assert_eq!(objects(&all.elements), vec![0, 1, 2, 3]);
    assert!(all.remaining_elements.is_empty());
    assert!((all.elements_size - 1.0).abs() < 1e-12);
}

#[test]
fn get_slice_empty_returns_none() {
    let elements: Vec<Element<i32>> = Vec::new();
    assert!(get_slice(&elements, 1.0, 0.4).is_none());
}

#[test]
fn get_slice_single_element_has_no_sub_slices() {
    let elements = vec![element(0, 1.0, "only")];
    let slice = get_slice(&elements, 1.0, 0.4).unwrap();

    assert_eq!(objects(&slice.elements), vec![0]);
    assert_eq!(slice.size, 1.0);
    assert!(slice.sub_slices.is_none());
    assert_eq!(slice.to_element_names(), "only");
}

#[test]
fn get_slice_allocates_recursive_tree_for_equal_elements() {
    let elements = vec![
        element(0, 1.0, "e0"),
        element(1, 1.0, "e1"),
        element(2, 1.0, "e2"),
        element(3, 1.0, "e3"),
    ];
    // slice_width 0.4 makes the first pass stop after two elements (current
    // reaches 0.5 after the second), so the tree splits 4 -> 2 + 2 -> singles.
    let slice = get_slice(&elements, 1.0, 0.4).unwrap();

    assert_eq!(objects(&slice.elements), vec![0, 1, 2, 3]);
    assert_eq!(slice.size, 1.0);

    let sub_slices = slice.sub_slices.as_ref().expect("root has sub-slices");
    assert_eq!(sub_slices.len(), 2);

    let first = sub_slices[0].as_ref().unwrap();
    assert_eq!(objects(&first.elements), vec![0, 1]);
    assert_eq!(first.size, 0.5);
    let first_children = first.sub_slices.as_ref().unwrap();
    assert_eq!(first_children.len(), 2);
    let leaf0 = first_children[0].as_ref().unwrap();
    let leaf1 = first_children[1].as_ref().unwrap();
    assert_eq!(objects(&leaf0.elements), vec![0]);
    assert_eq!(leaf0.size, 0.5);
    assert!(leaf0.sub_slices.is_none());
    assert_eq!(leaf0.to_element_names(), "e0");
    assert_eq!(objects(&leaf1.elements), vec![1]);
    assert_eq!(leaf1.size, 0.5);
    assert!(leaf1.sub_slices.is_none());
    assert_eq!(leaf1.to_element_names(), "e1");
    assert_eq!(first.to_element_names(), "e0\ne1");

    let second = sub_slices[1].as_ref().unwrap();
    assert_eq!(objects(&second.elements), vec![2, 3]);
    assert_eq!(second.size, 0.5);
    let second_children = second.sub_slices.as_ref().unwrap();
    assert_eq!(objects(&second_children[0].as_ref().unwrap().elements), vec![2]);
    assert_eq!(objects(&second_children[1].as_ref().unwrap().elements), vec![3]);
    assert_eq!(second_children[0].as_ref().unwrap().size, 0.5);
    assert_eq!(second_children[1].as_ref().unwrap().size, 0.5);
    assert_eq!(second.to_element_names(), "e2\ne3");

    assert_eq!(slice.to_element_names(), "e0\ne1\ne2\ne3");
}

#[test]
fn get_slice_allocates_unequal_split() {
    let elements = vec![element(0, 3.0, "big"), element(1, 1.0, "small")];
    let slice = get_slice(&elements, 1.0, 0.4).unwrap();

    let sub_slices = slice.sub_slices.as_ref().unwrap();
    let first = sub_slices[0].as_ref().unwrap();
    let second = sub_slices[1].as_ref().unwrap();
    assert_eq!(objects(&first.elements), vec![0]);
    assert_eq!(first.size, 0.75);
    assert_eq!(objects(&second.elements), vec![1]);
    assert_eq!(second.size, 0.25);

    let rectangles = get_rectangles(Some(&slice), 100, 10);
    assert_eq!(tuples(&rectangles), vec![(0, 0, 75, 10), (75, 0, 25, 10)]);
}

#[test]
fn get_slice_terminates_when_dominant_element_is_last() {
    // The C# accumulation keeps every element in the slice when the last one
    // holds more than 1 - slice_width, recursing forever on the same list.
    let elements = vec![
        element(0, 1.0, "a"),
        element(1, 1.0, "b"),
        element(2, 100.0, "heavy"),
    ];
    let slice = get_slice(&elements, 1.0, 0.35).unwrap();
    let rectangles = get_rectangles(Some(&slice), 100, 50);
    let mut ids: Vec<i32> = rectangles.iter().map(|r| r.slice.as_ref().unwrap().elements[0].object).collect();
    ids.sort_unstable();
    assert_eq!(ids, vec![0, 1, 2]);
}

#[test]
fn get_rectangles_single_element_fills_area() {
    let slice = single_slice(0, "only", 1.0);
    let rectangles = get_rectangles(Some(&slice), 40, 25);

    assert_eq!(rectangles.len(), 1);
    let rect = &rectangles[0];
    assert_eq!((rect.x, rect.y, rect.width, rect.height), (0, 0, 40, 25));
    assert!(Rc::ptr_eq(rect.slice.as_ref().unwrap(), &slice));
    assert_eq!(rect.paint_rect, Rectangle::default());
}

#[test]
fn get_rectangles_none_slice_is_empty() {
    let rectangles: Vec<SliceRectangle<i32>> = get_rectangles(None, 100, 100);
    assert!(rectangles.is_empty());
}

#[test]
fn get_rectangles_horizontal_split_lays_out_quadrants() {
    let elements = vec![
        element(0, 1.0, "e0"),
        element(1, 1.0, "e1"),
        element(2, 1.0, "e2"),
        element(3, 1.0, "e3"),
    ];
    let slice = get_slice(&elements, 1.0, 0.4).unwrap();

    // 100x100: root splits horizontally (width >= height) into two 50-wide
    // columns; each column is taller than wide, so it splits vertically into
    // two 50-tall rows.
    let rectangles = get_rectangles(Some(&slice), 100, 100);
    assert_eq!(
        tuples(&rectangles),
        vec![
            (0, 0, 50, 50),
            (0, 50, 50, 50),
            (50, 0, 50, 50),
            (50, 50, 50, 50),
        ]
    );
    let names: Vec<String> = rectangles
        .iter()
        .map(|rect| rect.slice.as_ref().unwrap().to_element_names())
        .collect();
    assert_eq!(names, vec!["e0", "e1", "e2", "e3"]);
    for rect in &rectangles {
        assert_eq!(rect.paint_rect, Rectangle::default());
    }

    let wrapped = get_rectangles_for_slice(&slice, 100, 100);
    assert_eq!(tuples(&wrapped), tuples(&rectangles));
}

#[test]
fn get_rectangles_vertical_split_lays_out_rows() {
    let elements = vec![
        element(0, 1.0, "e0"),
        element(1, 1.0, "e1"),
        element(2, 1.0, "e2"),
        element(3, 1.0, "e3"),
    ];
    let slice = get_slice(&elements, 1.0, 0.4).unwrap();

    // 60x100 is taller than wide: root splits vertically into two 50-tall rows;
    // each row is wider than tall and splits horizontally into two 30-wide cells.
    let rectangles = get_rectangles(Some(&slice), 60, 100);
    assert_eq!(
        tuples(&rectangles),
        vec![
            (0, 0, 30, 50),
            (30, 0, 30, 50),
            (0, 50, 30, 50),
            (30, 50, 30, 50),
        ]
    );
    let names: Vec<String> = rectangles
        .iter()
        .map(|rect| rect.slice.as_ref().unwrap().to_element_names())
        .collect();
    assert_eq!(names, vec!["e0", "e1", "e2", "e3"]);
}

#[test]
fn get_rectangles_clamps_horizontal_and_vertical_overflow() {
    // 10 * 0.55 = 5.5, rounded half-to-even to 6. Two 6-wide slices overlap
    // the 10-wide area, so the second rectangle is clamped to width 4.
    let slice = two_sub_slice(0.55, 0.55);
    let horizontal = get_rectangles(Some(&slice), 10, 10);
    assert_eq!(
        tuples(&horizontal),
        vec![(0, 0, 6, 10), (6, 0, 4, 10)]
    );

    // 11 * 0.55 = 6.05 -> 6. Stacked vertically in an 11-tall area, the second
    // rectangle is clamped to height 5.
    let vertical = get_rectangles(Some(&slice), 10, 11);
    assert_eq!(
        tuples(&vertical),
        vec![(0, 0, 10, 6), (0, 6, 10, 5)]
    );
}

#[test]
fn get_rectangles_rounds_half_to_even() {
    let slice = two_sub_slice(0.5, 0.5);

    // 5x5 splits horizontally (width >= height): 5 * 0.5 = 2.5. Math.Round
    // uses banker's rounding, so this becomes 2, not 3.
    let rectangles = get_rectangles(Some(&slice), 5, 5);
    assert_eq!(
        tuples(&rectangles),
        vec![(0, 0, 2, 5), (2, 0, 2, 5)]
    );

    // 7x7 splits horizontally: 7 * 0.5 = 3.5 rounds to the even value 4; the
    // second rect overflows and is clamped from 4 to 7 - 4 = 3.
    let rectangles = get_rectangles(Some(&slice), 7, 7);
    assert_eq!(
        tuples(&rectangles),
        vec![(0, 0, 4, 7), (4, 0, 3, 7)]
    );

    // 7x4 splits horizontally: 7 * 0.5 = 3.5 also rounds to 4; height is kept.
    let rectangles = get_rectangles(Some(&slice), 7, 4);
    assert_eq!(
        tuples(&rectangles),
        vec![(0, 0, 4, 4), (4, 0, 3, 4)]
    );
}

#[test]
fn get_rectangles_for_rectangle_skips_missing_sub_slices() {
    let slice = Rc::new(Slice::<i32> {
        elements: vec![element(0, 1.0, "first"), element(1, 1.0, "second")],
        size: 1.0,
        sub_slices: Some(vec![Some(single_slice(0, "first", 0.5)), None]),
    });
    let area = SliceRectangle {
        slice: Some(Rc::clone(&slice)),
        width: 20,
        height: 10,
        ..SliceRectangle::default()
    };
    // The null entry is skipped instead of panicking.
    let rectangles = get_rectangles_for_rectangle(&area);
    assert_eq!(tuples(&rectangles), vec![(0, 0, 10, 10)]);
}

#[test]
fn get_rectangles_without_sub_slices_and_multiple_elements_is_empty() {
    let slice = Rc::new(Slice {
        elements: vec![element(0, 1.0, "a"), element(1, 1.0, "b")],
        size: 1.0,
        sub_slices: None,
    });
    // Only the single-element case takes the fast path; a multi-element slice
    // with no sub-slices falls through to the inner walk, which yields nothing.
    let rectangles = get_rectangles(Some(&slice), 30, 30);
    assert!(rectangles.is_empty());

    let area = SliceRectangle {
        slice: Some(slice),
        width: 30,
        height: 30,
        ..SliceRectangle::default()
    };
    assert!(get_rectangles_for_rectangle(&area).is_empty());
}

#[test]
fn slice_rectangle_contains_uses_inclusive_bounds() {
    let rect = SliceRectangle::<i32> {
        x: 10,
        y: 20,
        width: 5,
        height: 4,
        ..SliceRectangle::default()
    };

    assert!(rect.contains(Point::new(10, 20)));
    assert!(rect.contains(Point::new(12, 22)));
    assert!(rect.contains(Point::new(15, 24)));
    assert!(!rect.contains(Point::new(16, 24)));
    assert!(!rect.contains(Point::new(15, 25)));
    assert!(!rect.contains(Point::new(9, 20)));
    assert!(!rect.contains(Point::new(10, 19)));

    let default = SliceRectangle::<i32>::default();
    assert_eq!(default.paint_rect, Rectangle::default());
    assert!(default.contains(Point::new(0, 0)));
    assert!(!default.contains(Point::new(1, 0)));
}

#[test]
fn slice_rectangle_contains_wraps_like_unchecked_int_arithmetic() {
    let rect = SliceRectangle::<i32> {
        x: i32::MAX,
        y: 0,
        width: 2,
        height: 1,
        ..SliceRectangle::default()
    };
    // x + width wraps to i32::MIN + 1, so nothing satisfies p.x >= MAX && p.x <= wrapped.
    assert_eq!(i32::MAX.checked_add(2), None);
    assert!(!rect.contains(Point::new(i32::MAX, 0)));
}
