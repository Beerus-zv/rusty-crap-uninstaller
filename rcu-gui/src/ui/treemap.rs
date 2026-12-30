//! Treemap tab, ported from `MainWindow`'s `treeMap1` wiring and
//! `SimpleTreeMap.TreeMap` (min slice ratio 0.35, linear value scaling).

use std::rc::Rc;

use eframe::egui;
use simple_tree_map::{get_rectangles_for_slice, get_slice, Color, Element};

use crate::app::BcuApp;
use crate::i18n::{tr, tr_args};

const MIN_SLICE_RATIO: f64 = 0.35;

pub fn show(app: &mut BcuApp, ui: &mut egui::Ui) {
    let p = crate::theme::current(ui);
    if app.visible.is_empty() {
        ui.with_layout(
            egui::Layout::centered_and_justified(egui::Direction::TopDown),
            |ui| {
                crate::theme::card(ui, |ui| {
                    ui.set_max_width(360.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(tr("No applications to display in the treemap"))
                                .color(p.muted),
                        );
                    });
                });
            },
        );
        return;
    }

    ui.horizontal(|ui| {
        let count = app.visible.len().to_string();
        ui.label(tr_args("{count} applications", &[("count", &count)]));
        let size = app.selected_size_text();
        if !size.is_empty() {
            crate::theme::pill(ui, &size);
        }
        if !app.selected.is_empty() {
            ui.label(
                egui::RichText::new(tr("Selection is highlighted in blue")).color(p.muted),
            );
        }
    });
    ui.separator();

    let desired = ui.available_size();
    let width = desired.x.max(1.0).floor() as i32;
    let height = desired.y.max(1.0).floor() as i32;
    if width <= 2 || height <= 2 {
        return;
    }

    let (response, painter) = ui.allocate_painter(desired, egui::Sense::click());
    let origin = response.rect.min;

    // Rebuild the geometry only when the visible set or the canvas changed.
    let generation = app.data_generation;
    let needs_rebuild = match &app.treemap_cache {
        Some(cache) => cache.generation != generation || cache.width != width || cache.height != height,
        None => true,
    };
    if needs_rebuild {
        let settings = app.list_settings();
        let mut elements: Vec<Element<usize>> = Vec::with_capacity(app.visible.len());
        for &idx in &app.visible {
            let entry = &app.entries[idx];
            // TreeMap.ObjectValueGetter = EstimatedSize.GetKbSize(); empty is 0.
            let kb = entry.estimated_size.get_kb_size(false).max(0) as f64;
            // TreeMap.Populate keeps values above 0.0001 KB and sorts descending;
            // the descending order also keeps the slice split well-formed.
            if kb <= 0.0001 {
                continue;
            }
            let argb = rcu_functions::application_list::application_treemap_color(entry, &settings);
            let (r, g, b, a) = argb_components(argb);
            elements.push(Element {
                object: idx,
                value: kb,
                color: Color::new(r, g, b, a),
                text: Some(entry.display_name()),
            });
        }
        elements.sort_by(|a, b| b.value.total_cmp(&a.value));
        let mut rects = match get_slice(&elements, 1.0, MIN_SLICE_RATIO) {
            Some(slice) => get_rectangles_for_slice(&slice, width, height),
            None => Vec::new(),
        };
        for rect in &mut rects {
            calculate_paint_rect(rect);
        }
        app.treemap_cache = Some(crate::app::TreemapCache {
            generation,
            width,
            height,
            rects,
        });
    }

    let Some(cache) = app.treemap_cache.as_ref() else {
        return;
    };

    let mut clicked_entry: Option<usize> = None;
    let pointer = response.hover_pos();
    let mut hovered: Option<&str> = None;

    for rect in &cache.rects {
        let Some(slice) = &rect.slice else {
            continue;
        };
        let Some(element) = slice.elements.first() else {
            continue;
        };
        let paint = rect.paint_rect;
        if paint.width <= 0 || paint.height <= 0 {
            continue;
        }
        let min = origin + egui::vec2(paint.x as f32, paint.y as f32);
        let size = egui::vec2(paint.width as f32, paint.height as f32);
        let screen = egui::Rect::from_min_size(min, size);
        let selected = slice.elements.iter().any(|e| {
            app.entries
                .get(e.object)
                .is_some_and(|entry| app.selected.contains(&entry.instance_id))
        });
        let fill = if selected {
            egui::Color32::from_rgb(30, 144, 255)
        } else {
            egui::Color32::from_rgba_unmultiplied(
                element.color.r,
                element.color.g,
                element.color.b,
                element.color.a,
            )
        };
        painter.rect_filled(screen, 0.0, fill);
        painter.rect_stroke(
            screen,
            0.0,
            egui::Stroke::new(1.0, egui::Color32::from_black_alpha(60)),
            egui::StrokeKind::Inside,
        );
        if screen.width() > 44.0 && screen.height() > 16.0 {
            let text_color = if selected {
                egui::Color32::WHITE
            } else {
                egui::Color32::from_rgb(20, 20, 20)
            };
            let label = element.text.as_deref().unwrap_or("");
            painter.text(
                screen.min + egui::vec2(3.0, 2.0),
                egui::Align2::LEFT_TOP,
                label,
                egui::FontId::proportional(11.0),
                text_color,
            );
        }
        if let Some(pos) = pointer {
            if screen.contains(pos) {
                hovered = element.text.as_deref();
                if response.clicked() {
                    clicked_entry = Some(element.object);
                }
            }
        }
    }

    if let Some(name) = hovered {
        response.clone().on_hover_text(name);
    }
    if let Some(idx) = clicked_entry {
        if let Some(entry) = app.entries.get(idx) {
            let id = entry.instance_id;
            if ui.input(|i| i.modifiers.ctrl) {
                if !app.selected.remove(&id) {
                    app.selected.insert(id);
                }
            } else {
                app.selected.clear();
                app.selected.insert(id);
            }
        }
    }
}

/// Port of `TreeMap.CalculatePaintRect`: leave a 1px border around the map
/// and between neighbouring rectangles; anything smaller than 2px is empty.
fn calculate_paint_rect(rect: &mut simple_tree_map::SliceRectangle<usize>) {
    let x = if rect.x == 0 { 1 } else { rect.x };
    let y = if rect.y == 0 { 1 } else { rect.y };
    let w = rect.width - if rect.x == 0 { 2 } else { 1 };
    let h = rect.height - if rect.y == 0 { 2 } else { 1 };
    rect.paint_rect = if w < 2 || h < 2 {
        simple_tree_map::Rectangle::default()
    } else {
        simple_tree_map::Rectangle::new(x, y, w, h)
    };
}

fn argb_components(argb: u32) -> (u8, u8, u8, u8) {
    (
        ((argb >> 16) & 0xff) as u8,
        ((argb >> 8) & 0xff) as u8,
        (argb & 0xff) as u8,
        ((argb >> 24) & 0xff) as u8,
    )
}

/// Keeps the `Rc` import meaningful for callers that inspect cached slices.
#[allow(dead_code)]
fn _slice_handle(_: &Option<Rc<simple_tree_map::Slice<usize>>>) {}
