//! Port of `Forms/MainWindow.cs` (layout from `MainWindow.Designer.cs`).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use eframe::egui;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowRect, IsChild, SetLayeredWindowAttributes, SetWindowLongPtrW, GWL_EXSTYLE, LWA_ALPHA,
    WS_EX_LAYERED,
};
use windows::core::PCWSTR;

use crate::automation::handler::{
    log_console_line, UninstallHandler, UninstallHandlerUpdateArgs, UninstallHandlerUpdateKind,
};
use crate::automation::manager;
use crate::localization;
use crate::process;

const OPACITY_TICK: Duration = Duration::from_millis(30);
const OPACITY_STEP: f32 = 0.1;
const OPACITY_MIN: f32 = 0.4;
const OPACITY_MAX: f32 = 1.0;
const CLOSE_DELAY_FAILED_MS: u64 = 3000;
const CLOSE_DELAY_SUCCEEDED_MS: u64 = 1000;

struct LogState {
    text: String,
    abort_disabled: bool,
    close_deadline: Option<Instant>,
}

struct AppShared {
    state: Mutex<LogState>,
    abort_requested: AtomicBool,
    time_since_start: SystemTime,
    ctx: egui::Context,
}

/// `MainWindow`.
pub struct AutomatizerWindow {
    handler: Rc<RefCell<UninstallHandler>>,
    args: Vec<String>,
    shared: Arc<AppShared>,
    started: bool,
    checkbox_visible: bool,
    opacity: f32,
    hwnd: Option<isize>,
    last_opacity_tick: Instant,
    closing: bool,
}

impl AutomatizerWindow {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        handler: Rc<RefCell<UninstallHandler>>,
        args: Vec<String>,
    ) -> Self {
        // Process.GetCurrentProcess().StartTime.ToUniversalTime()
        let time_since_start = process::current_process_start_time_utc();
        Self {
            handler,
            args,
            shared: Arc::new(AppShared {
                state: Mutex::new(LogState {
                    text: String::new(),
                    abort_disabled: false,
                    close_deadline: None,
                }),
                abort_requested: AtomicBool::new(false),
                time_since_start,
                ctx: cc.egui_ctx.clone(),
            }),
            started: false,
            checkbox_visible: false,
            opacity: OPACITY_MAX,
            hwnd: None,
            last_opacity_tick: Instant::now(),
            closing: false,
        }
    }

    fn on_shown(&mut self, ctx: &egui::Context) {
        let shared = Arc::clone(&self.shared);
        let listener = move |e: &UninstallHandlerUpdateArgs| {
            // Same body as HandlerOnStatusUpdate -> AddLogEntry, executed on
            // the reporting worker thread (the C# version marshals via
            // SafeInvoke onto the UI thread).
            if !e.message.is_empty() {
                let elapsed = SystemTime::now()
                    .duration_since(shared.time_since_start)
                    .unwrap_or(Duration::ZERO);
                let rounded = elapsed.as_secs_f64().round_ties_even() as i64;
                let time_str = format!("[{rounded}s] ");
                let full_message = format!("{time_str}{}", e.message);

                {
                    let mut state = shared.state.lock().unwrap();
                    if !state.text.is_empty() {
                        state.text.push_str("\r\n");
                    }
                    state.text.push_str(&full_message);
                }
                log_console_line(&full_message);
            }

            match e.update_kind {
                UninstallHandlerUpdateKind::Normal => {}
                UninstallHandlerUpdateKind::Failed => {
                    let mut state = shared.state.lock().unwrap();
                    state.abort_disabled = true;
                    state.close_deadline =
                        Some(Instant::now() + Duration::from_millis(CLOSE_DELAY_FAILED_MS));
                }
                UninstallHandlerUpdateKind::Succeeded => {
                    let mut state = shared.state.lock().unwrap();
                    state.abort_disabled = true;
                    state.close_deadline = Some(
                        Instant::now() + Duration::from_millis(CLOSE_DELAY_SUCCEEDED_MS),
                    );
                }
            }
            shared.ctx.request_repaint();
        };

        {
            let handler = self.handler.borrow_mut();
            handler.set_status_listener(Some(Box::new(listener)));
            // OnStatusUpdate dedupes against its previous entry and invokes
            // the listener; call start after subscribing, like OnShown.
            drop(handler);
            let mut handler = self.handler.borrow_mut();
            handler.start(&self.args);
        }

        if self.handler.borrow().is_daemon() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }

        // Locate our own native window once the viewport exists, then enable
        // WS_EX_LAYERED for the opacity timer.
        let title = localization::current_strings().form_text;
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: NUL-terminated title; Err when the window is not created yet.
        let hwnd = unsafe { FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) };
        if let Ok(hwnd) = hwnd {
            if hwnd.0.is_null() {
                return;
            }
            // SAFETY: hwnd was returned by FindWindowW.
            unsafe {
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
            }
            self.hwnd = Some(hwnd.0 as isize);
        }
        self.last_opacity_tick = Instant::now();
    }

    fn check_close_deadline(&mut self, ctx: &egui::Context, request_repaint: bool) {
        if self.closing {
            return;
        }
        let due = {
            let state = self.shared.state.lock().unwrap();
            state
                .close_deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
        };
        if due {
            self.closing = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if request_repaint {
            ctx.request_repaint_after(OPACITY_TICK);
        }
    }

    fn tick_opacity(&mut self) {
        let now = Instant::now();
        if now.duration_since(self.last_opacity_tick) < OPACITY_TICK {
            return;
        }
        self.last_opacity_tick = now;

        let Some(raw) = self.hwnd else {
            return;
        };
        let hwnd = HWND(raw as *mut core::ffi::c_void);
        // SAFETY: hwnd belongs to this process's top-level window.
        let focused_or_hovered = unsafe {
            let fg = GetForegroundWindow();
            let focused = !fg.0.is_null() && (fg == hwnd || IsChild(hwnd, fg).as_bool());

            let mut cursor = POINT::default();
            let mut rect = RECT::default();
            let mut client = RECT::default();
            let inside = GetCursorPos(&mut cursor).is_ok()
                && GetWindowRect(hwnd, &mut rect).is_ok()
                && GetClientRect(hwnd, &mut client).is_ok()
                && cursor.x >= rect.left
                && cursor.x < rect.right
                && cursor.y >= rect.top
                && cursor.y < rect.bottom;
            focused || inside
        };

        if focused_or_hovered {
            self.opacity = (self.opacity + OPACITY_STEP).min(OPACITY_MAX);
        } else {
            self.opacity = (self.opacity - OPACITY_STEP).max(OPACITY_MIN);
        }
        let alpha = (self.opacity * 255.0).round() as u8;
        // SAFETY: hwnd has WS_EX_LAYERED set in on_shown.
        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), alpha, LWA_ALPHA);
        }
    }
}

