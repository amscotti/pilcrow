"""Accessibility gate: the page must be a real editable text control.

This test talks to the platform accessibility API, not the test driver. It is
opt-in in the local suite because macOS requires Accessibility permission for
the Python process. CI enables it after ``xa11y/setup-a11y``; a failure there is
a release blocker.
"""

from __future__ import annotations

import os
import sys
import time

import pytest

try:
    import xa11y
except Exception as exc:  # noqa: BLE001 - optional dependency
    if os.environ.get("PILCROW_E2E_REQUIRE", "").strip().lower() in {"1", "true", "yes", "on"}:
        pytest.fail(
            f"xa11y is required for the accessibility gate: {type(exc).__name__}: {exc}",
            pytrace=False,
        )
    pytest.skip(f"xa11y is not installed: {type(exc).__name__}: {exc}")

ENABLED = os.environ.get("PILCROW_E2E_A11Y", "").strip().lower() in {
    "1",
    "true",
    "yes",
    "on",
}

pytestmark = [
    pytest.mark.a11y,
    pytest.mark.skipif(
        not ENABLED,
        reason="set PILCROW_E2E_A11Y=1 to run the platform accessibility test",
    ),
]


def _note_role(tree: dict) -> str | None:
    if tree.get("name") == "Note":
        return tree.get("role")
    for child in tree.get("children", []):
        found = _note_role(child)
        if found:
            return found
    return None


def _wait_value(locator, expected: str, timeout: float = 15.0) -> str:
    deadline = time.monotonic() + timeout
    value = ""
    while time.monotonic() < deadline:
        value = locator.element().value or ""
        if value == expected:
            return value
        time.sleep(0.05)
    return value


def test_the_page_is_editable_through_the_accessibility_tree(pilcrow, xa11y_app) -> None:
    xa11y.set_default_timeout(15.0)
    deadline = time.monotonic() + 20.0
    windows = []
    role = None
    tree = {}
    while time.monotonic() < deadline and role is None:
        windows = xa11y_app.windows()
        if windows:
            tree = windows[0].tree()
            role = _note_role(tree)
        if role is None:
            time.sleep(0.1)
    assert windows, "the app exposed no accessibility window"
    assert role, f"no note control in the accessibility tree: {tree}"

    note = xa11y_app.locator(f'{role}[name="Note"]')
    note.wait_visible()
    # Accessibility text insertion is delivered to the active window. The
    # driver launch may leave another app frontmost on macOS, so activate the
    # note window and wait for the editor to report focus before typing.
    windows[0].activate()
    deadline = time.monotonic() + 15.0
    while time.monotonic() < deadline:
        status = pilcrow.status()
        if status.get("focused") is True:
            break
        time.sleep(0.05)
    else:
        pytest.fail(f"the note editor never reported focus: {pilcrow.status()}")
    text = pilcrow.text()
    deadline = time.monotonic() + 15.0
    while time.monotonic() < deadline and note.element().value != text:
        time.sleep(0.05)
    assert note.element().value == text, "the accessibility value diverged from the file"

    # SetTextSelection: select a word and verify the driver sees the same range.
    start = text.index("Pilcrow")
    end = start + len("Pilcrow")
    byte_start = len(text[:start].encode("utf-8"))
    byte_end = len(text[:end].encode("utf-8"))
    note.select_text(start, end)
    deadline = time.monotonic() + 15.0
    while time.monotonic() < deadline:
        selection = pilcrow.selection()
        if selection.get("start") == byte_start and selection.get("end") == byte_end:
            break
        time.sleep(0.05)
    else:
        pytest.fail(
            f"SetTextSelection did not reach the document: {pilcrow.selection()}"
        )

    # The selected word must be the one replaced. Neither the macOS AccessKit
    # adapter nor the Linux AT-SPI bridge at the pinned GPUI revision exposes
    # the selected-text insertion action to xa11y, so drive real keystrokes
    # after the accessibility selection. SetTextSelection and SetValue remain
    # direct tree actions.
    expected = text[:start] + "X" + text[end:]
    xa11y.input_sim().type_text("X")
    assert _wait_value(note, expected) == expected
    pilcrow.expect_text(expected)

    # SetValue replaces the whole document and resets the caret. The macOS
    # AccessKit adapter accepts it; the Linux AT-SPI bridge does not expose a
    # writable text value, so that platform uses select-all and real typing.
    if sys.platform == "darwin":
        note.set_value("fresh text")
    else:
        xa11y.input_sim().chord("a", held=["Ctrl"])
        xa11y.input_sim().type_text("fresh text")
    assert _wait_value(note, "fresh text") == "fresh text"
    pilcrow.expect_text("fresh text")


