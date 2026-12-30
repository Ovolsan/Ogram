//! Ogram's own title bar on Windows: the window has no system caption, the
//! top rows of the chat list and the chat move it, and the minimize,
//! maximize and close buttons are drawn by the app (see `CaptionButton` in
//! app.slint). Elsewhere the system frame stays.

use slint::ComponentHandle;
use slint::winit_030::{WinitWindowAccessor, winit};

use crate::{AppWindow, ui};

/// Whether this build draws its own title bar.
pub const CUSTOM: bool = cfg!(windows);

pub fn wire(window: &AppWindow) {
    window.set_custom_frame(CUSTOM);
    window.on_window_drag(|| {
        if let Some(ui) = ui() {
            ui.window().with_winit_window(|w| {
                let _ = w.drag_window();
            });
        }
    });
    window.on_window_resize(|direction| {
        use winit::window::ResizeDirection as D;
        let direction = match direction.as_str() {
            "n" => D::North,
            "s" => D::South,
            "e" => D::East,
            "w" => D::West,
            "ne" => D::NorthEast,
            "nw" => D::NorthWest,
            "se" => D::SouthEast,
            "sw" => D::SouthWest,
            _ => return,
        };
        if let Some(ui) = ui() {
            ui.window().with_winit_window(|w| {
                let _ = w.drag_resize_window(direction);
            });
        }
    });
    window.on_window_minimize(|| {
        if let Some(ui) = ui() {
            ui.window().set_minimized(true);
        }
    });
    window.on_window_toggle_max(|| {
        if let Some(ui) = ui() {
            let maximized = !ui.window().is_maximized();
            ui.window().set_maximized(maximized);
            ui.set_window_maximized(maximized);
        }
    });
    // The same as the system close button: hides to the tray or quits,
    // whatever the close handler decides.
    window.on_window_close(|| {
        if let Some(ui) = ui() {
            let _ = ui.window().dispatch_event_with_result(slint::platform::WindowEvent::CloseRequested);
        }
    });
}

/// Keeps the maximize button's icon right after Win+↑, a double click or
/// a snap: called on every resize of the window.
pub fn on_resized(window: &slint::Window) {
    if !CUSTOM {
        return;
    }
    let maximized = window.is_maximized();
    if let Some(ui) = ui()
        && ui.get_window_maximized() != maximized
    {
        ui.set_window_maximized(maximized);
    }
}
