//! Local add-ons, kept apart from app.rs so updates from upstream stay easy to merge.
//! app.rs uses three things from here: `Hold`, `custom_event` and `faded_panel`.
//!
//! 1. Hold to zoom, as in FastStone MaxView (Settings > Mouse > Left button >
//!    "Hold to Zoom 100%"): press on the image for 100% at that spot, move to look
//!    around, let go to return.
//! 2. Faint notifications, so they do not cover the picture.

use super::*;

/// The action's id in bindings::ACTIONS.
const HOLD_ZOOM: &str = "holdzoom";
/// View movement per pixel of mouse movement: 1.0 is the same distance, 2.0 twice.
const PAN_SPEED: f64 = 1.0;
/// Strength of notifications in percent (100 is upstream's look).
const NOTICE_PERCENT: u32 = 5;
/// true: fade only "Move to Photo Folder", so other notices (errors too) stay readable.
const FADE_ONLY_MOVE: bool = false;

/// The view as it was when the button went down.
pub(super) struct Hold {
    zoom: Option<f64>,
    pan: (f64, f64),
    pan_reset: bool,
    entry: Option<Entry>,
    at: Instant,
}

impl App {
    /// Sees each window event before app.rs does; true: the event is used up.
    pub(super) fn custom_event(&mut self, ev: &WindowEvent) -> bool {
        match ev {
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => self.hold_start(),
            WindowEvent::MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => self.hold_end(),
            WindowEvent::CursorMoved { position, .. } if self.hold.is_some() => self.hold_move((position.x, position.y)),
            // another window took over: the button comes up there
            WindowEvent::Focused(false) => {
                self.hold_end();
                false
            }
            _ => false,
        }
    }

    fn hold_start(&mut self) -> bool {
        // a hold still open here never got its release
        self.hold_end();
        let left = &self.cfg.mouse[0];
        if !left.on || left.action != HOLD_ZOOM {
            return false;
        }
        // every other use of the left button stays with app.rs
        if self.picker.open
            || self.modal.is_some()
            || self.show_help
            || self.right_down
            || self.resize_edge().is_some()
            || self.hit_at(self.cursor).is_some()
            || !self.on_image(self.cursor)
        {
            return false;
        }
        // the second press of a double click is app.rs's: full screen, or zoom reset
        let now = Instant::now();
        let (x, y) = self.cursor;
        if self.last_click.is_some_and(|(t, p)| now - t < Duration::from_millis(400) && (p.0 - x).abs() < 6.0 && (p.1 - y).abs() < 6.0) {
            return false;
        }
        self.last_click = Some((now, self.cursor));
        let hold = Hold {
            zoom: self.view.user_zoom,
            pan: (self.view.pan_x, self.view.pan_y),
            pan_reset: self.view.pan_reset,
            entry: self.cur_entry(),
            at: now,
        };
        // zoom_to announces "100%": keep that off the picture
        let toast = self.toast.take();
        self.zoom_to(1.0, Some(self.cursor));
        self.toast = toast;
        // whole pixels, or 100% is sampled between pixels and looks soft
        self.view.pan_x = self.view.pan_x.round();
        self.view.pan_y = self.view.pan_y.round();
        // keep the pan inside the image now, so the first move already counts
        if let Some(l) = self.layout {
            self.compute_layout(l.ww, l.wh);
        }
        self.hold = Some(hold);
        true
    }

    /// The view goes with the mouse, so the picture slides the other way.
    fn hold_move(&mut self, p: (f64, f64)) -> bool {
        // the button came up and the message went elsewhere (a menu, another window)
        if left_is_up() {
            self.hold_end();
            return false;
        }
        self.view.pan_x += ((p.0 - self.cursor.0) * PAN_SPEED).round();
        self.view.pan_y += ((p.1 - self.cursor.1) * PAN_SPEED).round();
        self.cursor = p;
        self.request_redraw();
        true
    }

    /// Return to the view from before the press; false: nothing was held.
    fn hold_end(&mut self) -> bool {
        let Some(h) = self.hold.take() else { return false };
        if self.cur_entry() == h.entry {
            self.view.user_zoom = h.zoom;
            (self.view.pan_x, self.view.pan_y) = h.pan;
            self.view.pan_reset = h.pan_reset;
        } else {
            // another picture came up while held (keys, wheel): it starts afresh
            self.view.user_zoom = if self.view.zoom_fixed { h.zoom } else { None };
            self.view.pan_reset = true;
        }
        // after a real hold, the next press is a new hold and not a double click
        if h.at.elapsed() >= Duration::from_millis(200) {
            self.last_click = None;
        }
        self.request_redraw();
        true
    }
}

impl Text {
    /// `panel` at NOTICE_PERCENT strength, so the picture shows through.
    pub(super) fn faded_panel(&mut self, c: &mut Canvas, x: f32, y: f32, lines: &[String], px: f32) {
        if FADE_ONLY_MOVE && !lines.first().is_some_and(|l| l.starts_with("Move to Photo Folder")) {
            self.panel(c, x, y, lines, px);
            return;
        }
        // Draw as usual, then blend what changed back towards what was there. Whole
        // rows, with room for letters that reach past the box.
        let h = self.panel_size(lines, px).1;
        let row = |v: f32| (v.max(0.0) as usize).min(c.h) * c.w;
        let rows = row(y - px)..row(y + h + px);
        let under = c.buf[rows.clone()].to_vec();
        self.panel(c, x, y, lines, px);
        let a = 255 * NOTICE_PERCENT.min(100) / 100;
        for (p, &u) in c.buf[rows].iter_mut().zip(&under) {
            if *p != u {
                // letters come out opaque: over frosted glass, blend them onto the
                // glass itself, or they would stay as solid shapes
                *p = if render::is_glass(u) && !render::is_glass(*p) { render::over_glass(u, *p, a) } else { render::mix(u, *p, a) };
            }
        }
    }
}