def _macos_focused_role_and_selection(pid: int) -> tuple[str | None, str | None]:
    """Query kAXFocusedUIElementAttribute directly, matching Speak Selection."""
    import ctypes

    app_services = ctypes.CDLL(
        "/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices"
    )
    cf = ctypes.CDLL(
        "/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation"
    )
    k_utf8 = 0x08000100

    app_services.AXUIElementCreateApplication.argtypes = [ctypes.c_int]
    app_services.AXUIElementCreateApplication.restype = ctypes.c_void_p
    app_services.AXUIElementCopyAttributeValue.argtypes = [
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.POINTER(ctypes.c_void_p),
    ]
    app_services.AXUIElementCopyAttributeValue.restype = ctypes.c_int
    cf.CFStringCreateWithCString.argtypes = [
        ctypes.c_void_p,
        ctypes.c_char_p,
        ctypes.c_uint32,
    ]
    cf.CFStringCreateWithCString.restype = ctypes.c_void_p
    cf.CFStringGetLength.argtypes = [ctypes.c_void_p]
    cf.CFStringGetLength.restype = ctypes.c_ssize_t
    cf.CFStringGetMaximumSizeForEncoding.argtypes = [
        ctypes.c_ssize_t,
        ctypes.c_uint32,
    ]
    cf.CFStringGetMaximumSizeForEncoding.restype = ctypes.c_ssize_t
    cf.CFStringGetCString.argtypes = [
        ctypes.c_void_p,
        ctypes.c_char_p,
        ctypes.c_ssize_t,
        ctypes.c_uint32,
    ]
    cf.CFStringGetCString.restype = ctypes.c_ubyte
    cf.CFGetTypeID.argtypes = [ctypes.c_void_p]
    cf.CFGetTypeID.restype = ctypes.c_ulong
    cf.CFStringGetTypeID.argtypes = []
    cf.CFStringGetTypeID.restype = ctypes.c_ulong
    cf.CFRelease.argtypes = [ctypes.c_void_p]
    cf.CFRelease.restype = None

    def cf_to_str(ref: int | None) -> str | None:
        if not ref or cf.CFGetTypeID(ref) != cf.CFStringGetTypeID():
            return None
        size = cf.CFStringGetMaximumSizeForEncoding(cf.CFStringGetLength(ref), k_utf8) + 1
        buf = ctypes.create_string_buffer(size)
        if not cf.CFStringGetCString(ref, buf, size, k_utf8):
            return None
        return buf.value.decode("utf-8")

    def copy_attr(elem: int, name: bytes) -> int | None:
        key = cf.CFStringCreateWithCString(None, name, k_utf8)
        if not key:
            return None
        try:
            out = ctypes.c_void_p()
            err = app_services.AXUIElementCopyAttributeValue(elem, key, ctypes.byref(out))
            if err != 0 or not out.value:
                return None
            return out.value
        finally:
            cf.CFRelease(key)

    app_ref = app_services.AXUIElementCreateApplication(pid)
    if not app_ref:
        return (None, None)
    try:
        focused = copy_attr(app_ref, b"AXFocusedUIElement")
        if not focused:
            return (None, None)
        try:
            role_ref = copy_attr(focused, b"AXRole")
            sel_ref = copy_attr(focused, b"AXSelectedText")
            try:
                return (cf_to_str(role_ref), cf_to_str(sel_ref))
            finally:
                if role_ref:
                    cf.CFRelease(role_ref)
                if sel_ref:
                    cf.CFRelease(sel_ref)
        finally:
            cf.CFRelease(focused)
    finally:
        cf.CFRelease(app_ref)


@pytest.mark.skipif(sys.platform != "darwin", reason="macOS AXFocusedUIElement check")
def test_macos_focused_element_exposes_selected_text(pilcrow, xa11y_app) -> None:
    xa11y.set_default_timeout(15.0)
    deadline = time.monotonic() + 20.0
    role = None
    windows = []
    while time.monotonic() < deadline and role is None:
        windows = xa11y_app.windows()
        if windows:
            role = _note_role(windows[0].tree())
        if role is None:
            time.sleep(0.1)
    assert windows and role
    note = xa11y_app.locator(f'{role}[name="Note"]')
    note.wait_visible()
    windows[0].activate()
    deadline = time.monotonic() + 15.0
    while time.monotonic() < deadline and pilcrow.status().get("focused") is not True:
        time.sleep(0.05)

    text = pilcrow.text()
    start = text.index("Pilcrow")
    end = start + len("Pilcrow")
    note.select_text(start, end)

    deadline = time.monotonic() + 10.0
    last = (None, None)
    while time.monotonic() < deadline:
        last = _macos_focused_role_and_selection(pilcrow.pid)
        if last == ("AXTextArea", "Pilcrow"):
            break
        time.sleep(0.05)
    else:
        pytest.fail(
            f"AXFocusedUIElement did not report AXTextArea with selected text: {last!r}"
        )

    # Open a brand-new key window via Cmd+N and verify AccessKit focus is seeded
    # without switching away and back to another window.
    pilcrow.chord("cmd-n")
    deadline = time.monotonic() + 10.0
    while time.monotonic() < deadline and len(xa11y_app.windows()) < 2:
        time.sleep(0.05)
    assert len(xa11y_app.windows()) >= 2, "Cmd+N did not open a second window"
    # Wait briefly for the new window to become key and receive focus.
    time.sleep(0.3)
    xa11y.input_sim().type_text("hello world")
    xa11y.input_sim().chord("ArrowLeft", held=["Shift", "Alt"])
    deadline = time.monotonic() + 10.0
    last_new = (None, None)
    while time.monotonic() < deadline:
        last_new = _macos_focused_role_and_selection(pilcrow.pid)
        if last_new == ("AXTextArea", "world"):
            return
        time.sleep(0.05)
    pytest.fail(
        f"fresh Cmd+N window AXFocusedUIElement did not report AXTextArea with selected text: {last_new!r}"
    )
