//! Finger and pen.
//!
//! Slint gets touch from winit as single-finger "mouse" events, so lists scroll
//! by dragging and taps click. What is missing for a tablet is added here:
//!
//! * A long press (500 ms without moving) opens the context menu: it is sent
//!   as a right click, so every menu that opens on a right click works.
//! * Windows: the pen's barrel button is a right click; mouse messages that
//!   Windows makes up from touch are dropped (winit already gets the touch
//!   itself, so a tap would arrive twice); the system press-and-hold circle,
//!   pen flicks and tap feedback are off, so they don't fight the app.

use std::cell::RefCell;
use std::time::Duration;

use slint::platform::{PointerEventButton, WindowEvent as SlintEvent};
use slint::winit_030::{EventResult, winit};
use slint::{ComponentHandle, LogicalPosition};

use crate::AppWindow;

/// How long a finger or pen rests before it counts as a long press.
const LONG_PRESS: Duration = Duration::from_millis(500);
/// How far it may wander meanwhile, in logical pixels.
const SLOP: f64 = 10.0;

/// The contact that may turn into a long press.
struct Press {
    id: u64,
    /// Where it went down, in logical pixels.
    start: (f64, f64),
    /// The menu was opened for it: the rest of the contact is swallowed.
    fired: bool,
}

#[derive(Default)]
struct State {
    press: Option<Press>,
    /// Contacts on the screen now.
    down: usize,
    ui: Option<slint::Weak<AppWindow>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static TIMER: slint::Timer = slint::Timer::default();
}

/// The module "Палец и перо" (Settings → Modules); off gives the plain
/// behaviour of the original Oxigram.
static ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn enabled() -> bool {
    ENABLED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Turns the module on or off at once (the press-and-hold circle of
/// Windows follows after a restart).
pub fn set_enabled(on: bool) {
    ENABLED.store(on, std::sync::atomic::Ordering::Relaxed);
    if !on {
        cancel();
        set_touch_input(false);
    }
}

/// Remembers the window and switches off the system's own touch gestures.
pub fn init(ui: &AppWindow) {
    STATE.with(|s| s.borrow_mut().ui = Some(ui.as_weak()));
    let on = crate::with_app(|app| app.settings.mod_touch).unwrap_or(true);
    set_enabled(on);
    #[cfg(windows)]
    if on {
        windows_input::init(ui);
    }
}

/// Opens the context menu at `pos` (logical pixels) as a right click would.
fn right_click(window: &slint::Window, pos: LogicalPosition) {
    // Ends the left press of the touch first: the bubble under the finger is
    // not clicked when it lifts, and a list does not keep scrolling.
    window.dispatch_event(SlintEvent::PointerExited);
    window.dispatch_event(SlintEvent::PointerMoved { position: pos });
    window.dispatch_event(SlintEvent::PointerPressed { position: pos, button: PointerEventButton::Right });
    window.dispatch_event(SlintEvent::PointerReleased { position: pos, button: PointerEventButton::Right });
}

fn cancel() {
    TIMER.with(|t| t.stop());
}

/// Called for every winit window event (see tray.rs).
/// Lists pan by drag only while the last input was a finger or a pen; the
/// mouse selects text and drags instead (`Input.touch` in app.slint).
pub fn set_touch_input(on: bool) {
    if on && !enabled() {
        return;
    }
    if let Some(ui) = crate::ui() {
        let input = ui.global::<crate::Input>();
        if input.get_touch() != on {
            input.set_touch(on);
        }
    }
}

pub fn on_event(window: &slint::Window, event: &winit::event::WindowEvent) -> EventResult {
    let winit::event::WindowEvent::Touch(touch) = event else {
        return EventResult::Propagate;
    };
    if !enabled() {
        return EventResult::Propagate;
    }
    if touch.phase == winit::event::TouchPhase::Started {
        set_touch_input(true);
    }
    let scale = f64::from(window.scale_factor());
    let pos = (touch.location.x / scale, touch.location.y / scale);
    use winit::event::TouchPhase;
    match touch.phase {
        TouchPhase::Started => {
            let first = STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.down += 1;
                if s.down == 1 {
                    s.press = Some(Press { id: touch.id, start: pos, fired: false });
                    true
                } else {
                    // Two fingers: a pinch or a scroll, not a long press.
                    s.press = None;
                    false
                }
            });
            if first {
                let id = touch.id;
                TIMER.with(|t| {
                    t.start(slint::TimerMode::SingleShot, LONG_PRESS, move || fire(id));
                });
            } else {
                cancel();
            }
            EventResult::Propagate
        }
        TouchPhase::Moved => {
            let fired = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let Some(press) = s.press.as_mut().filter(|p| p.id == touch.id) else {
                    return false;
                };
                if press.fired {
                    return true;
                }
                let (dx, dy) = (pos.0 - press.start.0, pos.1 - press.start.1);
                if dx * dx + dy * dy > SLOP * SLOP {
                    s.press = None;
                    cancel();
                }
                false
            });
            // After the menu opened, moving the finger must not scroll or drag.
            if fired { EventResult::PreventDefault } else { EventResult::Propagate }
        }
        TouchPhase::Ended | TouchPhase::Cancelled => {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.down = s.down.saturating_sub(1);
                if s.press.as_ref().is_some_and(|p| p.id == touch.id) {
                    s.press = None;
                }
            });
            cancel();
            // The release still goes to Slint, which tracks the finger; the
            // press it belongs to was already ended by `right_click`.
            EventResult::Propagate
        }
    }
}

