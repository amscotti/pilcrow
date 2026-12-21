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
//! Installing `accessibilityFocusedUIElement` on `GPUIView` via
//! `class_addMethod` forwards focus lookup to `superview` (the content view
//! subclassed by AccessKit) and falls back to `NSView`'s own implementation
//! when that returns null. If a future GPUI revision defines the method
//! directly on `GPUIView`, `class_addMethod` returns `false` and becomes a
//! no-op.

#[cfg(target_os = "macos")]
mod imp {
    use std::ptr;
    use std::sync::Once;

    use objc2::ffi::class_addMethod;
    use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
    use objc2::{class, msg_send, sel};

    unsafe extern "C-unwind" fn accessibility_focused_ui_element(
        this: &AnyObject,
        cmd: Sel,
    ) -> *mut AnyObject {
        let superview: *mut AnyObject = unsafe { msg_send![this, superview] };
        if !superview.is_null() && !ptr::eq(superview.cast_const(), this) {
            let responds: Bool = unsafe { msg_send![superview, respondsToSelector: cmd] };
            if responds.as_bool() {
                let focused: *mut AnyObject =
                    unsafe { msg_send![superview, accessibilityFocusedUIElement] };
                if !focused.is_null() {
                    return focused;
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
            // `class_addMethod` returns false without replacing anything if
            // `GPUIView` already defines the selector directly.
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
}

#[cfg(target_os = "macos")]
pub use imp::install_focus_forwarder;

#[cfg(not(target_os = "macos"))]
pub fn install_focus_forwarder() {}
