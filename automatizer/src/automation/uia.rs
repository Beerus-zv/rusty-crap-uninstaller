//! Minimal UIA3 wrapper mirroring the FlaUI pieces used by the automatizer.
//!
//! One `Uia` (and its COM apartment) per worker thread. Elements borrow the
//! owning `Uia` through an `Rc`, so an `Element` never crosses threads.

use std::rc::Rc;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, POINT, RECT, WPARAM, LPARAM};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Accessibility::{
    IUIAutomation, IUIAutomationCondition, IUIAutomationElement, IUIAutomationElementArray,
    IUIAutomationSelectionItemPattern, IUIAutomationWindowPattern, TreeScope_Children,
    TreeScope_Descendants, UIA_ControlTypePropertyId, UIA_ProcessIdPropertyId,
    UIA_SelectionItemPatternId, UIA_WindowControlTypeId, UIA_WindowPatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, SetFocus, VIRTUAL_KEY, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, SendMessageTimeoutW, SetForegroundWindow, SMTO_NORMAL, WM_NULL,
};
use windows::core::GUID;

/// CLSID_CUIAutomation.
const CLSID_CUIAUTOMATION: GUID = GUID::from_u128(0xff48dba4_60ef_4201_aa87_54103eef594e);
/// Default `Wait.UntilResponsive` timeout from FlaUI.
const RESPONSIVE_TIMEOUT_MS: u32 = 1000;
/// `Wait.UntilResponsive` trailing sleep.
const RESPONSIVE_SLEEP_MS: u64 = 20;

/// UIA automation instance bound to the current COM apartment.
pub struct Uia {
    automation: IUIAutomation,
    initialized_com: bool,
}

impl Uia {
    /// Creates the UIA automation object on the calling thread. The thread
    /// must not be used for anything else in a different apartment.
    pub fn new() -> Result<Self, windows::core::Error> {
        // SAFETY: CoInitializeEx with no reserved pointer is valid; a failed
        // or changed-mode HRESULT still leaves the automation creatable on MTA.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let initialized_com = hr.is_ok();
        // SAFETY: COM is initialized on this thread; CLSID is CUIAutomation.
        let automation: IUIAutomation = unsafe {
            CoCreateInstance(&CLSID_CUIAUTOMATION, None, CLSCTX_INPROC_SERVER)?
        };
        Ok(Self {
            automation,
            initialized_com,
        })
    }

}

impl Drop for Uia {
    fn drop(&mut self) {
        if self.initialized_com {
            // SAFETY: balances the successful CoInitializeEx in Uia::new.
            unsafe { CoUninitialize() };
        }
    }
}

/// A UIA element plus a handle to the automation that owns it.
#[derive(Clone)]
pub struct Element {
    uia: Rc<Uia>,
    el: IUIAutomationElement,
}

fn elements_from_array(uia: &Rc<Uia>, array: IUIAutomationElementArray) -> Vec<Element> {
    // SAFETY: array is a valid UIA element collection.
    let len = unsafe { array.Length() }.unwrap_or(0);
    let mut out = Vec::with_capacity(len.max(0) as usize);
    for i in 0..len {
        // SAFETY: index is within [0, Length).
        if let Ok(el) = unsafe { array.GetElement(i) } {
            out.push(Element {
                uia: Rc::clone(uia),
                el,
            });
        }
    }
    out
}

impl Element {
    fn wrap(uia: &Rc<Uia>, el: IUIAutomationElement) -> Self {
        Self {
            uia: Rc::clone(uia),
            el,
        }
    }

