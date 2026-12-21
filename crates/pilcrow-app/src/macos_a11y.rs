//! macOS accessibility focus forwarding for GPUI windows.
//!
//! At the pinned GPUI revision (`a923622`), `MacWindow::a11y_init` installs
//! `accesskit_macos::SubclassingAdapter::for_window`, which subclasses the
//! window's content view instead of `GPUIView` (the first responder). AppKit
//! resolves `[NSApp accessibilityFocusedUIElement]` from the first responder,
//! so macOS Speak Selection (`Option+Esc`) and other assistive clients see
//! `AXWindow` instead of the focused `AXTextArea` and fall back to speaking
//! the whole window. See `zed-industries/gpui#201`.
//!
//! In addition, `Window::new` calls `open_window` (firing `windowDidBecomeKey:`
//! while `accesskit_adapter` is still `None`) before calling `a11y_init`, so
//! AccessKit starts with `is_view_focused = false` on newly opened key windows
//! until the window loses and regains key status.
//!
//! This module:
//! 1. Installs `accessibilityFocusedUIElement` on `GPUIView` via
//!    `class_addMethod`, forwarding strictly when `superview` is an AccessKit
//!    subclass (`AccessKitSubclassOf...`) and falling back to `NSView`
//!    otherwise (or if `GPUIView` itself is already AccessKit-subclassed).
//!    Note: if a future GPUI defines the selector directly on `GPUIView`,
//!    `class_addMethod` returns `false`; if it attaches
//!    `SubclassingAdapter::new` dynamically (`AccessKitSubclassOfGPUIView`),
//!    the `is_accesskit_subclassed(this)` check keeps this forwarder out of the
//!    way.
//! 2. Calls `sync_focus_for_key_window` after window creation completes (with
//!    no `App` borrow held) to re-deliver `windowDidBecomeKey:` when the new
//!    window is already key, seeding AccessKit's `is_view_focused = true`.

#[cfg(target_os = "macos")]
mod imp {
    use std::ptr;
    use std::sync::Once;

    use objc2::ffi::class_addMethod;
    use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
    use objc2::{class, msg_send, sel};

    pub(crate) fn is_accesskit_subclass_name(name: &[u8]) -> bool {
        name.starts_with(b"AccessKitSubclassOf")
    }

    fn is_accesskit_subclassed(obj: &AnyObject) -> bool {
        let mut current: Option<&AnyClass> = Some(obj.class());
        while let Some(cls) = current {
            if is_accesskit_subclass_name(cls.name().to_bytes()) {
                return true;
            }
            current = cls.superclass();
        }
        false
    }

    unsafe extern "C-unwind" fn accessibility_focused_ui_element(
        this: &AnyObject,
        cmd: Sel,
    ) -> *mut AnyObject {
        if !is_accesskit_subclassed(this) {
            let superview: *mut AnyObject = unsafe { msg_send![this, superview] };
            if !superview.is_null()
                && !ptr::eq(superview.cast_const(), this)
                && is_accesskit_subclassed(unsafe { &*superview })
            {
                let responds: Bool = unsafe { msg_send![superview, respondsToSelector: cmd] };
                if responds.as_bool() {
                    let focused: *mut AnyObject =
                        unsafe { msg_send![superview, accessibilityFocusedUIElement] };
                    if !focused.is_null() {
                        return focused;
                    }
                }
            }
        }
        unsafe { msg_send![super(this, class!(NSView)), accessibilityFocusedUIElement] }
    }

    pub fn install_focus_forwarder() {
        static INSTALLED: Once = Once::new();
        let Some(cls) = AnyClass::get(c"GPUIView") else {
            return;
        };
        INSTALLED.call_once(|| {
            let selector = sel!(accessibilityFocusedUIElement);
            let imp: Imp = unsafe {
                std::mem::transmute::<
                    unsafe extern "C-unwind" fn(&AnyObject, Sel) -> *mut AnyObject,
                    Imp,
                >(accessibility_focused_ui_element)
            };
            let _ = unsafe {
                class_addMethod(
                    ptr::from_ref(cls).cast_mut(),
                    selector,
                    imp,
                    c"@@:".as_ptr(),
                )
            };
        });
    }

    /// Re-deliver `windowDidBecomeKey:` once `a11y_init` has run so AccessKit
    /// observes `is_view_focused = true` on a newly opened key window without
    /// waiting for the user to switch windows. Must be called on the main
    /// thread with no `App` or `Window` borrow held.
    pub fn sync_focus_for_key_window() {
        let Some(gpui_view_cls) = AnyClass::get(c"GPUIView") else {
            return;
        };
        let app: *mut AnyObject = unsafe { msg_send![class!(NSApplication), sharedApplication] };
        if app.is_null() {
            return;
        }
        let key_window: *mut AnyObject = unsafe { msg_send![app, keyWindow] };
        if key_window.is_null() {
            return;
        }
        let is_key: Bool = unsafe { msg_send![key_window, isKeyWindow] };
        if !is_key.as_bool() {
            return;
        }
        let content_view: *mut AnyObject = unsafe { msg_send![key_window, contentView] };
        if content_view.is_null() || !is_accesskit_subclassed(unsafe { &*content_view }) {
            return;
        }
        let first_responder: *mut AnyObject = unsafe { msg_send![key_window, firstResponder] };
        if first_responder.is_null() {
            return;
        }
        let is_gpui_view: Bool =
            unsafe { msg_send![first_responder, isKindOfClass: gpui_view_cls] };
        if !is_gpui_view.as_bool() {
            return;
        }
        let delegate: *mut AnyObject = unsafe { msg_send![key_window, delegate] };
        if delegate.is_null() {
            return;
        }
        let selector = sel!(windowDidBecomeKey:);
        let responds: Bool = unsafe { msg_send![delegate, respondsToSelector: selector] };
        if responds.as_bool() {
            let _: () =
                unsafe { msg_send![delegate, windowDidBecomeKey: ptr::null_mut::<AnyObject>()] };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn recognizes_accesskit_subclass_prefix() {
            assert!(is_accesskit_subclass_name(b"AccessKitSubclassOfNSView"));
            assert!(is_accesskit_subclass_name(b"AccessKitSubclassOfGPUIView"));
            assert!(!is_accesskit_subclass_name(b"NSView"));
            assert!(!is_accesskit_subclass_name(b"NSThemeFrame"));
            assert!(!is_accesskit_subclass_name(b"GPUIView"));
        }
    }
}

#[cfg(target_os = "macos")]
pub use imp::{install_focus_forwarder, sync_focus_for_key_window};

#[cfg(not(target_os = "macos"))]
pub fn install_focus_forwarder() {}

#[cfg(not(target_os = "macos"))]
pub fn sync_focus_for_key_window() {}
