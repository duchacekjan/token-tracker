//! Native tracking for the hover handle when the widget is not the active app.

use std::{
    cell::{Cell, RefCell},
    sync::atomic::{AtomicBool, Ordering},
};

use objc2::{define_class, msg_send, rc::Retained, AnyThread, DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSCursor, NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow};
use objc2_foundation::{MainThreadMarker, NSObject, NSPoint, NSRect, NSSize};
use tauri::WebviewWindow;

#[derive(Default)]
struct CursorState {
    inside: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = CursorState]
    #[name = "TokenTrackerWidgetCursor"]
    struct WidgetCursor;

    impl WidgetCursor {
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.ivars().inside.set(true);
            Self::show_hand();
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, _event: &NSEvent) {
            self.ivars().inside.set(true);
            Self::show_hand();
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.ivars().inside.set(false);
            Self::reset_hand();
        }
    }
);

impl WidgetCursor {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(CursorState::default());
        // NSObject's init has no additional requirements.
        unsafe { msg_send![super(this), init] }
    }

    fn show_hand() {
        if NSEvent::pressedMouseButtons() == 0 {
            NSCursor::openHandCursor().set();
        }
    }

    fn reset_hand() {
        if NSEvent::pressedMouseButtons() == 0
            && Retained::as_ptr(&NSCursor::currentCursor())
                == Retained::as_ptr(&NSCursor::openHandCursor())
        {
            NSCursor::arrowCursor().set();
        }
    }
}

struct Tracking {
    view: Retained<NSView>,
    window: Retained<NSWindow>,
    area: Retained<NSTrackingArea>,
    owner: Retained<WidgetCursor>,
    accepted_mouse_moves: bool,
}

thread_local! {
    static TRACKING: RefCell<Option<Tracking>> = const { RefCell::new(None) };
}
static ENABLED: AtomicBool = AtomicBool::new(false);

fn handle_rect(bounds: NSRect, flipped: bool) -> NSRect {
    // CSS card starts 10 points from the left; its 194-point width contains
    // a 72 x 14 handle, two points below the top edge.
    let x = bounds.origin.x + 10.0 + (194.0 - 72.0) / 2.0;
    let y = if flipped {
        bounds.origin.y + 2.0
    } else {
        bounds.origin.y + bounds.size.height - 2.0 - 14.0
    };
    NSRect::new(NSPoint::new(x, y), NSSize::new(72.0, 14.0))
}

/// Tauri invokes this closure on the main thread, where AppKit owns the view.
pub fn set_enabled(window: &WebviewWindow, enabled: bool) {
    ENABLED.store(enabled, Ordering::SeqCst);
    let _ = window.with_webview(move |webview| {
        if ENABLED.load(Ordering::SeqCst) != enabled {
            return;
        }
        TRACKING.with(|tracking| {
            if let Some(previous) = tracking.borrow_mut().take() {
                previous.view.removeTrackingArea(&previous.area);
                previous
                    .window
                    .setAcceptsMouseMovedEvents(previous.accepted_mouse_moves);
                if previous.owner.ivars().inside.get() {
                    WidgetCursor::reset_hand();
                }
            }
            if !enabled {
                return;
            }

            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            // Tauri provides the live WKWebView, an NSView subclass, on this thread.
            let Some(view) = (unsafe { Retained::retain(webview.inner().cast::<NSView>()) }) else {
                return;
            };
            let Some(native_window) =
                (unsafe { Retained::retain(webview.ns_window().cast::<NSWindow>()) })
            else {
                return;
            };
            let accepted_mouse_moves = native_window.acceptsMouseMovedEvents();
            native_window.setAcceptsMouseMovedEvents(true);
            let owner = WidgetCursor::new(mtm);
            let options = NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::MouseMoved
                | NSTrackingAreaOptions::ActiveAlways;
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(),
                    handle_rect(view.bounds(), view.isFlipped()),
                    options,
                    Some(&owner),
                    None,
                )
            };
            view.addTrackingArea(&area);
            *tracking.borrow_mut() = Some(Tracking {
                view,
                window: native_window,
                area,
                owner,
                accepted_mouse_moves,
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_rect_respects_view_orientation_and_origin() {
        let bounds = NSRect::new(NSPoint::new(5.0, 7.0), NSSize::new(204.0, 100.0));
        assert_eq!(
            handle_rect(bounds, true),
            NSRect::new(NSPoint::new(76.0, 9.0), NSSize::new(72.0, 14.0))
        );
        assert_eq!(
            handle_rect(bounds, false),
            NSRect::new(NSPoint::new(76.0, 91.0), NSSize::new(72.0, 14.0))
        );
    }
}