    /// All top-level windows of `pid`, matching `Application.GetAllTopLevelWindows`.
    pub fn top_level_windows(uia: &Rc<Uia>, pid: u32) -> Vec<Element> {
        // SAFETY: property conditions take owned VARIANT values for the call.
        let result = unsafe {
            let type_cond = uia.automation.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_WindowControlTypeId.0),
            );
            let pid_cond = uia.automation.CreatePropertyCondition(
                UIA_ProcessIdPropertyId,
                &VARIANT::from(pid as i32),
            );
            let (Ok(type_cond), Ok(pid_cond)) = (type_cond, pid_cond) else {
                return Vec::new();
            };
            let Ok(cond) = uia.automation.CreateAndCondition(&type_cond, &pid_cond) else {
                return Vec::new();
            };
            let Ok(root) = uia.automation.GetRootElement() else {
                return Vec::new();
            };
            let Ok(array) = root.FindAll(TreeScope_Children, &cond) else {
                return Vec::new();
            };
            elements_from_array(uia, array)
        };
        result
    }

    pub fn name(&self) -> String {
        // SAFETY: el is a live UIA element.
        match unsafe { self.el.CurrentName() } {
            Ok(b) => b.display().to_string(),
            Err(_) => String::new(),
        }
    }

    pub fn automation_id(&self) -> String {
        // SAFETY: el is a live UIA element.
        match unsafe { self.el.CurrentAutomationId() } {
            Ok(b) => b.display().to_string(),
            Err(_) => String::new(),
        }
    }

    pub fn control_type(&self) -> i32 {
        // SAFETY: el is a live UIA element.
        unsafe { self.el.CurrentControlType() }
            .map(|ct| ct.0)
            .unwrap_or(0)
    }

    pub fn is_enabled(&self) -> bool {
        // SAFETY: el is a live UIA element.
        unsafe { self.el.CurrentIsEnabled() }
            .map(|b| b.as_bool())
            .unwrap_or(false)
    }

    pub fn bounding_rectangle(&self) -> RECT {
        // SAFETY: el is a live UIA element.
        unsafe { self.el.CurrentBoundingRectangle() }.unwrap_or_default()
    }

    pub fn native_window_handle(&self) -> isize {
        // SAFETY: el is a live UIA element; a failed query means no handle.
        unsafe { self.el.CurrentNativeWindowHandle() }
            .map(|h| h.0 as isize)
            .unwrap_or(0)
    }

    pub fn process_id(&self) -> Result<u32, windows::core::Error> {
        // SAFETY: el is a live UIA element.
        unsafe { self.el.CurrentProcessId() }.map(|p| p as u32)
    }

    /// FlaUI `AutomationElement.IsAvailable`: process id still readable.
    pub fn is_available(&self) -> bool {
        self.process_id().is_ok()
    }

    pub fn equals(&self, other: &Element) -> bool {
        // SAFETY: both elements belong to the same UIA instance.
        unsafe { self.uia.automation.CompareElements(&self.el, &other.el) }
            .map(|b| b.as_bool())
            .unwrap_or(false)
    }

    pub fn parent(&self) -> Option<Element> {
        // SAFETY: control view walker is per-call; el is live.
        unsafe {
            let walker = self.uia.automation.ControlViewWalker().ok()?;
            let parent = walker.GetParentElement(&self.el).ok()?;
            Some(Element::wrap(&self.uia, parent))
        }
    }

    fn find_all(&self, scope: windows::Win32::UI::Accessibility::TreeScope, cond: &IUIAutomationCondition) -> Vec<Element> {
        // SAFETY: el and condition are live UIA objects.
        match unsafe { self.el.FindAll(scope, cond) } {
            Ok(array) => elements_from_array(&self.uia, array),
            Err(_) => Vec::new(),
        }
    }

    /// `FindAllChildren()` - direct children with the true condition.
    pub fn all_children(&self) -> Vec<Element> {
        // SAFETY: el is live; true condition matches every child.
        unsafe {
            let Ok(cond) = self.uia.automation.CreateTrueCondition() else {
                return Vec::new();
            };
            self.find_all(TreeScope_Children, &cond)
        }
    }

    /// `FindAllChildren(ByControlType(ct))`.
    pub fn find_all_children_by_type(&self, control_type: i32) -> Vec<Element> {
        // SAFETY: el is live; property condition built from a constant id.
        unsafe {
            let Ok(cond) = self.uia.automation.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(control_type),
            ) else {
                return Vec::new();
            };
            self.find_all(TreeScope_Children, &cond)
        }
    }

    /// `Window.ModalWindows`: descendants with control type Window whose
    /// WindowPattern reports `IsModal`.
    pub fn modal_windows(&self) -> Vec<Element> {
        // SAFETY: el is live; pattern queries fail gracefully.
        unsafe {
            let Ok(cond) = self.uia.automation.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_WindowControlTypeId.0),
            ) else {
                return Vec::new();
            };
            self.find_all(TreeScope_Descendants, &cond)
                .into_iter()
                .filter(|w| {
                    // SAFETY: covered by the enclosing block; pattern queries
                    // fail gracefully for elements without WindowPattern.
                    let Ok(pattern) =
                        w.el.GetCurrentPatternAs::<IUIAutomationWindowPattern>(UIA_WindowPatternId)
                    else {
                        return false;
                    };
                    pattern
                        .CurrentIsModal()
                        .map(|b| b.as_bool())
                        .unwrap_or(false)
                })
                .collect()
        }
    }

    /// `RadioButton.IsChecked`.
    pub fn is_checked(&self) -> Result<bool, String> {
        // SAFETY: el is live; pattern query returns error for non-radio elements.
        unsafe {
            let pattern = self
                .el
                .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
                .map_err(|e| e.to_string())?;
            pattern
                .CurrentIsSelected()
                .map(|b| b.as_bool())
                .map_err(|e| e.to_string())
        }
    }

    /// `RadioButton.IsChecked = value`: selects when setting true, and is a
    /// no-op when the state already matches (FlaUI setter behavior).
    pub fn set_checked(&self, value: bool) -> Result<(), String> {
        let current = self.is_checked()?;
        if current == value {
            return Ok(());
        }
        // SAFETY: el is live and the selection item pattern was verified above.
        unsafe {
            let pattern = self
                .el
                .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
                .map_err(|e| e.to_string())?;
            if value {
                pattern.Select().map_err(|e| e.to_string())?;
            } else {
                pattern.RemoveFromSelection().map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    /// `AutomationElement.Focus()`: windows go to the foreground, everything
    /// else uses the native focus path.
    pub fn focus(&self) {
        if self.control_type() == UIA_WindowControlTypeId.0 {
            self.set_foreground();
        } else {
            self.focus_native();
        }
    }

    fn set_foreground(&self) {
        let hwnd = self.native_window_handle();
        if hwnd != 0 {
            // SAFETY: hwnd was just read from the element as a valid window handle.
            unsafe {
                let _ = SetForegroundWindow(HWND(hwnd as *mut core::ffi::c_void));
            }
            self.until_responsive(RESPONSIVE_TIMEOUT_MS);
        } else {
            // SAFETY: falls back to UIA SetFocus, matching FlaUI.
            let _ = unsafe { self.el.SetFocus() };
        }
    }

    fn focus_native(&self) {
        let hwnd = self.native_window_handle();
        if hwnd != 0 {
            let hwnd = HWND(hwnd as *mut core::ffi::c_void);
            // SAFETY: hwnd is a valid window handle read from the element.
            unsafe {
                let mut window_pid: u32 = 0;
                let window_thread = GetWindowThreadProcessId(hwnd, Some(&mut window_pid));
                let current_thread = GetCurrentThreadId();
                let _ = AttachThreadInput(current_thread, window_thread, true);
                let _ = SetFocus(Some(hwnd));
                let _ = AttachThreadInput(current_thread, window_thread, false);
            }
            self.until_responsive(RESPONSIVE_TIMEOUT_MS);
        } else {
            // SAFETY: no native window; UIA SetFocus is the only path.
            let _ = unsafe { self.el.SetFocus() };
        }
    }

    /// FlaUI `Wait.UntilResponsive(element)`: walks up to the nearest native
    /// window, sends WM_NULL with a timeout, then sleeps 20 ms.
    fn until_responsive(&self, timeout_ms: u32) -> bool {
        let mut current = Some(self.clone());
        let mut guard = 0usize;
        let hwnd = loop {
            let Some(el) = current else {
                break 0;
            };
            let h = el.native_window_handle();
            if h != 0 {
                break h;
            }
            guard += 1;
            if guard > 64 {
                break 0;
            }
            current = el.parent();
        };
        if hwnd != 0 {
            // SAFETY: hwnd is a valid native window handle; no out buffer.
            let result = unsafe {
                SendMessageTimeoutW(
                    HWND(hwnd as *mut core::ffi::c_void),
                    WM_NULL,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_NORMAL,
                    timeout_ms,
                    None,
                )
            };
            std::thread::sleep(Duration::from_millis(RESPONSIVE_SLEEP_MS));
            result.0 != 0
        } else {
            std::thread::sleep(Duration::from_millis(RESPONSIVE_SLEEP_MS));
            false
        }
    }

    /// `TryGetClickablePoint`: UIA GetClickablePoint, falling back to the
    /// bounding rectangle center.
    pub fn try_get_clickable_point(&self) -> bool {
        // SAFETY: el is live; out point initialized.
        unsafe {
            let mut point = POINT::default();
            if let Ok(ok) = self.el.GetClickablePoint(&mut point) {
                if ok.as_bool() {
                    return true;
                }
            }
        }
        // SAFETY: bounding rectangle query; center fallback matches FlaUI's
        // TryGetClickablePoint when UIA cannot provide a point.
        unsafe {
            if let Ok(rect) = self.el.CurrentBoundingRectangle() {
                if rect.right > rect.left && rect.bottom > rect.top {
                    let _center = POINT {
                        x: rect.left + (rect.right - rect.left) / 2,
                        y: rect.top + (rect.bottom - rect.top) / 2,
                    };
                    return true;
                }
            }
        }
        false
    }

    /// `Keyboard.KeyIn(RETURN)`: SendInput with VK_RETURN down then up.
    pub fn key_in_return(&self) {
        let scan = {
            // SAFETY: MapVirtualKeyW is pure lookup for VK_RETURN.
            unsafe { MapVirtualKeyW(VK_RETURN.0 as u32, MAPVK_VK_TO_VSC) as u16 }
        };
        // SAFETY: GetMessageExtraInfo returns the current thread's extra info.
        let extra = unsafe { windows::Win32::UI::WindowsAndMessaging::GetMessageExtraInfo() }.0 as usize;
        let make = |flags: u32| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(VK_RETURN.0),
                    wScan: scan,
                    dwFlags: KEYBD_EVENT_FLAGS(flags),
                    time: 0,
                    dwExtraInfo: extra,
                },
            },
        };
        let inputs = [make(0), make(KEYEVENTF_KEYUP.0)];
        // SAFETY: array of two initialized INPUT structs.
        unsafe {
            SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }
}