impl eframe::App for AutomatizerWindow {
    /// Runs even while the daemon viewport is minimized/hidden; `ui` is not
    /// called then, so the close timer has to live here.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.started {
            return;
        }
        self.check_close_deadline(ctx, false);
        ctx.request_repaint_after(OPACITY_TICK);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if !self.started {
            self.started = true;
            self.on_shown(&ctx);
        }

        self.tick_opacity();

        // Timer loop: opacity timer (30 ms) and close timer.
        let (abort_disabled, mut log_text, abort_requested) = {
            let state = self.shared.state.lock().unwrap();
            (
                state.abort_disabled,
                state.text.clone(),
                self.shared.abort_requested.load(Ordering::SeqCst),
            )
        };
        self.check_close_deadline(&ctx, true);
        ctx.request_repaint_after(OPACITY_TICK);

        let strings = localization::current_strings();
        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_enabled_ui(!abort_disabled, |ui| {
                ui.label(strings.label1_text);

                ui.group(|ui| {
                    ui.label(strings.group_box1_text);
                    egui::ScrollArea::vertical()
                        .id_salt("textBoxStatus")
                        .max_height(150.0)
                        .auto_shrink([false, false])
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut log_text)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(9),
                            );
                        });
                });

                ui.add_space(4.0);
                if ui
                    .checkbox(&mut self.checkbox_visible, strings.check_box_uninstaller_visible_text)
                    .changed()
                {
                    // AutomatedUninstallManager.HideAutomatizedWindows = !Checked
                    manager::set_hide_automatized_windows(!self.checkbox_visible);
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button(strings.button_abort_text).clicked() || abort_requested {
                        self.handler.borrow().abort();
                        self.shared.abort_requested.store(true, Ordering::SeqCst);
                        let mut state = self.shared.state.lock().unwrap();
                        state.abort_disabled = true;
                    }
                });
            });
        });
    }
}