/// The long-press timer ran out: open the menu where the contact rests.
fn fire(id: u64) {
    let Some((ui, pos)) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let press = s.press.as_mut().filter(|p| p.id == id && !p.fired)?;
        press.fired = true;
        let pos = press.start;
        Some((s.ui.clone()?, pos))
    }) else {
        return;
    };
    if let Some(ui) = ui.upgrade() {
        crate::passcode::touch();
        right_click(ui.window(), LogicalPosition::new(pos.0 as f32, pos.1 as f32));
    }
}

/// The winit event loop, with the Windows message hook installed.
pub fn event_loop_builder<T: 'static>() -> winit::event_loop::EventLoopBuilder<T> {
    #[allow(unused_mut)]
    let mut builder = winit::event_loop::EventLoop::<T>::with_user_event();
    #[cfg(windows)]
    {
        use winit::platform::windows::EventLoopBuilderExtWindows;
        builder.with_msg_hook(windows_input::msg_hook);
    }
    builder
}

#[cfg(windows)]
mod windows_input {
    use std::cell::Cell;
    use std::ffi::c_void;

    use slint::winit_030::{WinitWindowAccessor, winit};
    use slint::{ComponentHandle, LogicalPosition};
    use windows::Win32::Foundation::{HANDLE, HWND};
    use windows::Win32::UI::Input::Pointer::GetPointerType;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageExtraInfo, MSG, PT_PEN, SetPropW, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
        WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_POINTERDOWN, WM_POINTERUP, WM_POINTERUPDATE,
        WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP,
    };
    use windows::core::w;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use super::STATE;

    /// Mouse messages made up by Windows from touch or pen carry this
    /// signature in their extra info (MI_WP_SIGNATURE).
    const MI_WP_SIGNATURE: u32 = 0xFF51_5700;
    const SIGNATURE_MASK: u32 = 0xFFFF_FF00;
    /// HIWORD flag of WM_POINTER* wParam: the second button (pen barrel).
    const POINTER_MESSAGE_FLAG_SECONDBUTTON: u32 = 0x0020;
    /// TABLET_DISABLE_PRESSANDHOLD | PENTAPFEEDBACK | PENBARRELFEEDBACK | FLICKS
    /// | FLICKFALLBACKKEYS.
    const TABLET_FLAGS: usize = 0x0000_0001 | 0x0000_0008 | 0x0000_0010 | 0x0001_0000 | 0x0010_0000;

    thread_local! {
        /// The pen contact whose barrel button turned it into a right click.
        static BARREL: Cell<Option<u32>> = const { Cell::new(None) };
    }

    pub fn init(ui: &crate::AppWindow) {
        let hwnd = ui.window().with_winit_window(|w| match w.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => Some(HWND(h.hwnd.get() as *mut c_void)),
            _ => None,
        });
        if let Some(Some(hwnd)) = hwnd {
            // SAFETY: a live window of this thread; the value is a flag set.
            unsafe {
                let _ = SetPropW(hwnd, w!("MicrosoftTabletPenServiceProperty"), Some(HANDLE(TABLET_FLAGS as *mut c_void)));
            }
        }
    }

    /// Called by winit for every message before it is dispatched; `true` drops it.
    pub fn msg_hook(msg: *const c_void) -> bool {
        // SAFETY: winit passes a pointer to the MSG it just peeked.
        let msg = unsafe { &*(msg as *const MSG) };
        if !super::enabled() {
            return false;
        }
        match msg.message {
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONUP
            | WM_RBUTTONDBLCLK | WM_MBUTTONDOWN | WM_MBUTTONUP => {
                // SAFETY: plain query about the message just retrieved.
                let extra = unsafe { GetMessageExtraInfo() }.0 as u32;
                // From a finger or a pen: winit already has it as touch.
                extra & SIGNATURE_MASK == MI_WP_SIGNATURE
            }
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP => pen_barrel(msg),
            _ => false,
        }
    }

    /// The pen's barrel button: a right click where the pen touches.
    fn pen_barrel(msg: &MSG) -> bool {
        let wparam = msg.wParam.0 as u32;
        let id = wparam & 0xFFFF;
        let flags = wparam >> 16;
        if BARREL.with(Cell::get) == Some(id) {
            if msg.message == WM_POINTERUP {
                BARREL.with(|b| b.set(None));
            }
            return true;
        }
        if msg.message != WM_POINTERDOWN || flags & POINTER_MESSAGE_FLAG_SECONDBUTTON == 0 {
            return false;
        }
        let mut kind = Default::default();
        // SAFETY: the id comes from the message being handled.
        if unsafe { GetPointerType(id, &mut kind) }.is_err() || kind != PT_PEN {
            return false;
        }
        BARREL.with(|b| b.set(Some(id)));
        // Screen coordinates in pixels.
        let lparam = msg.lParam.0 as u32;
        let (sx, sy) = (f64::from(lparam as u16 as i16), f64::from((lparam >> 16) as u16 as i16));
        // Not from inside the hook: winit is between two messages.
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            let Some(ui) = STATE.with(|s| s.borrow().ui.clone()).and_then(|w| w.upgrade()) else {
                return;
            };
            let window = ui.window();
            let Some(Ok(origin)) = window.with_winit_window(|w| w.inner_position()) else {
                return;
            };
            let scale = f64::from(window.scale_factor());
            let pos = LogicalPosition::new(
                ((sx - f64::from(origin.x)) / scale) as f32,
                ((sy - f64::from(origin.y)) / scale) as f32,
            );
            crate::passcode::touch();
            super::right_click(window, pos);
        });
        true
    }
}
