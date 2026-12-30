# egui / eframe 0.38 — Reference for Porting BCUninstaller's WinForms GUI
Target: replace WinForms + ObjectListView (large app list, GDI icons, filter box, uninstall queue, context menus, tray) with a native Rust desktop UI. Verified against `github.com/emilk/egui` tag `0.38.1`; latest crates.io is `0.38.1` (egui 0.38.1 released 2026-12-14).

| crate | version | role |
|---|---|---|
| `eframe` / `egui` / `egui_extras` | 0.38.1 | winit + wgpu shell, widgets, virtualized table, image loaders |
| `rfd` | 0.18.0 | native open/save/message dialogs (sync + `AsyncFileDialog`) |
| `tray-icon` | 0.29.0 | notification-area icon + menu |
| `opener` | 0.9.0 | open URL/file, `reveal` in Explorer (feature `reveal`) |
| `single-instance` | 0.3.3 | refuse a second instance at startup |

```toml
[dependencies]
eframe = { version = "0.38.1", features = ["persistence"] }        # default renderer wgpu; "glow" = smaller binary
egui = "0.38.1"
egui_extras = { version = "0.38.1", features = ["all_loaders"] }  # file, http, image, svg, gif, webp
image = { version = "0.25", features = ["png"] }                  # formats for all_loaders + PNG icon decode
rfd = "0.18.0"; tray-icon = "0.29.0"; single-instance = "0.3.3"
opener = { version = "0.9.0", features = ["reveal"] }
serde = { version = "1", features = ["derive"] }
```
Docs: [eframe](https://docs.rs/eframe/0.38.1/eframe/) · [egui](https://docs.rs/egui/0.38.1/egui/) · [egui_extras](https://docs.rs/egui_extras/0.38.1/egui_extras/) · [rfd](https://docs.rs/rfd/0.18.0/rfd/) · [tray-icon](https://docs.rs/tray-icon/0.29.0/tray_icon/) · [opener](https://docs.rs/opener/0.9.0/opener/) · [single-instance](https://docs.rs/single-instance/0.3.3/single_instance/).

## Startup (`main.rs`)
`eframe::run_native(name, NativeOptions, AppCreator) -> eframe::Result`; creator is `FnOnce(&CreationContext) -> Result<Box<dyn App>, Box<dyn Error + Send + Sync>>`. Sources: [hello_world](https://github.com/emilk/egui/blob/0.38.1/examples/hello_world/src/main.rs), [epi.rs](https://github.com/emilk/egui/blob/0.38.1/crates/eframe/src/epi.rs).
```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // no console in release
use eframe::egui;
fn main() -> eframe::Result {
    // guard must live for the whole process; second copy exits (forward args via a named pipe if needed)
    let _guard = match single_instance::SingleInstance::new("bcuninstaller-rust") {
        Ok(si) if !si.is_single() => return Ok(()), Ok(si) => si, Err(_) => return Ok(()) };
    let icon = egui::IconData { rgba: decode_png_rgba(include_bytes!("../assets/app.png")), width: 256, height: 256 }; // no PNG ctor
    let options = eframe::NativeOptions { persist_window: true, // persistence feature
        viewport: egui::ViewportBuilder::default().with_title("BCUninstaller").with_inner_size([1280.0, 800.0])
            .with_min_inner_size([800.0, 520.0]).with_icon(icon), ..Default::default() }; // with_icon: Into<Arc<IconData>>
    eframe::run_native("BCUninstaller", options, Box::new(|cc| {
        egui_extras::install_image_loaders(&cc.egui_ctx); // multiple calls safe; no-op unless egui_extras loader features enabled
        Ok(Box::new(App::new(cc)))
    }))
}
```
`ViewportBuilder` also: `with_maximized`, `with_resizable`, `with_decorations`, `with_position`, `with_transparent`, `with_app_id`, `with_drag_and_drop`, `with_window_level`. `NativeOptions` also: `renderer` (`Renderer::Wgpu|Glow`), `centered`, `persistence_path`, `wgpu_options`, `glow_options`, `system_font_fallback`, `event_loop_builder`. `CreationContext { egui_ctx, integration_info, storage, gl, get_proc_address, wgpu_render_state }`.

## App lifecycle & persistence
**0.38 has no `App::update`** (removed in 0.34). Required: `fn ui(&mut self, ui: &mut egui::Ui, frame: &mut Frame)`. Optional: `fn logic(&mut self, ctx: &egui::Context, frame: &mut Frame)` — runs before every `ui`, and also while the window is hidden when a repaint was requested (via `Context::run_logic`; no UI/painting there). Source: [epi.rs `trait App`](https://github.com/emilk/egui/blob/0.38.1/crates/eframe/src/epi.rs).
```rust
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Settings { columns: Vec<String>, sort_col: usize, descending: bool }
#[derive(Default)] struct App { settings: Settings, /* apps, icons, filter, filtered, selection, rx, tx, tray ... */ }
impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = cc.storage.and_then(|s| eframe::get_value::<Settings>(s, "settings")).unwrap_or_default(); // try_get_value: fallible (0.38)
        Self { settings /* worker threads clone cc.egui_ctx.clone() */ }
    }
    fn draw(&mut self, ui: &mut egui::Ui) { /* panels + widgets below */ }
}
impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) { self.draw(ui); }
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(msg) = self.rx.try_recv() { self.apply(msg); } // drain worker channel; no widgets here
        if self.tray.is_some() { ctx.request_repaint_after(std::time::Duration::from_millis(200)); } // tray poll while hidden
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) { eframe::set_value(storage, "settings", &self.settings); } // auto_save_interval default 30s; also runs on exit
    // other hooks: persist_egui_memory() (default true), clear_color(&Visuals) -> [f32; 4], raw_input_hook, output_hook
}
```
Persistence: `eframe::{get_value<T: DeserializeOwned>, try_get_value<T>, set_value<T: Serialize>}` over `&dyn Storage` (`get_string/set_string/remove_string/flush`). Needs `eframe` feature `persistence` (`egui/persistence`, `ron`, `serde`); storage path derives from app name unless `NativeOptions::persistence_path` is set.

## Panels, menus, tabs, windows, modals
0.34 unified panels: `SidePanel`/`TopBottomPanel` deprecated → `Panel::left/right/top/bottom(id_salt)` with `.resizable(bool)`, `.default_size(f32)`, `.min_size`, `.max_size`, `.size_range`, `.exact_size`, `.frame(Frame)`, `.show_separator_line(bool)`, `.drag_to_open(bool)`, `.show(ui, |ui| ..)`. Panels take `&mut Ui`, not `&Context`; first added is outermost, `CentralPanel` last. `CentralPanel::default()/no_frame()/default_margins()/.frame(..)`, `.show(ui, ..)` (`show_inside` deprecated alias). Source: [panel.rs](https://github.com/emilk/egui/blob/0.38.1/crates/egui/src/containers/panel.rs).
```rust
fn draw(&mut self, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    egui::Panel::top("main_menu").show(ui, |ui| egui::MenuBar::new().ui(ui, |ui| { // replaces MenuStrip
        ui.menu_button("File", |ui| { if ui.button("Refresh").clicked() { self.refresh(); ui.close(); }
            if ui.button("Export…").clicked() { self.export_dialog(); ui.close(); } });
        ui.menu_button("View", |ui| { ui.checkbox(&mut self.settings.descending, "Descending"); ui.separator();
            ui.selectable_value(&mut self.settings.sort_col, 0, "Name"); ui.selectable_value(&mut self.settings.sort_col, 1, "Publisher"); });
    }));
    egui::Panel::left("details").resizable(true).default_size(360.0).show(ui, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.detail_pane(ui)); });
    egui::Panel::bottom("status").show(ui, |ui| { ui.horizontal(|ui| {
        ui.label(format!("{} selected · {} shown", self.selection.len(), self.filtered.len()));
        ui.add(egui::ProgressBar::new(self.progress).show_percentage().animate(self.busy).desired_width(200.0));
        if ui.button("Uninstall selected").clicked() { self.start_uninstall(); } }); });
    egui::CentralPanel::default().show(ui, |ui| {
        ui.horizontal(|ui| { // toolbar + tabs
            ui.selectable_value(&mut self.tab, Tab::Apps, "Applications"); ui.selectable_value(&mut self.tab, Tab::Queue, "Queue");
            if ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Filter…").char_limit(120).desired_width(240.0)).changed() { self.rebuild_filtered(); }
            ui.checkbox(&mut self.only_selected, "Selected only");
            ui.add(egui::DragValue::new(&mut self.min_size_mb).range(0..=100_000).speed(1.0).suffix(" MB"));
            egui::ComboBox::from_id_salt("scope").selected_text(self.scope_label()).width(140.0)
                .show_ui(ui, |ui| { ui.selectable_value(&mut self.scope, Scope::All, "All users"); ui.selectable_value(&mut self.scope, Scope::Current, "Current user"); });
            ui.menu_button("More", |ui| { if ui.button("Select none").clicked() { self.selection.clear(); ui.close(); } });
        });
        match self.tab { Tab::Apps => self.apps_table(ui), Tab::Queue => self.queue_view(ui) }
    });
    if self.show_settings { egui::Window::new("Settings").open(&mut self.show_settings).resizable(false).collapsible(false).show(&ctx, |ui| { ui.checkbox(&mut self.skip_msi, "Skip MSI entries"); }); }
    if self.confirm_uninstall {
        let resp = egui::Modal::new(egui::Id::new("confirm_uninstall")).show(&ctx, |ui| {
            ui.heading("Uninstall selected applications?"); ui.label(format!("{} apps will be removed.", self.selection.len()));
            ui.horizontal(|ui| ui.button("Cancel").clicked() || ui.button("Uninstall").clicked()).inner
        }); // ModalResponse<bool>: .inner, .response, .backdrop_response, .is_top_modal, .any_popup_open, .should_close()
        if resp.inner || resp.should_close() { self.confirm_uninstall = false; } }
}
```
`Modal::new(Id)` also takes `.frame(Frame)` and `.backdrop_color(Color32)` (defaults `Frame::popup`, black alpha 100); `should_close()` = backdrop click, Esc, or inner close. Source: [modal.rs](https://github.com/emilk/egui/blob/0.38.1/crates/egui/src/containers/modal.rs).

## Application table — `egui_extras::TableBuilder`
Sources: [table.rs](https://github.com/emilk/egui/blob/0.38.1/crates/egui_extras/src/table.rs), [table_demo.rs](https://github.com/emilk/egui/blob/0.38.1/crates/egui_demo_lib/src/demo/table_demo.rs). Virtualization: `body.rows(height, total, |row| ..)` (homogeneous, only visible rows built), `body.heterogeneous_rows(heights_iter, ..)` for variable heights, `body.row(height, ..)` for manual lists. `Column::{auto, auto_with_initial_suggestion, initial, exact, remainder}` then `.resizable(bool)`, `.clip(bool)`, `.at_least(f32)`, `.at_most(f32)`, `.range(..)`.
```rust
use egui_extras::{Column, TableBuilder};
let text_h = egui::TextStyle::Body.resolve(ui.style()).size.max(ui.spacing().interact_size.y); // row height sans spacing
let rows = &self.filtered; // Vec<AppId> index cache: rebuilt only on filter/sort change
TableBuilder::new(ui).id_salt("apps_table").striped(true).sense(egui::Sense::click()) // Sense::click() needed for row.response()
    .resizable(true).min_scrolled_height(0.0).max_scroll_height(ui.available_height())
    .column(Column::exact(28.0)) // icon; next: name, publisher, size
    .column(Column::remainder().at_least(160.0).clip(true)).column(Column::initial(180.0).clip(true).resizable(true)).column(Column::initial(90.0).at_least(60.0))
    .header(22.0, |mut header| { for (i, title) in ["", "Name", "Publisher", "Size"].iter().enumerate() {
        header.col(|ui| { egui::Sides::new().show(ui, |ui| { ui.strong(*title); }, |ui| {
            let arrow = if self.settings.sort_col == i && self.settings.descending { "▼" } else { "▲" };
            if ui.small_button(arrow).clicked() { self.set_sort(i); } }); }); } }).body(|mut body| {
        body.rows(text_h, rows.len(), |mut row| {
            let app = self.apps.get(&rows[row.index()]).unwrap(); // key selection by stable app id, not row index
            row.set_selected(self.selection.contains(&app.id));
            row.col(|ui| { let tex = &self.icons[&app.id]; // TextureHandle cached once per icon
                ui.add(egui::Image::from_texture(egui::load::SizedTexture::new(tex.id(), egui::vec2(16.0, 16.0))).fit_to_exact_size(egui::vec2(16.0, 16.0))); });
            row.col(|ui| { ui.add(egui::Label::new(&app.name).wrap_mode(egui::TextWrapMode::Extend)); });
            row.col(|ui| { ui.label(&app.publisher); });
            row.col(|ui| { ui.monospace(format!("{:.1} MB", app.size_mb)); });
            let r = row.response();
            if r.clicked() { self.toggle_select(&app.id); } else if r.double_clicked() { self.open_details(&app.id); }
            r.context_menu(|ui| { // Response::context_menu(&self, fn(&mut Ui)); ui.close() closes the menu
                if ui.button("Uninstall").clicked() { self.queue_uninstall(&app.id); ui.close(); }
                if ui.button("Open install folder").clicked() { self.reveal(&app); ui.close(); }
                ui.menu_button("Copy", |ui| { if ui.button("Name").clicked() { ui.ctx().copy_text(app.name.clone()); ui.close(); } }); });
        });
    });
```
Thousands of rows: one `Vec<App>` store; sort/filter into a `Vec<index>` once on change (never per frame); `body.rows` is O(visible); icons cached as `TextureHandle`; pass `&str` into labels (no per-cell `String` clones); `.clip(true)` on wide columns; `HashSet<AppId>` selection survives sorting. Builder extras: `.vscroll(bool)`, `.drag_to_scroll(bool)`, `.stick_to_bottom(bool)`, `.scroll_to_row(row, Option<Align>)`, `.auto_shrink(impl Into<Vec2b>)`, `.cell_margin`, `.edge_margin`, `.cell_layout(Layout)`, `.reset()`. `TableRow`: `set_selected`, `set_hovered`, `set_overline`, `index()`, `response()`.

## Widgets: toggles, trees, scrolling, treemap
```rust
// DragValue: .range(..), .speed, .prefix, .suffix, .fixed_decimals, .clamp_existing_to_range, .update_while_editing(bool)
// CollapsingHeader tree (0.38 takes IntoAtoms, not WidgetText; id_salt keeps state stable across reorder)
egui::CollapsingHeader::new(format!("{} ({})", publisher, count)).id_salt(publisher).default_open(self.expanded.contains(publisher))
    .show(ui, |ui| { for id in ids { ui.checkbox(&mut self.queued.contains(id), &self.apps[id].name); } });
// Uniform list virtualization: only the visible row range is built
egui::ScrollArea::vertical().id_salt("log").auto_shrink([false, false]).stick_to_bottom(true)
    .show_rows(18.0, self.log.len(), |ui, range| { for i in range { ui.monospace(&self.log[i]); } });
// Treemap: compute tile rects once per data/size change (squarified or slice-and-dice), then ui.allocate_rect(rect, Sense::click())
// + ui.painter().rect_filled(rect, 0.0, color); labels only when they fit; never walk the whole tree per frame.
```
`ProgressBar::new(f32)` (0..=1) `.show_percentage()`, `.animate(bool)`, `.text(..)`, `.desired_width(f32)`, `.fill(Color32)`. `ScrollArea`: `vertical()/horizontal()/both()`, `.id_salt`, `.max_height`, `.show_viewport(|ui, rect| ..)`. `CollapsingHeader` also `.show_header`, `.show_background`. `Ui::{selectable_label, selectable_value, checkbox, menu_button}` take `impl IntoAtoms`.

## Dialogs, opening things, tray, single-instance
```rust
// rfd 0.18.0 sync builders: pick_file -> Option<PathBuf>, pick_files -> Option<Vec<PathBuf>>, pick_folder, pick_folders, save_file
if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).set_directory(".").set_file_name("apps.json").save_file() { self.save_export(&path); }
if let Some(folder) = rfd::FileDialog::new().pick_folder() { self.scan_folder(&folder); }
let answer = rfd::MessageDialog::new().set_level(rfd::MessageLevel::Warning).set_title("Uninstall").set_description("Remove selected apps?").set_buttons(rfd::MessageButtons::YesNo).show(); // -> MessageDialogResult
// AsyncFileDialog::new().pick_file().await on a worker thread, or spawn a thread + mpsc + ctx.request_repaint()
opener::open("https://bcuninstaller.com").ok();    // URL or file with the default handler
opener::reveal(&path).ok();                        // feature "reveal": show in Explorer
// tray-icon 0.29.0: build once on the main thread in App::new, store in App; poll receivers in App::logic
let menu = tray_icon::menu::Menu::new(); // ids "show" / "quit"
let (show, quit) = (tray_icon::menu::MenuItem::with_id("show", "Show", true, None), tray_icon::menu::MenuItem::with_id("quit", "Quit", true, None));
menu.append_items(&[&show, &quit]).ok(); let tray = tray_icon::TrayIconBuilder::new().with_tooltip("BCUninstaller")
    .with_icon(tray_icon::Icon::from_rgba(rgba, w, h).unwrap()).with_menu(Box::new(menu)).build().unwrap();
// logic(): drain tray_icon::menu::MenuEvent::receiver().try_recv() and TrayIconEvent::receiver().try_recv();
// "quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close), "show" => restore viewport.
```
Windows: tray must be created on the thread running the event loop (the `main`/creator thread with eframe). Tray events do not wake eframe's loop by themselves — poll in `logic()` with `ctx.request_repaint_after(...)` while the tray exists. `ShellExecuteW` (`windows` crate, `Win32::UI::Shell`) is the dependency-free alternative to `opener` for open/explore.

## Images from memory (GDI icons) and the loader
`ColorImage` fields are private since 0.38. Constructors: `ColorImage::new([w, h], Vec<Color32>)` (panics on length mismatch), `from_rgba_unmultiplied([w, h], &[u8])`, `from_rgba_premultiplied`, `from_rgb`, `filled`, `from_gray`. `ctx.load_texture(name, impl Into<ImageData>, TextureOptions) -> TextureHandle`; `TextureOptions::{NEAREST, LINEAR}`; `handle.set(image, options)` updates in place.
```rust
use egui::{ColorImage, TextureHandle, TextureOptions};
fn icon_texture(ctx: &egui::Context, id: &str, w: usize, h: usize, bgra_bottom_up: &[u8]) -> TextureHandle {
    // GDI GetDIBits 32bpp BI_RGB gives BGRA, bottom-up: flip rows, swap B<->R, upload once, keep the handle.
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h { let src = &bgra_bottom_up[(h - 1 - y) * w * 4..]; let dst = &mut rgba[y * w * 4..(y + 1) * w * 4];
        for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) { d[0] = s[2]; d[1] = s[1]; d[2] = s[0]; d[3] = s[3]; } }
    ctx.load_texture(format!("icon:{id}"), ColorImage::from_rgba_unmultiplied([w, h], &rgba), TextureOptions::LINEAR)
}
// Static PNG/JPG/SVG/file:// URIs: ui.image(egui::include_image!("../assets/logo.png")) or Image::from_uri("file:///…")
// Needs install_image_loaders(&cc.egui_ctx) + egui_extras loader features + matching direct `image` crate features.
```
Source: [image.rs](https://github.com/emilk/egui/blob/0.38.1/crates/epaint/src/image.rs), [loaders.rs](https://github.com/emilk/egui/blob/0.38.1/crates/egui_extras/src/loaders.rs).

## Worker threads & repaint scheduling
Never block `ui()`/`logic()` on uninstall, enumeration, or network scans. Spawn a thread, send progress/results over `std::sync::mpsc`, clone `egui::Context` into the worker, and call `ctx.request_repaint()` after each send (or `ctx.request_repaint_after(Duration::from_millis(100))` to throttle). Drain `rx.try_recv()` in `App::logic` (also runs while hidden when a repaint is pending) into fields read by `ui`. `ctx.request_repaint_after_secs(f32)` is the timed variant. Without `request_repaint`, eframe redraws only on input events.

## Styling & fonts
```rust
ctx.set_theme(egui::ThemePreference::Dark); // or Light / System
let mut vis = egui::Visuals::dark(); vis.panel_fill = egui::Color32::from_gray(24); ctx.set_visuals(vis); // set_visuals_of(Theme::Dark, vis) targets one theme
ctx.all_styles_mut(|s| { s.spacing.item_spacing = egui::vec2(8.0, 4.0); s.spacing.button_padding = egui::vec2(8.0, 3.0); });
let mut fonts = egui::FontDefinitions::default(); // { font_data: BTreeMap<String, Arc<FontData>>, families: BTreeMap<FontFamily, Vec<String>> }
fonts.font_data.insert("inter".into(), std::sync::Arc::new(egui::FontData::from_static(include_bytes!("../assets/Inter-Regular.ttf"))));
fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "inter".into());
fonts.families.entry(egui::FontFamily::Monospace).or_default().push("inter".into());
ctx.set_fonts(fonts); // additively: ctx.add_font(egui::FontInsert::new("inter", FontData::from_static(..), vec![FontFamily::Proportional]))
```
Default fonts: eframe's default `default_fonts` feature bundles a Latin-focused proportional face plus monospace/emoji faces. Cyrillic and CJK render as tofu unless a covering font exists; the default `system_fonts` feature lets egui fall back to installed Windows fonts. For deterministic Cyrillic, ship Inter/Noto Sans and insert it first in `FontFamily::Proportional`; CJK needs a multi-MB face (Noto Sans SC/JP) that the defaults do not cover. `FontData::from_static(&'static [u8])`, `from_owned(Vec<u8>)`, `from_blob(Arc<..>, index)` for TTC collections.

## 0.38 pitfalls & breaking changes vs older guides
- `App::update` is gone (0.34) → `fn ui(&mut self, ui: &mut Ui, frame)` required + optional `fn logic(&mut self, ctx, frame)`. Pre-0.34 eframe examples do not compile.
- Panels unified in 0.34: `SidePanel`/`TopBottomPanel` deprecated → `Panel::{left,right,top,bottom}`; panel `show` takes `&mut Ui`; `CentralPanel::show_inside` deprecated → `show`; `CentralPanel` last. [CHANGELOG 0.34](https://github.com/emilk/egui/blob/0.38.1/CHANGELOG.md)
- `ColorImage` fields private (0.38, #8714): literal struct construction breaks — use constructors. `CollapsingHeader::new` takes `IntoAtoms`, not `WidgetText` (0.38, #8780); `id_source` → `id_salt`.
- `Grid` striped by default with its own `GridStyle`; new `TableStyle`; `Style::compact_menu_style` removed (0.38). `DragValue` Escape cancels edits with `update_while_editing(false)` (0.38 fix); single-line `TextEdit` is vertically centred by default.
- Older renames still common in copied code: `ComboBox::from_id_source` → `from_id_salt`, `DragValue::clamp_range` → `range`, `Rounding` → `CornerRadius`, `Frame::none()` → `Frame::NONE`, `menu::bar(ui,..)` → `MenuBar::new().ui(ui,..)`, `ScrollArea::id_source` → `id_salt`.
- `eframe` defaults to `wgpu`; `persistence` and `glow` are opt-in, `system_fonts` is default. `egui::IconData` (at `egui::viewport::IconData`) is `{ rgba, width, height }` only. Keep every `TextureHandle` in app state — dropping it frees the GPU texture. `Response::context_menu(&self, |ui| ..)` stays on `Response`; close menus with `ui.close()` (not `ui.close_menu()`).
- Source links not inlined above: [eframe lib.rs](https://github.com/emilk/egui/blob/0.38.1/crates/eframe/src/lib.rs) · [hello_world](https://github.com/emilk/egui/blob/0.38.1/examples/hello_world/src/main.rs) · [eframe CHANGELOG](https://github.com/emilk/egui/blob/0.38.1/crates/eframe/CHANGELOG.md).
