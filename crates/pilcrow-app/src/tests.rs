use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{AnyWindowHandle, EntityInputHandler, TestAppContext, VisualTestContext};

use super::*;

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let base = std::env::temp_dir();
        loop {
            let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!(
                "pilcrow-app-test-{}-{}-{id}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|duration| duration.as_nanos())
                    .unwrap_or_default()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("could not create {}: {error}", path.display()),
            }
        }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn finish_open(
    cx: &mut TestAppContext,
    task: Task<Option<WindowHandle<NoteWindow>>>,
) -> WindowHandle<NoteWindow> {
    let slot = std::rc::Rc::new(Cell::new(None));
    let slot_out = slot.clone();
    cx.spawn(async move |_| {
        slot_out.set(task.await);
    })
    .detach();
    cx.run_until_parked();
    slot.take().expect("open a Pilcrow note window")
}

fn finish_open_visual(
    cx: &mut VisualTestContext,
    task: Task<Option<WindowHandle<NoteWindow>>>,
) -> WindowHandle<NoteWindow> {
    let slot = std::rc::Rc::new(Cell::new(None));
    let slot_out = slot.clone();
    cx.cx
        .spawn(async move |_| {
            slot_out.set(task.await);
        })
        .detach();
    cx.run_until_parked();
    slot.take().expect("open a Pilcrow note window")
}

fn open_window(
    cx: &mut TestAppContext,
    text: &str,
    path: Option<PathBuf>,
    identity: Option<PathBuf>,
) -> WindowHandle<NoteWindow> {
    let disk = path
        .as_deref()
        .and_then(|path| file::stamp(path).ok().flatten());
    let text = text.to_owned();
    let task = cx.update(|cx| {
        install(cx);
        open_note_window(cx, text, path, identity, disk, None, None, false, None)
    });
    finish_open(cx, task)
}

#[gpui::test]
fn title_and_dirty_are_derived_from_the_path_and_revision(cx: &mut TestAppContext) {
    let window = open_window(cx, "# A real heading\n\nbody", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    assert_eq!(
        note.read_with(&cx, |note, cx| note.title(cx)),
        "A real heading"
    );
    assert!(!note.read_with(&cx, |note, cx| note.is_dirty(cx)));
    assert_eq!(
        note.read_with(&cx, |note, cx| note.window_title(cx)),
        "A real heading"
    );

    cx.simulate_input("x");
    assert!(
        note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "typing must make the note dirty"
    );
    assert_eq!(
        note.read_with(&cx, |note, cx| note.title(cx)),
        "x# A real heading",
        "typing at the start changes the first meaningful line"
    );
    assert!(
        note.read_with(&cx, |note, cx| note.window_title(cx))
            .ends_with(" — Edited"),
        "the window title carries the edited marker"
    );
    assert_eq!(
        cx.window_title().as_deref(),
        Some("x# A real heading — Edited"),
        "render pushes the derived title to the platform"
    );

    let path = PathBuf::from("/tmp/research notes.md");
    let titled = cx.update(|_window, cx| {
        open_note_window(
            cx,
            "body text".to_owned(),
            Some(path),
            None,
            None,
            None,
            None,
            false,
            None,
        )
    });
    let titled = finish_open_visual(&mut cx, titled);
    let titled = titled.root(&mut cx).expect("titled note root");
    assert_eq!(
        titled.read_with(&cx, |note, cx| note.title(cx)),
        "research notes",
        "a note with a path takes its filename stem"
    );

    let untitled = cx.update(|_window, cx| {
        open_note_window(cx, String::new(), None, None, None, None, None, false, None)
    });
    let untitled = finish_open_visual(&mut cx, untitled);
    let untitled = untitled.root(&mut cx).expect("untitled note root");
    assert_eq!(
        untitled.read_with(&cx, |note, cx| note.title(cx)),
        "Untitled"
    );
}

#[test]
fn title_skips_frontmatter_rules_and_blank_lines() {
    assert_eq!(note_title("# A short note\n\nbody", None), "A short note");
    assert_eq!(note_title("\n---\n\nbody", None), "body");
    assert_eq!(
        note_title("---\ntitle: Private\n---\n\n# A real heading", None),
        "A real heading"
    );
    assert_eq!(note_title("#nope first", None), "#nope first");
    assert_eq!(note_title("", None), "Untitled");
}

#[test]
fn startup_without_a_path_is_an_empty_untitled_note() {
    let note = initial_note_from(None);
    assert_eq!(note.text, "");
    assert_eq!(note.path, None);
    assert_eq!(note.identity, None);
    assert_eq!(note.disk, None);
    assert_eq!(note.failed_path, None);
    assert_eq!(note.error, None);
}

#[test]
fn startup_reads_the_configured_note() {
    let dir = TempDir::new();
    let path = dir.join("Launch.md");
    file::write_atomic(&path, b"# Launch\n\nbody").expect("fixture");

    let note = initial_note_from(Some(path.clone()));
    assert_eq!(note.text, "# Launch\n\nbody");
    assert_eq!(note.path, Some(path.clone()));
    assert_eq!(note.identity, file::identity(&path).ok());
    assert!(
        note.disk.is_some(),
        "the launch read keeps its on-disk stamp"
    );
    assert_eq!(note.failed_path, None);
    assert_eq!(note.error, None);
}

#[test]
fn startup_failures_do_not_pretend_the_note_was_empty() {
    let dir = TempDir::new();
    let missing = dir.join("missing.md");
    let note = initial_note_from(Some(missing.clone()));
    assert_eq!(note.text, "");
    assert_eq!(
        note.path, None,
        "an unreadable path is not adopted for saving"
    );
    assert_eq!(
        note.failed_path, None,
        "a missing file may be created by Save As"
    );
    let error = note.error.expect("missing file is visible");
    assert!(error.contains("Could not open"), "{error}");
    assert!(error.contains("missing.md"), "{error}");

    let invalid = dir.join("invalid.md");
    fs::write(&invalid, [0xff, 0xfe]).expect("fixture");
    let note = initial_note_from(Some(invalid.clone()));
    assert_eq!(note.text, "");
    assert_eq!(note.path, None);
    assert_eq!(note.failed_path, Some(invalid));
    assert!(
        note.error
            .expect("invalid UTF-8 is visible")
            .contains("UTF-8"),
        "the invalid encoding is named"
    );
}

#[gpui::test]
fn new_note_opens_a_blank_window_with_no_path(cx: &mut TestAppContext) {
    let first = open_window(cx, "existing", None, None);
    let first_id = AnyWindowHandle::from(first).window_id();
    let mut cx = VisualTestContext::from_window(first.into(), cx);

    let chord = if cfg!(target_os = "macos") {
        "cmd-n"
    } else {
        "ctrl-n"
    };
    cx.simulate_keystrokes(chord);

    let windows = cx.read(|cx| cx.windows());
    assert_eq!(windows.len(), 2, "New note opens another window");
    let opened = windows
        .into_iter()
        .find(|handle| handle.window_id() != first_id)
        .expect("the new note window");
    let (text, path, title, dirty) = opened
        .read::<NoteWindow, _, _>(&cx, |note, cx| {
            let note = note.read(cx);
            (
                note.editor().read(cx).text().to_owned(),
                note.path().map(Path::to_path_buf),
                note.title(cx),
                note.is_dirty(cx),
            )
        })
        .expect("read the new note");
    assert_eq!(text, "");
    assert_eq!(path, None);
    assert_eq!(title, "Untitled");
    assert!(!dirty);
}

#[gpui::test]
fn save_writes_the_snapshot_and_marks_the_note_clean(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("note.md");
    file::write_atomic(&path, b"hello").expect("fixture");
    let identity = file::identity(&path).expect("identity");

    let window = open_window(cx, "hello", Some(path.clone()), Some(identity));
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("!");
    assert!(note.read_with(&cx, |note, cx| note.is_dirty(cx)));

    let save = if cfg!(target_os = "macos") {
        "cmd-s"
    } else {
        "ctrl-s"
    };
    cx.simulate_keystrokes(save);

    assert!(
        !note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "a successful save must derive clean"
    );
    assert_eq!(
        note.read_with(&cx, |note, _| note.error().map(str::to_owned)),
        None
    );
    assert!(
        note.read_with(&cx, |note, _| note.disk_state().is_some()),
        "save records the disk stamp"
    );

    let (saved, _) = file::read(&path).expect("read saved note");
    assert_eq!(saved, "!hello");
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).text().to_owned()),
        saved
    );
}

#[gpui::test]
fn a_failed_save_keeps_the_note_dirty_and_shows_the_error(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("missing").join("note.md");
    let window = open_window(cx, "hello", Some(path.clone()), None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("!");
    cx.dispatch_action(Save);

    assert!(
        note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "a failed write must never mark the note clean"
    );
    let error = note
        .read_with(&cx, |note, _| note.error().map(str::to_owned))
        .expect("the failure is visible");
    assert!(error.contains("Could not save"), "{error}");
    assert!(!path.exists());
}

#[gpui::test]
fn open_reads_a_fixture_and_opens_a_new_window(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("fixture.md");
    file::write_atomic(&path, b"# Fixture\n\ntext from disk\n").expect("fixture");

    let first = open_window(cx, "", None, None);
    let mut cx = VisualTestContext::from_window(first.into(), cx);
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);

    cx.dispatch_action(Open);
    assert!(cx.did_prompt_for_paths(), "Open must ask for a note");
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    cx.run_until_parked();

    let windows = cx.read(|cx| cx.windows());
    assert_eq!(windows.len(), 2, "opening a different note adds a window");
    let opened = windows
        .into_iter()
        .find(|handle| handle.window_id() != first.window_id())
        .expect("the new note window");

    let (text, title, note_path, error) = opened
        .read::<NoteWindow, _, _>(&cx, |note, cx| {
            let note = note.read(cx);
            (
                note.editor().read(cx).text().to_owned(),
                note.title(cx),
                note.path().map(Path::to_path_buf),
                note.error().map(str::to_owned),
            )
        })
        .expect("read opened note");
    assert_eq!(text, "# Fixture\n\ntext from disk\n");
    assert_eq!(title, "fixture");
    assert_eq!(note_path, Some(path));
    assert_eq!(error, None);
}

#[gpui::test]
fn opening_the_same_path_raises_the_existing_window(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("same.md");
    file::write_atomic(&path, b"same note").expect("fixture");
    let identity = file::identity(&path).expect("identity");

    let first = open_window(cx, "same note", Some(path.clone()), Some(identity));
    let mut cx = VisualTestContext::from_window(first.into(), cx);

    cx.dispatch_action(Open);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    cx.run_until_parked();

    assert_eq!(
        cx.read(|cx| cx.windows().len()),
        1,
        "a canonical path must not open twice"
    );
}

#[gpui::test]
fn save_without_a_path_prompts_and_adopts_the_chosen_path(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let destination = dir.join("saved note.md");

    let window = open_window(cx, "hello", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("!");
    cx.dispatch_action(Save);
    assert!(
        cx.did_prompt_for_new_path(),
        "an untitled note must ask where to save"
    );

    cx.simulate_new_path_selection(|_directory| Some(destination.clone()));
    cx.run_until_parked();

    let (saved, _) = file::read(&destination).expect("read saved note");
    assert_eq!(saved, "!hello");
    assert!(
        !note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "adopting a new path still marks the written revision clean"
    );
    assert_eq!(
        note.read_with(&cx, |note, _| note.path().map(Path::to_path_buf)),
        Some(destination)
    );
    assert_eq!(note.read_with(&cx, |note, cx| note.title(cx)), "saved note");
    assert_eq!(
        note.read_with(&cx, |note, _| note.error().map(str::to_owned)),
        None
    );
}

#[gpui::test]
fn a_save_during_adoption_lands_on_the_adopted_path(cx: &mut TestAppContext) {
    // the single pending slot must not lose a plain Save whose path is
    // about to change. It is retargeted to the adopted path instead.
    let dir = TempDir::new();
    let destination = dir.join("adopted.md");

    let window = open_window(cx, "hello", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("!");
    cx.dispatch_action(Save);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_directory| Some(destination.clone()));
    // The adopting write is queued or in flight now. Type more and save
    // again before anything is parked: the second Save must not write to a
    // stale path or vanish.
    cx.simulate_input("?");
    cx.dispatch_action(Save);
    cx.run_until_parked();

    let (saved, _) = file::read(&destination).expect("read adopted note");
    assert_eq!(saved, "!?hello");
    assert_eq!(
        note.read_with(&cx, |note, _| note.path().map(Path::to_path_buf)),
        Some(destination)
    );
    assert!(
        !note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "the retargeted save must leave the note clean"
    );
}

#[gpui::test]
fn a_replaced_pending_adoption_releases_its_reservation(cx: &mut TestAppContext) {
    // the other half of latest-intent-wins. A pending Save As replaced
    // by a newer one (Save with no path prompts again) must free the first
    // destination's reservation instead of wedging it forever.
    let dir = TempDir::new();
    let first = dir.join("first.md");
    let second = dir.join("second.md");
    file::write_atomic(&first, b"").expect("fixture first");
    file::write_atomic(&second, b"").expect("fixture second");
    let first_identity = file::identity(&first).expect("first identity");
    let second_identity = file::identity(&second).expect("second identity");

    let window = open_window(cx, "hello", None, None);
    let handle: AnyWindowHandle = window.into();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.update(|_window, cx| {
        assert!(reserve_open(cx, &first_identity, handle));
        assert!(reserve_open(cx, &second_identity, handle));
        note.update(cx, |note, cx| {
            note.queue_save(
                cx,
                SaveRequest::adopting(first.clone(), first_identity.clone(), handle, None),
            );
            note.queue_save(
                cx,
                SaveRequest::adopting(second.clone(), second_identity.clone(), handle, None),
            );
        });
        assert_eq!(
            lookup_open(cx, &first_identity),
            None,
            "the replaced adoption kept its reservation"
        );
        assert_eq!(lookup_open(cx, &second_identity), Some(handle));
    });
    let pending_path = note.read_with(&cx, |note, _| {
        note.save
            .pending
            .as_ref()
            .map(|pending| pending.path.clone())
    });
    assert_eq!(pending_path, Some(second));
}

#[gpui::test]
fn save_as_refuses_a_path_already_open_in_another_window(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("shared.md");
    file::write_atomic(&path, b"first note").expect("fixture");
    let identity = file::identity(&path).expect("identity");

    let first = open_window(cx, "first note", Some(path.clone()), Some(identity));
    let mut cx = VisualTestContext::from_window(first.into(), cx);

    let second = cx.update(|_window, cx| {
        open_note_window(cx, String::new(), None, None, None, None, None, false, None)
    });
    let second = finish_open_visual(&mut cx, second);
    let second_handle: AnyWindowHandle = second.into();
    let second = second.root(&mut cx).expect("second note root");
    cx.cx.simulate_input(second_handle, "second note");
    cx.cx.dispatch_action(second_handle, Save);
    assert!(cx.did_prompt_for_new_path());

    cx.simulate_new_path_selection(|_directory| Some(path.clone()));
    cx.run_until_parked();

    assert_eq!(
        second.read_with(&cx, |note, _| note.path().map(Path::to_path_buf)),
        None,
        "the untitled note must not adopt another window's path"
    );
    assert!(second.read_with(&cx, |note, cx| note.is_dirty(cx)));
    let error = second
        .read_with(&cx, |note, _| note.error().map(str::to_owned))
        .expect("the conflict is visible");
    assert!(error.contains("already open"), "{error}");

    let (text, _) = file::read(&path).expect("first note still readable");
    assert_eq!(text, "first note");
}

fn open_window_with_disk(
    cx: &mut TestAppContext,
    text: &str,
    path: &Path,
) -> WindowHandle<NoteWindow> {
    let identity = file::identity(path).expect("identity");
    let disk = file::stamp(path).expect("stat").expect("fixture exists");
    let text = text.to_owned();
    let task = cx.update(|cx| {
        install(cx);
        open_note_window(
            cx,
            text,
            Some(path.to_path_buf()),
            Some(identity),
            Some(disk),
            None,
            None,
            false,
            None,
        )
    });
    finish_open(cx, task)
}

#[gpui::test]
fn undoing_back_to_the_saved_text_is_clean(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("undo.md");
    file::write_atomic(&path, b"hello").expect("fixture");

    let window = open_window_with_disk(cx, "hello", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("!");
    assert!(note.read_with(&cx, |note, cx| note.is_dirty(cx)));

    let undo = if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    };
    cx.simulate_keystrokes(undo);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).text().to_owned()),
        "hello"
    );
    assert!(
        !note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "undoing back to the saved bytes must derive clean"
    );
}

#[gpui::test]
fn retyping_the_saved_bytes_is_clean_and_reordering_lines_is_dirty(cx: &mut TestAppContext) {
    // Dirty is decided by the incremental content hash, confirmed by bytes:
    // returning to the exact saved bytes is clean however the person got
    // there, and the same lines in a different order still count as edited
    // even though their per-line hashes sum to the saved value.
    let dir = TempDir::new();
    let path = dir.join("dirty-hash.md");
    file::write_atomic(&path, b"alpha\nbeta\n").expect("fixture");

    let window = open_window_with_disk(cx, "alpha\nbeta\n", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("x");
    assert!(note.read_with(&cx, |note, cx| note.is_dirty(cx)));
    cx.simulate_keystrokes("backspace");
    assert!(
        !note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "deleting back to the saved bytes must be clean"
    );

    cx.update(|_window, cx| {
        note.update(cx, |note, cx| {
            note.editor().update(cx, |editor, cx| {
                editor.replace_document("beta\nalpha\n", cx)
            });
        });
    });
    assert!(
        note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "the same lines in a different order are different bytes"
    );
}

#[gpui::test]
fn dirty_tracking_stays_exact_on_a_long_note(cx: &mut TestAppContext) {
    // Perf fixture: the incremental content hash must answer dirty exactly
    // at scale — typed-then-deleted returns to clean without a full compare
    // disguising an error either way.
    let mut text = String::new();
    for paragraph in 0..1_000 {
        text.push_str(&format!("para{paragraph}"));
        for _ in 1..100 {
            text.push_str(" word");
        }
        text.push_str("\n\n");
    }
    let dir = TempDir::new();
    let path = dir.join("long.md");
    file::write_atomic(&path, text.as_bytes()).expect("fixture");

    let window = open_window_with_disk(cx, &text, &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");
    assert!(!note.read_with(&cx, |note, cx| note.is_dirty(cx)));

    cx.simulate_input("x");
    assert!(note.read_with(&cx, |note, cx| note.is_dirty(cx)));
    cx.simulate_keystrokes("backspace");
    assert!(
        !note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "deleting back to the saved bytes of a long note must be clean"
    );
}

#[gpui::test]
fn an_external_edit_is_not_overwritten_without_a_second_save(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("conflict.md");
    file::write_atomic(&path, b"hello").expect("fixture");

    let window = open_window_with_disk(cx, "hello", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("!");
    file::write_atomic(&path, b"someone else").expect("external edit");

    let save = if cfg!(target_os = "macos") {
        "cmd-s"
    } else {
        "ctrl-s"
    };
    cx.simulate_keystrokes(save);
    cx.run_until_parked();

    let error = note
        .read_with(&cx, |note, _| note.error().map(str::to_owned))
        .expect("the conflict is visible");
    assert!(error.contains("changed on disk"), "{error}");
    assert!(
        note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "a refused save must leave the note dirty"
    );
    let (on_disk, _) = file::read(&path).expect("read external text");
    assert_eq!(on_disk, "someone else", "the external edit was overwritten");

    // The explicit second Save is the overwrite path.
    cx.simulate_keystrokes(save);
    cx.run_until_parked();
    let (on_disk, _) = file::read(&path).expect("read overwritten text");
    assert_eq!(on_disk, "!hello");
    assert!(
        !note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "the overwrite did not mark the note clean"
    );
    assert_eq!(
        note.read_with(&cx, |note, _| note.error().map(str::to_owned)),
        None
    );
}

#[gpui::test]
fn saving_commits_a_live_composition_instead_of_writing_preedit(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("ime.md");
    file::write_atomic(&path, b"abc").expect("fixture");

    let window = open_window_with_disk(cx, "abc", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");
    let editor = note.read_with(&cx, |note, _| note.editor().clone());

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(3..3, window, cx);
            editor.replace_and_mark_text_in_range(Some(3..3), "に", Some(1..1), window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "abcに"
    );

    let save = if cfg!(target_os = "macos") {
        "cmd-s"
    } else {
        "ctrl-s"
    };
    cx.simulate_keystrokes(save);
    cx.run_until_parked();

    let (on_disk, _) = file::read(&path).expect("read saved note");
    assert_eq!(
        on_disk, "abcに",
        "save wrote a preedit or failed to commit the composition"
    );
    assert!(
        !note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "the committed composition should be clean after saving"
    );
}

#[gpui::test]
fn closing_a_dirty_note_finishes_its_save_before_removing_the_window(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("close.md");
    file::write_atomic(&path, b"hello").expect("fixture");

    let window = open_window_with_disk(cx, "hello", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("!");
    let allowed = cx.update(|window, cx| note.update(cx, |note, cx| note.should_close(window, cx)));
    assert!(!allowed, "a dirty note must not close immediately");

    cx.run_until_parked();
    let (on_disk, _) = file::read(&path).expect("read saved note");
    assert_eq!(on_disk, "!hello", "closing lost the save");
    assert_eq!(
        cx.read(|cx| cx.windows().len()),
        0,
        "the window stayed open after its save landed"
    );
}

#[gpui::test]
fn quitting_writes_a_save_that_was_still_queued(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("quit.md");
    file::write_atomic(&path, b"hello").expect("fixture");

    let window = open_window_with_disk(cx, "hello", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("!");
    // A second explicit Save waiting behind an in-flight write has no guard of
    // its own. It must still be written by the quit flush.
    cx.update(|_window, cx| {
        note.update(cx, |note, cx| {
            note.queue_save(cx, SaveRequest::new(path.clone(), note.disk));
        });
    });

    // Hold the tracker open briefly so quit has to wait for something.
    let gate = save::SaveGuard::begin();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(75));
        drop(gate);
    });
    assert!(save::pending() >= 1);

    cx.quit();

    let (saved, _) = file::read(&path).expect("read after quit");
    assert_eq!(saved, "!hello", "quitting lost a queued save");
}

#[gpui::test]
fn a_clean_note_has_no_quit_work(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("clean.md");
    file::write_atomic(&path, b"hello").expect("fixture");

    let window = open_window_with_disk(cx, "hello", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    let snapshot = cx
        .update(|window, cx| note.update(cx, |note, cx| note.quit_snapshot(window, cx)))
        .expect("a saved note is checked for disk changes at quit");
    assert!(!snapshot.dirty);
    assert!(!snapshot.needs_write);
    assert!(
        !snapshot.disk_changed(),
        "an unchanged note needs no recovery copy"
    );
    assert_eq!(snapshot.journal(), (None, false));
}

#[gpui::test]
fn closing_a_clean_note_after_the_file_vanishes_recreates_it(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("vanished.md");
    file::write_atomic(&path, b"hello").expect("fixture");

    let window = open_window_with_disk(cx, "hello", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    fs::remove_file(&path).expect("external delete");
    let allowed = cx.update(|window, cx| note.update(cx, |note, cx| note.should_close(window, cx)));
    assert!(!allowed);
    cx.run_until_parked();
    assert_eq!(
        cx.read(|cx| cx.windows().len()),
        1,
        "Close must not overwrite an external change without a Save"
    );
    assert!(note.read_with(&cx, |note, _| note.error.is_some()));

    // An explicit Save is the confirmation; it recreates the missing note.
    let save = if cfg!(target_os = "macos") {
        "cmd-s"
    } else {
        "ctrl-s"
    };
    cx.simulate_keystrokes(save);
    cx.run_until_parked();
    let (saved, _) = file::read(&path).expect("recreated note");
    assert_eq!(saved, "hello");

    let allowed = cx.update(|window, cx| note.update(cx, |note, cx| note.should_close(window, cx)));
    assert!(!allowed);
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 0);
}

#[gpui::test]
fn an_unreadable_path_stays_protected_after_an_unrelated_save_as(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let broken = dir.join("broken.md");
    let original = [0xff, 0xfe, 0x00, 0x41];
    fs::write(&broken, original).expect("fixture");
    let initial = initial_note_from(Some(broken.clone()));

    let window = cx.update(|cx| {
        install(cx);
        open_note_window(
            cx,
            String::new(),
            None,
            None,
            None,
            initial.failed_path,
            None,
            false,
            initial.error,
        )
    });
    let window = finish_open(cx, window);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    let good = dir.join("good.md");
    cx.dispatch_action(Save);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(good.clone()));
    cx.run_until_parked();
    assert!(good.exists(), "the unrelated Save As did not land");

    cx.dispatch_action(SaveAs);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(broken.clone()));
    cx.run_until_parked();

    assert_eq!(
        fs::read(&broken).expect("unreadable file survives"),
        original,
        "a later Save As replaced the unreadable note"
    );
    let message = note
        .read_with(&cx, |note, _| note.error().map(str::to_owned))
        .expect("the refusal is visible");
    assert!(message.contains("refusing to replace"), "{message}");
}

#[gpui::test]
fn a_conflict_overwrite_is_bound_to_the_version_the_person_saw(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("bound.md");
    file::write_atomic(&path, b"hello").expect("fixture");

    let window = open_window_with_disk(cx, "hello", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");
    let save = if cfg!(target_os = "macos") {
        "cmd-s"
    } else {
        "ctrl-s"
    };

    cx.simulate_input("!");
    file::write_atomic(&path, b"theirs-one").expect("external edit one");
    cx.simulate_keystrokes(save);
    cx.run_until_parked();

    // A second external edit after the warning must not be silently replaced
    // by the retry: the permit is bound to the version the person saw.
    file::write_atomic(&path, b"theirs-two").expect("external edit two");
    cx.simulate_keystrokes(save);
    cx.run_until_parked();
    let (on_disk, _) = file::read(&path).expect("read");
    assert_eq!(
        on_disk, "theirs-two",
        "the retry overwrote an edit made after the conflict warning"
    );
    assert!(note.read_with(&cx, |note, _| note.conflict));

    // The third Save is now bound to theirs-two and is allowed to replace it.
    cx.simulate_keystrokes(save);
    cx.run_until_parked();
    let (on_disk, _) = file::read(&path).expect("read");
    assert_eq!(on_disk, "!hello");
    assert!(!note.read_with(&cx, |note, cx| note.is_dirty(cx)));
}

#[gpui::test]
fn editing_after_a_conflict_requires_a_new_warning(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("edit-after-conflict.md");
    file::write_atomic(&path, b"hello").expect("fixture");

    let window = open_window_with_disk(cx, "hello", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");
    let save = if cfg!(target_os = "macos") {
        "cmd-s"
    } else {
        "ctrl-s"
    };

    cx.simulate_input("!");
    file::write_atomic(&path, b"theirs").expect("external edit");
    cx.simulate_keystrokes(save);
    cx.run_until_parked();
    assert!(note.read_with(&cx, |note, _| note.conflict));

    // The conflict revision is invalidated by this edit, so the next Save
    // checks the disk again instead of using the old permit.
    cx.simulate_input("?");
    cx.simulate_keystrokes(save);
    cx.run_until_parked();
    let (on_disk, _) = file::read(&path).expect("read");
    assert_eq!(
        on_disk, "theirs",
        "the edited text overwrote the external edit"
    );
}

#[gpui::test]
fn a_clean_buffer_can_overwrite_after_the_conflict_warning(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("clean-conflict.md");
    file::write_atomic(&path, b"hello").expect("fixture");

    let window = open_window_with_disk(cx, "hello", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    file::write_atomic(&path, b"theirs").expect("external edit");
    let save = if cfg!(target_os = "macos") {
        "cmd-s"
    } else {
        "ctrl-s"
    };
    cx.simulate_keystrokes(save);
    cx.run_until_parked();
    assert!(note.read_with(&cx, |note, _| note.conflict));

    // The buffer is clean, so the second Save must actually write it rather
    // than skip as "unchanged against the conflict stamp".
    cx.simulate_keystrokes(save);
    cx.run_until_parked();
    let (on_disk, _) = file::read(&path).expect("read");
    assert_eq!(on_disk, "hello", "the clean retry was skipped");
    assert!(!note.read_with(&cx, |note, _| note.conflict));
    assert_eq!(
        note.read_with(&cx, |note, _| note.error().map(str::to_owned)),
        None
    );
}

#[gpui::test]
fn a_clean_note_whose_file_vanished_still_has_quit_work(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("quit-vanished.md");
    file::write_atomic(&path, b"hello").expect("fixture");

    let window = open_window_with_disk(cx, "hello", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    fs::remove_file(&path).expect("external delete");
    let snapshot =
        cx.update(|window, cx| note.update(cx, |note, cx| note.quit_snapshot(window, cx)));
    let snapshot = snapshot.expect("a missing file needs a recovery copy at quit");
    assert!(snapshot.disk_changed(), "the clean note looked unchanged");
    assert!(
        !snapshot.needs_write,
        "quit must not recreate the file silently"
    );
}

#[test]
fn the_quit_task_recovers_a_clean_note_changed_on_disk_without_rewriting_it() {
    let dir = TempDir::new();
    let path = dir.join("clean-changed.md");
    let root = dir.join("data");
    fs::write(&path, b"hello").expect("fixture");
    let disk = file::stamp(&path).expect("stat").expect("fixture exists");
    fs::write(&path, b"theirs").expect("external edit");

    finish_quit(vec![QuitWork {
        snapshot: QuitSnapshot {
            path: Some(path.clone()),
            draft_id: None,
            data_root: root.clone(),
            text: Arc::from("hello"),
            disk: Some(disk),
            dirty: false,
            needs_write: false,
            active: None,
            title: "clean-changed".to_owned(),
        },
        journal: None,
    }]);

    assert_eq!(fs::read(&path).expect("target"), b"theirs");
    let recovery = fs::read_dir(root.join("recovery"))
        .expect("recovery directory")
        .filter_map(Result::ok)
        .find(|entry| entry.path().is_file())
        .expect("a clean changed note keeps a recovery copy");
    assert_eq!(fs::read(recovery.path()).expect("recovery"), b"hello");
}

#[gpui::test]
fn appearance_cycles_through_auto_light_and_dark(cx: &mut TestAppContext) {
    let window = open_window(cx, "hello", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    let light = pilcrow_ui::theme::light();
    let dark = pilcrow_ui::theme::dark();
    assert_eq!(
        note.read_with(&cx, |note, _| note.tokens().paper),
        light.paper,
        "a new test window starts light through Auto"
    );

    // Auto -> Light keeps the same page, then Light -> Dark changes it.
    cx.dispatch_action(CycleAppearance);
    cx.dispatch_action(CycleAppearance);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens().paper),
        dark.paper,
        "the editor did not receive the dark tokens"
    );
    assert_eq!(
        cx.update(|_window, cx| prefs::current_for_test(cx).appearance),
        prefs::Appearance::Dark
    );

    cx.dispatch_action(CycleAppearance);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens().paper),
        light.paper,
        "Auto did not resolve back to the light window"
    );
}

#[gpui::test]
fn high_contrast_toggles_the_page_tokens(cx: &mut TestAppContext) {
    let window = open_window(cx, "hello", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.dispatch_action(ToggleHighContrast);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens()),
        pilcrow_ui::theme::light_high_contrast(),
        "the editor did not receive the high-contrast tokens"
    );
    assert_eq!(
        cx.update(|_window, cx| prefs::current_for_test(cx).contrast),
        prefs::Contrast::High
    );

    cx.dispatch_action(ToggleHighContrast);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens()),
        pilcrow_ui::theme::light(),
        "toggling back did not restore the standard tokens"
    );
}

#[gpui::test]
fn the_menu_bar_exposes_file_edit_format_and_view(cx: &mut TestAppContext) {
    cx.update(install);
    let menus = cx.update(|cx| cx.get_menus()).expect("menus");
    let names = menus
        .iter()
        .map(|menu| menu.name.to_string())
        .collect::<Vec<_>>();
    assert!(names.contains(&"File".to_owned()), "{names:?}");
    assert!(names.contains(&"Format".to_owned()), "{names:?}");
    assert!(names.contains(&"View".to_owned()), "{names:?}");
}

fn appearance_item_checked(cx: &mut TestAppContext, label: &str) -> bool {
    cx.update(|cx| {
        cx.get_menus()
            .expect("menus")
            .into_iter()
            .find(|menu| menu.name == "View")
            .and_then(|menu| {
                menu.items.into_iter().find_map(|item| match item {
                    gpui::MenuItem::Submenu(menu) if menu.name == "Appearance" => {
                        menu.items.into_iter().find_map(|item| match item {
                            gpui::MenuItem::Action { name, checked, .. } if name == label => {
                                Some(checked)
                            }
                            _ => None,
                        })
                    }
                    _ => None,
                })
            })
            .unwrap_or(false)
    })
}

fn theme_item_checked(cx: &mut TestAppContext, label: &str) -> bool {
    cx.update(|cx| {
        cx.get_menus()
            .expect("menus")
            .into_iter()
            .find(|menu| menu.name == "View")
            .and_then(|menu| {
                menu.items.into_iter().find_map(|item| match item {
                    gpui::MenuItem::Submenu(menu) if menu.name == "Theme" => {
                        menu.items.into_iter().find_map(|item| match item {
                            gpui::MenuItem::Action { name, checked, .. } if name == label => {
                                Some(checked)
                            }
                            _ => None,
                        })
                    }
                    _ => None,
                })
            })
            .unwrap_or(false)
    })
}

#[gpui::test]
fn theme_and_appearance_are_orthogonal_and_menu_is_checked(cx: &mut TestAppContext) {
    let window = open_window(cx, "hello", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    // Verify Theme submenu sits directly next to Appearance under View.
    let view_submenus = cx.update(|_window, cx| {
        cx.get_menus()
            .expect("menus")
            .into_iter()
            .find(|menu| menu.name == "View")
            .expect("View menu")
            .items
            .into_iter()
            .filter_map(|item| match item {
                gpui::MenuItem::Submenu(menu) => Some(menu.name.to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
    });
    let theme_idx = view_submenus
        .iter()
        .position(|name| name == "Theme")
        .expect("Theme submenu under View");
    let appearance_idx = view_submenus
        .iter()
        .position(|name| name == "Appearance")
        .expect("Appearance submenu under View");
    assert_eq!(
        theme_idx.abs_diff(appearance_idx),
        1,
        "Theme should sit next to Appearance under View: {view_submenus:?}"
    );
    assert!(theme_item_checked(&mut cx, "Pilcrow"));

    // Pick Dark first, then switch themes: appearance stays Dark.
    cx.dispatch_action(AppearanceDark);
    cx.dispatch_action(ThemeSepia);
    assert_eq!(
        cx.update(|_window, cx| prefs::current_for_test(cx).appearance),
        prefs::Appearance::Dark
    );
    assert_eq!(
        cx.update(|_window, cx| prefs::current_for_test(cx).theme),
        prefs::Theme::Sepia
    );
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens()),
        pilcrow_ui::theme::sepia_dark()
    );
    assert!(theme_item_checked(&mut cx, "Sepia"));
    assert!(!theme_item_checked(&mut cx, "Pilcrow"));

    // Switch back to Light: theme stays Sepia.
    cx.dispatch_action(AppearanceLight);
    assert_eq!(
        cx.update(|_window, cx| prefs::current_for_test(cx).theme),
        prefs::Theme::Sepia
    );
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens()),
        pilcrow_ui::theme::sepia_light()
    );

    // High contrast overrides the chosen theme, and turning it off restores it.
    cx.dispatch_action(ToggleHighContrast);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens()),
        pilcrow_ui::theme::light_high_contrast()
    );
    cx.dispatch_action(ToggleHighContrast);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens()),
        pilcrow_ui::theme::sepia_light()
    );

    // Switching across the remaining themes resolves the matching light tokens.
    cx.dispatch_action(ThemePaper);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens()),
        pilcrow_ui::theme::paper_light()
    );
    cx.dispatch_action(ThemeInk);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens()),
        pilcrow_ui::theme::ink_light()
    );
    cx.dispatch_action(ThemeForest);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens()),
        pilcrow_ui::theme::forest_light()
    );
    cx.dispatch_action(ThemeDusk);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens()),
        pilcrow_ui::theme::dusk_light()
    );
    cx.dispatch_action(ThemePilcrow);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).tokens()),
        pilcrow_ui::theme::light()
    );
}

#[gpui::test]
fn appearance_menu_checkmarks_follow_the_choice(cx: &mut TestAppContext) {
    let window = open_window(cx, "hello", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    assert!(appearance_item_checked(&mut cx, "Follow System"));
    assert!(!appearance_item_checked(&mut cx, "Dark"));

    cx.dispatch_action(CycleAppearance);
    assert!(appearance_item_checked(&mut cx, "Light"));
    cx.dispatch_action(CycleAppearance);
    assert!(appearance_item_checked(&mut cx, "Dark"));
    assert!(!appearance_item_checked(&mut cx, "Light"));
}

fn edit_item_checked(cx: &mut TestAppContext, label: &str) -> bool {
    cx.update(|cx| {
        cx.get_menus()
            .expect("menus")
            .into_iter()
            .find(|menu| menu.name == "Edit")
            .and_then(|menu| {
                menu.items.into_iter().find_map(|item| match item {
                    gpui::MenuItem::Action { name, checked, .. } if name == label => Some(checked),
                    _ => None,
                })
            })
            .unwrap_or(false)
    })
}

#[gpui::test]
fn spellcheck_toggle_updates_editor_prefs_and_menu_checkmark(cx: &mut TestAppContext) {
    let window = open_window(cx, "teh word", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    assert!(edit_item_checked(&mut cx, "Check Spelling"));
    assert!(cx.update(|_window, cx| prefs::current_for_test(cx).spellcheck));
    assert!(note.read_with(&cx, |note, cx| note.editor().read(cx).spellcheck_enabled()));

    cx.dispatch_action(ToggleSpellcheck);
    assert!(!edit_item_checked(&mut cx, "Check Spelling"));
    assert!(!cx.update(|_window, cx| prefs::current_for_test(cx).spellcheck));
    assert!(!note.read_with(&cx, |note, cx| note.editor().read(cx).spellcheck_enabled()));

    cx.dispatch_action(ToggleSpellcheck);
    assert!(edit_item_checked(&mut cx, "Check Spelling"));
    assert!(cx.update(|_window, cx| prefs::current_for_test(cx).spellcheck));
    assert!(note.read_with(&cx, |note, cx| note.editor().read(cx).spellcheck_enabled()));
}

#[gpui::test]
fn appearance_icon_toggle_cycles_and_has_distinct_svgs(cx: &mut TestAppContext) {
    let auto_svg = appearance_icon_svg(prefs::Appearance::Auto);
    let light_svg = appearance_icon_svg(prefs::Appearance::Light);
    let dark_svg = appearance_icon_svg(prefs::Appearance::Dark);
    assert_ne!(auto_svg, light_svg);
    assert_ne!(light_svg, dark_svg);
    assert_ne!(auto_svg, dark_svg);
    for icon in [auto_svg, light_svg, dark_svg] {
        assert!(icon.starts_with(b"<svg "));
        assert!(icon.ends_with(b"</svg>"));
    }

    let window = open_window(cx, "hello", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.run_until_parked();
    let tokens =
        cx.update(|window, cx| prefs::tokens(prefs::current_for_test(cx), window.appearance()));
    for appearance in [
        prefs::Appearance::Auto,
        prefs::Appearance::Light,
        prefs::Appearance::Dark,
    ] {
        let mut icon = appearance_icon(appearance, tokens);
        // `Svg::paint` skips emitting a monochrome sprite unless `style.text.color`
        // is set directly on the `Svg` element.
        assert_eq!(
            icon.style().text.color,
            Some(tokens.dim),
            "appearance icon {appearance:?} has no direct text_color and would paint nothing"
        );
    }
    let toggle = cx
        .debug_bounds("appearance-toggle")
        .expect("appearance icon toggle bounds");
    assert_eq!(
        cx.update(|_window, cx| prefs::current_for_test(cx).appearance),
        prefs::Appearance::Auto
    );
    cx.simulate_click(toggle.center(), gpui::Modifiers::default());
    assert_eq!(
        cx.update(|_window, cx| prefs::current_for_test(cx).appearance),
        prefs::Appearance::Light
    );
    cx.simulate_click(toggle.center(), gpui::Modifiers::default());
    assert_eq!(
        cx.update(|_window, cx| prefs::current_for_test(cx).appearance),
        prefs::Appearance::Dark
    );
    cx.simulate_click(toggle.center(), gpui::Modifiers::default());
    assert_eq!(
        cx.update(|_window, cx| prefs::current_for_test(cx).appearance),
        prefs::Appearance::Auto
    );
}

#[gpui::test]
fn autosave_writes_after_the_typing_pause(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("autosave.md");
    file::write_atomic(&path, b"hello").expect("fixture");

    let window = open_window_with_disk(cx, "hello", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("!");
    let (before, _) = file::read(&path).expect("read before autosave");
    assert_eq!(before, "hello", "autosave wrote in the typing frame");

    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(1600));
    cx.run_until_parked();

    let (after, _) = file::read(&path).expect("read after autosave");
    assert_eq!(after, "!hello");
    assert!(
        !note.read_with(&cx, |note, cx| note.is_dirty(cx)),
        "a successful autosave must mark the written revision clean"
    );
}

#[gpui::test]
fn autosave_refuses_to_overwrite_an_external_edit(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("autosave-conflict.md");
    file::write_atomic(&path, b"hello").expect("fixture");

    let window = open_window_with_disk(cx, "hello", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("!");
    file::write_atomic(&path, b"theirs").expect("external edit");
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(1600));
    cx.run_until_parked();

    let (on_disk, _) = file::read(&path).expect("read");
    assert_eq!(on_disk, "theirs", "autosave overwrote an external edit");
    assert!(note.read_with(&cx, |note, cx| note.is_dirty(cx)));
    assert!(note.read_with(&cx, |note, _| note.error.is_some()));
}

fn open_window_in_root(
    cx: &mut TestAppContext,
    root: &Path,
    text: &str,
) -> WindowHandle<NoteWindow> {
    let text = text.to_owned();
    let task = cx.update(|cx| {
        cx.set_global(AppDataRoot(root.to_path_buf()));
        install(cx);
        open_note_window(cx, text, None, None, None, None, None, false, None)
    });
    finish_open(cx, task)
}

#[gpui::test]
fn untitled_notes_write_a_draft_after_the_pause(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let root = dir.join("data");
    let window = open_window_in_root(cx, &root, "");
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("hello draft");
    assert!(
        drafts::list_from(&root).is_empty(),
        "the draft was written in the typing frame"
    );
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(700));
    cx.run_until_parked();

    let saved = drafts::list_from(&root);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].text, "hello draft");
    assert!(note.read_with(&cx, |note, cx| note.is_dirty(cx)));
}

#[gpui::test]
fn save_as_removes_the_untitled_draft(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let root = dir.join("data");
    let destination = dir.join("saved.md");
    let window = open_window_in_root(cx, &root, "");
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_input("draft words");

    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(700));
    cx.run_until_parked();
    assert_eq!(drafts::list_from(&root).len(), 1);

    cx.dispatch_action(Save);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(destination.clone()));
    cx.run_until_parked();
    assert!(
        drafts::list_from(&root).is_empty(),
        "saved draft was not removed"
    );
    assert_eq!(
        file::read(&destination).expect("saved note").0,
        "draft words"
    );
}

#[gpui::test]
fn startup_recovers_drafts_as_dirty_untitled_notes(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let root = dir.join("data");
    let id = drafts::new_id();
    drafts::save_to(&root, &id, "recovered words").expect("draft fixture");

    cx.update(|cx| {
        cx.set_global(AppDataRoot(root.clone()));
        install(cx);
        recover_drafts(cx);
    });
    cx.run_until_parked();
    let windows = cx.read(|cx| cx.windows());
    assert_eq!(windows.len(), 1);
    let (text, dirty, recovered, draft_id) = windows[0]
        .read::<NoteWindow, _, _>(cx, |note, cx| {
            let note = note.read(cx);
            (
                note.editor.read(cx).text().to_owned(),
                note.is_dirty(cx),
                note.recovered,
                note.draft_id.clone(),
            )
        })
        .expect("recovered note");
    assert_eq!(text, "recovered words");
    assert!(dirty, "a recovered draft must not look saved");
    assert!(recovered);
    assert_eq!(draft_id, Some(id));
}

#[gpui::test]
fn continuous_typing_still_hits_the_autosave_deadline(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("bounded.md");
    file::write_atomic(&path, b"start").expect("fixture");
    let window = open_window_with_disk(cx, "start", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);

    for _ in 0..6 {
        cx.simulate_input("a");
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(1000));
        cx.run_until_parked();
    }
    let (saved, _) = file::read(&path).expect("read after continuous typing");
    assert_ne!(
        saved, "start",
        "continuous typing never reached the autosave deadline"
    );
}

#[gpui::test]
fn quitting_an_untitled_note_keeps_a_draft(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let root = dir.join("data");
    let window = open_window_in_root(cx, &root, "");
    let mut cx = VisualTestContext::from_window(window.into(), cx);

    cx.simulate_input("kept through quit");
    cx.quit();

    let drafts = drafts::list_from(&root);
    assert_eq!(drafts.len(), 1, "quit did not keep the untitled draft");
    assert_eq!(drafts[0].text, "kept through quit");
}

#[gpui::test]
fn session_restores_windows_and_view_state(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let root = dir.join("data");
    let first = dir.join("first.md");
    let second = dir.join("second.md");
    file::write_atomic(&first, b"first words").expect("first");
    file::write_atomic(&second, b"second words").expect("second");
    let saved = session::Session {
        windows: vec![
            session::SavedWindow {
                path: first.clone(),
                caret: 5,
                anchor: Some(2),
                scroll: 9.0,
                reading: true,
                focus: true,
                focus_sentence: false,
                typewriter: false,
                frame: Some(session::SavedFrame {
                    x: 40.0,
                    y: 30.0,
                    width: 900.0,
                    height: 600.0,
                }),
                maximized: false,
            },
            session::SavedWindow {
                path: second.clone(),
                ..session::SavedWindow::default()
            },
            session::SavedWindow {
                path: first.clone(),
                ..session::SavedWindow::default()
            },
        ],
        recent: vec![second.clone(), first.clone()],
    };
    session::save(&root, &saved).expect("save session");

    cx.update(|cx| {
        cx.set_global(AppDataRoot(root.clone()));
        install(cx);
        assert_eq!(restore_session(cx), 2);
    });
    cx.run_until_parked();
    let windows = cx.read(|cx| cx.windows());
    assert_eq!(windows.len(), 2);
    let restored = windows[0]
        .read::<NoteWindow, _, _>(cx, |note, cx| {
            let note = note.read(cx);
            (
                note.editor.read(cx).text().to_owned(),
                note.editor.read(cx).view_state(),
            )
        })
        .expect("first window");
    assert_eq!(restored.0, "first words");
    assert_eq!(restored.1.0, 5);
    assert_eq!(restored.1.1, Some(2));
    assert!(restored.1.3, "reading mode was not restored");

    // The saved frame is where the window actually opened.
    let opened_bounds = windows[0]
        .update(cx, |_note, window, _cx| window.window_bounds())
        .expect("first window bounds");
    let gpui::WindowBounds::Windowed(opened_bounds) = opened_bounds else {
        panic!("restored window is not windowed: {opened_bounds:?}");
    };
    assert_eq!(opened_bounds.origin.x, px(40.0));
    assert_eq!(opened_bounds.origin.y, px(30.0));
    assert_eq!(opened_bounds.size.width, px(900.0));
    assert_eq!(opened_bounds.size.height, px(600.0));

    cx.update(persist_session);
    let reloaded = session::load(&root);
    assert_eq!(reloaded.windows.len(), 2);
    assert_eq!(reloaded.windows[0].path, first);
    assert_eq!(
        reloaded.windows[0].frame,
        Some(session::SavedFrame {
            x: 40.0,
            y: 30.0,
            width: 900.0,
            height: 600.0,
        }),
        "persist did not capture the restored frame"
    );
    assert_eq!(reloaded.windows[1].path, second);
    assert_eq!(reloaded.recent[0], second);
}

#[gpui::test]
fn recent_notes_are_deduped_and_offer_a_menu_action(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let root = dir.join("data");
    let note = dir.join("note.md");
    cx.update(|cx| {
        cx.set_global(AppDataRoot(root.clone()));
        install(cx);
        remember_recent(cx, &note);
        remember_recent(cx, &note);
        assert_eq!(current_recent(cx), vec![note.clone()]);
        assert!(!recent_menu_labels(cx).is_empty());
    });
}

#[gpui::test]
fn copy_as_html_puts_a_standalone_document_on_the_clipboard(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("copy.md");
    file::write_atomic(&path, b"# Heading\n\nBody with *style*.").expect("fixture");
    let window = open_window_with_disk(cx, "# Heading\n\nBody with *style*.", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.dispatch_action(CopyHtml);
    let html = cx
        .update(|_, cx| cx.read_from_clipboard())
        .and_then(|item| item.text())
        .expect("clipboard html");
    assert!(html.starts_with("<!doctype html>"));
    assert!(html.contains("<h1>Heading</h1>"));
    assert!(html.contains("<p>Body with <em>style</em>.</p>"));
}

#[gpui::test]
fn export_html_writes_a_file_without_changing_the_note(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("export.md");
    let destination = dir.join("export.html");
    file::write_atomic(&path, b"# Exported\n\nBody").expect("fixture");
    let window = open_window_with_disk(cx, "# Exported\n\nBody", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.dispatch_action(ExportHtml);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(destination.clone()));
    cx.run_until_parked();
    let html = file::read(&destination).expect("exported html").0;
    assert!(html.contains("<h1>Exported</h1>"));
    assert_eq!(
        file::read(&path).expect("original note").0,
        "# Exported\n\nBody"
    );
}

#[gpui::test]
fn saving_records_a_local_backup(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let path = dir.join("backed.md");
    file::write_atomic(&path, b"first").expect("fixture");
    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));
    let window = open_window_with_disk(cx, "first", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_input("!");
    cx.dispatch_action(Save);
    cx.run_until_parked();
    let versions = backups::versions(&data, &path);
    assert!(!versions.is_empty(), "the save produced no backup");
    assert_eq!(
        std::fs::read(&versions[0]).expect("backup bytes"),
        b"!first"
    );
}

#[gpui::test]
fn quitting_writes_the_session_paths(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let first = dir.join("first.md");
    let second = dir.join("second.md");
    file::write_atomic(&first, b"one").expect("first");
    file::write_atomic(&second, b"two").expect("second");
    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));
    open_window_with_disk(cx, "one", &first);
    open_window_with_disk(cx, "two", &second);
    cx.quit();
    let session = session::load(&data);
    let paths: Vec<PathBuf> = session
        .windows
        .into_iter()
        .map(|window| window.path)
        .collect();
    assert!(paths.contains(&first), "{paths:?}");
    assert!(paths.contains(&second), "{paths:?}");
    assert!(session.recent.contains(&first));
    assert!(session.recent.contains(&second));
}

#[gpui::test]
fn close_window_action_uses_the_dirty_prompt(cx: &mut TestAppContext) {
    let window = open_window(cx, "", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_input("not saved");
    cx.dispatch_action(CloseWindow);
    assert!(
        cx.did_prompt_for_new_path(),
        "Cmd-W discarded a dirty untitled note without asking"
    );
    assert_eq!(
        cx.read(|cx| cx.windows().len()),
        1,
        "the window closed anyway"
    );
}

#[gpui::test]
fn export_html_cannot_replace_the_open_note(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("source.md");
    let html_path = dir.join("source.html");
    file::write_atomic(&path, b"# Source\n\nbody").expect("fixture");
    let window = open_window_with_disk(cx, "# Source\n\nbody", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.dispatch_action(ExportHtml);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(path.clone()));
    cx.run_until_parked();
    assert_eq!(
        file::read(&path).expect("source note").0,
        "# Source\n\nbody",
        "export replaced the Markdown source"
    );
    assert!(
        !html_path.is_file(),
        "export silently wrote a normalized path the person did not approve"
    );
    let note = window.root(&mut cx).expect("root");
    assert!(
        note.read_with(&cx, |note, _| note.error.clone())
            .is_some_and(|error| error.contains(".html")),
        "the export did not explain the .html requirement"
    );
}

#[gpui::test]
fn save_as_backs_up_the_file_it_replaces(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let source = dir.join("source.md");
    let target = dir.join("target.md");
    file::write_atomic(&source, b"mine").expect("source");
    file::write_atomic(&target, b"target").expect("target");
    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));
    let window = open_window_with_disk(cx, "mine", &source);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.dispatch_action(SaveAs);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(target.clone()));
    cx.run_until_parked();
    assert_eq!(file::read(&target).expect("target").0, "mine");
    let versions = backups::versions(&data, &target);
    assert!(
        versions
            .iter()
            .any(|version| std::fs::read(version).expect("backup") == b"target"),
        "Save As replaced target.md without backing it up: {versions:?}"
    );
}

#[test]
fn recovery_names_are_unique_even_within_one_clock_tick() {
    let first = recovery_name("same title");
    let second = recovery_name("same title");
    assert_ne!(first, second);
}

#[test]
fn open_urls_accept_local_files_and_reject_network_schemes() {
    assert_eq!(
        open_url_path("file:///tmp/My%20Note.md"),
        Some(PathBuf::from("/tmp/My Note.md"))
    );
    assert_eq!(
        open_url_path("/tmp/plain.md"),
        Some(PathBuf::from("/tmp/plain.md"))
    );
    assert_eq!(open_url_path("https://example.com/note.md"), None);
    assert_eq!(open_url_path("pilcrow://open?path=x"), None);
    assert_eq!(open_url_path("smb://host/share.md"), None);
    assert_eq!(open_url_path("file://server/share.md"), None);
    assert_eq!(
        open_url_path("file://localhost/tmp/local.md"),
        Some(PathBuf::from("/tmp/local.md"))
    );
    assert_eq!(
        open_url_path("/tmp/100% notes.md"),
        Some(PathBuf::from("/tmp/100% notes.md"))
    );
    assert_eq!(
        open_url_path("/tmp/%C3notes.md"),
        Some(PathBuf::from("/tmp/%C3notes.md"))
    );
    assert_eq!(
        open_url_path("file:///tmp/100%25%20notes.md"),
        Some(PathBuf::from("/tmp/100% notes.md"))
    );
    assert_eq!(
        open_url_path("file:///tmp/100%é.md"),
        Some(PathBuf::from("/tmp/100%é.md"))
    );
}

#[gpui::test]
fn dragging_into_the_status_row_keeps_selecting(cx: &mut TestAppContext) {
    let window = open_window(cx, "first line\nsecond line", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("root");
    let (start, end) = note.read_with(&cx, |note, cx| {
        let editor = note.editor.read(cx);
        let caret = editor.caret_rect().expect("caret rect");
        let (_, height) = editor.viewport().expect("viewport");
        let status_y = caret.top() + px(height) + px(8.0);
        (
            caret.center(),
            gpui::point(caret.center().x + px(300.0), status_y),
        )
    });
    cx.simulate_mouse_down(start, gpui::MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(
        end,
        Some(gpui::MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_up(end, gpui::MouseButton::Left, gpui::Modifiers::default());
    let selection = note
        .read_with(&cx, |note, cx| note.editor.read(cx).selection())
        .expect("a selection");
    assert!(
        selection.end > "first line\n".len(),
        "dragging into the status row did not extend past the first line: {selection:?}"
    );
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn the_window_publishes_its_document_path(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("published.md");
    file::write_atomic(&path, b"words").expect("fixture");
    let window = open_window_with_disk(cx, "words", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    assert_eq!(cx.document_path(), Some(path));
}

fn text_size_item_checked(cx: &mut TestAppContext, label: &str) -> bool {
    cx.update(|cx| {
        cx.get_menus()
            .expect("menus")
            .into_iter()
            .find(|menu| menu.name == "View")
            .and_then(|menu| {
                menu.items.into_iter().find_map(|item| match item {
                    gpui::MenuItem::Submenu(menu) if menu.name == "Text Size" => {
                        menu.items.into_iter().find_map(|item| match item {
                            gpui::MenuItem::Action { name, checked, .. } if name == label => {
                                Some(checked)
                            }
                            _ => None,
                        })
                    }
                    _ => None,
                })
            })
            .unwrap_or(false)
    })
}

#[gpui::test]
fn scale_text_with_window_toggle_updates_editor_prefs_and_menu_checkmark(cx: &mut TestAppContext) {
    let window = open_window(cx, "words", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    assert!(text_size_item_checked(&mut cx, "Scale with Window"));
    assert!(cx.update(|_window, cx| prefs::current_for_test(cx).scale_text_with_window));
    assert!(note.read_with(&cx, |note, cx| {
        note.editor().read(cx).scale_text_with_window()
    }));

    cx.dispatch_action(TextSizeUp);
    cx.dispatch_action(ToggleScaleTextWithWindow);
    assert!(!text_size_item_checked(&mut cx, "Scale with Window"));
    assert!(!cx.update(|_window, cx| prefs::current_for_test(cx).scale_text_with_window));
    assert!(!note.read_with(&cx, |note, cx| {
        note.editor().read(cx).scale_text_with_window()
    }));
    assert_eq!(
        cx.update(|_window, cx| prefs::current_for_test(cx).text_scale),
        1.125
    );
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor().read(cx).scale()),
        1.125
    );

    cx.dispatch_action(ToggleScaleTextWithWindow);
    assert!(text_size_item_checked(&mut cx, "Scale with Window"));
    assert!(cx.update(|_window, cx| prefs::current_for_test(cx).scale_text_with_window));
    assert!(note.read_with(&cx, |note, cx| {
        note.editor().read(cx).scale_text_with_window()
    }));
}

#[gpui::test]
fn text_size_actions_persist_and_reach_the_editor(cx: &mut TestAppContext) {
    let window = open_window(cx, "words", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("root");
    cx.dispatch_action(TextSizeUp);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor.read(cx).scale()),
        1.125
    );
    assert_eq!(
        cx.update(|_window, cx| prefs::current_for_test(cx).text_scale),
        1.125
    );
    cx.dispatch_action(TextSizeReset);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor.read(cx).scale()),
        1.0
    );
}

#[gpui::test]
fn measure_actions_persist_and_resize_the_column(cx: &mut TestAppContext) {
    let window = open_window(cx, "words", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("root");
    cx.dispatch_action(MeasureWide);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor.read(cx).measure_chars()),
        76
    );
    assert_eq!(
        cx.update(|_window, cx| prefs::current_for_test(cx).measure),
        prefs::Measure::Wide
    );
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    let wide = note.read_with(&cx, |note, cx| note.editor.read(cx).laid_out_width());
    cx.dispatch_action(MeasureNarrow);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor.read(cx).measure_chars()),
        56
    );
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    let narrow = note.read_with(&cx, |note, cx| note.editor.read(cx).laid_out_width());
    assert!(
        wide > narrow,
        "measure action did not resize the column: {wide} vs {narrow}"
    );
}

#[gpui::test]
fn a_queued_clean_save_cannot_mark_newer_disk_text_clean(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("race.md");
    file::write_atomic(&path, b"T1").expect("fixture");
    let window = open_window_with_disk(cx, "T0", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("root");
    cx.update(|_window, cx| {
        note.update(cx, |note, cx| {
            // Simulate: a write of T1 landed, then the person undid to T0 and
            // pressed Save while that write was still in flight.
            note.set_saved(Arc::from("T1"));
            note.dirty_cache.set(None);
            note.queue_save(cx, SaveRequest::new(path.clone(), note.disk).clean());
            note.pump_saves(cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(
        file::read(&path).expect("read").0,
        "T0",
        "the queued save skipped the visible text"
    );
    assert!(!note.read_with(&cx, |note, cx| note.is_dirty(cx)));
}

#[gpui::test]
fn a_metadata_only_touch_does_not_create_quit_work(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("touched-clean.md");
    file::write_atomic(&path, b"clean").expect("fixture");
    let window = open_window_with_disk(cx, "clean", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("root");
    let file = fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("open timestamp");
    file.set_modified(SystemTime::now() + std::time::Duration::from_secs(3600))
        .expect("touch");
    let snapshot = cx
        .update(|window, cx| note.update(cx, |note, cx| note.quit_snapshot(window, cx)))
        .expect("a saved note is checked for disk changes at quit");
    assert!(!snapshot.disk_changed(), "a touch produced a recovery copy");
}

#[gpui::test]
fn the_registry_reserves_dedupes_and_releases_paths(cx: &mut TestAppContext) {
    let first_window = open_window(cx, "first", None, None);
    let second_window = open_window(cx, "second", None, None);
    let first: AnyWindowHandle = first_window.into();
    let second: AnyWindowHandle = second_window.into();
    let identity = Path::new("/tmp/pilcrow-registry-test.md");
    cx.update(|cx| {
        assert!(reserve_open(cx, identity, first));
        assert!(!reserve_open(cx, identity, second));
        assert_eq!(lookup_open(cx, identity), Some(first));
        forget_window(cx, first.window_id());
        assert_eq!(lookup_open(cx, identity), None);
        assert!(reserve_open(cx, identity, second));
        assert_eq!(lookup_open(cx, identity), Some(second));
    });
}

#[gpui::test]
fn the_registry_opening_reservation_dedupes_and_releases_on_drop(cx: &mut TestAppContext) {
    let window: AnyWindowHandle = open_window(cx, "opening", None, None).into();
    let identity = Path::new("/tmp/pilcrow-opening-test.md");
    cx.update(|cx| {
        let token = reserve_opening(cx, identity).expect("first opening reservation");
        assert!(reserve_opening(cx, identity).is_none());
        assert!(
            registry::open_identities(cx)
                .iter()
                .any(|open| open == identity)
        );
        drop(token);
        assert!(
            !registry::open_identities(cx)
                .iter()
                .any(|open| open == identity)
        );
        let second = reserve_opening(cx, identity).expect("re-reserve after drop");
        register_open(cx, identity.to_path_buf(), window);
        drop(second);
        assert_eq!(lookup_open(cx, identity), Some(window));
    });
}

#[test]
fn save_dialogs_never_default_to_the_filesystem_root() {
    let dir = TempDir::new();
    let home = dir.join("home");
    fs::create_dir_all(home.join("Documents")).expect("documents");
    let note = dir.join("note.md");
    assert_eq!(
        choose_save_directory(Some(&note), Some(&home), Some(Path::new("/"))),
        dir.0
    );
    assert_eq!(
        choose_save_directory(
            Some(Path::new("/note.md")),
            Some(&home),
            Some(Path::new("/"))
        ),
        home.join("Documents")
    );
    assert_eq!(
        choose_save_directory(None, Some(&home), Some(Path::new("/"))),
        home.join("Documents")
    );
    assert_eq!(
        choose_save_directory(None, None, Some(Path::new("/"))),
        PathBuf::from(".")
    );
}

#[gpui::test]
fn save_as_prompt_does_not_start_at_the_filesystem_root(cx: &mut TestAppContext) {
    let window = open_window(cx, "draft", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.dispatch_action(Save);
    assert!(cx.did_prompt_for_new_path());
    let seen = std::rc::Rc::new(std::cell::RefCell::new(None));
    let seen_in_prompt = seen.clone();
    cx.simulate_new_path_selection(move |directory| {
        *seen_in_prompt.borrow_mut() = Some(directory.to_path_buf());
        None
    });
    let directory = seen.borrow().clone().expect("prompt directory");
    assert_ne!(
        directory,
        PathBuf::from("/"),
        "Save As started at the read-only filesystem root"
    );
}

#[gpui::test]
fn cancelling_close_on_dirty_untitled_note_offers_discard_and_closes_when_confirmed(
    cx: &mut TestAppContext,
) {
    let dir = TempDir::new();
    let root = dir.join("data");
    let window = open_window_in_root(cx, &root, "");
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_input("throwaway thoughts");
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(700));
    cx.run_until_parked();
    assert_eq!(drafts::list_from(&root).len(), 1);

    cx.dispatch_action(CloseWindow);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    cx.run_until_parked();

    assert!(
        note.read_with(&cx, |note, _| note.offer_discard && note.confirm_discard),
        "cancelling the close-save prompt should offer to discard the untitled note"
    );
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);

    cx.update(|window, cx| {
        note.update(cx, |note, cx| {
            note.discard_recovered(&ClickEvent::default(), window, cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(
        cx.read(|cx| cx.windows().len()),
        0,
        "confirming discard should close the untitled note"
    );
    assert!(
        drafts::list_from(&root).is_empty(),
        "discarding should remove the draft file"
    );
}

#[gpui::test]
fn discarding_a_recovered_draft_requires_confirmation(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let root = dir.join("data");
    let id = drafts::new_id();
    drafts::save_to(&root, &id, "precious draft").expect("draft fixture");

    let window = cx.update(|cx| {
        cx.set_global(AppDataRoot(root.clone()));
        install(cx);
        open_note_window(
            cx,
            "precious draft".to_owned(),
            None,
            None,
            None,
            None,
            Some(id.clone()),
            true,
            None,
        )
    });
    let window = finish_open(cx, window);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    // First click only arms confirmation; the draft and window remain intact.
    cx.update(|window, cx| {
        note.update(cx, |note, cx| {
            note.discard_recovered(&ClickEvent::default(), window, cx);
        });
    });
    assert!(note.read_with(&cx, |note, _| note.confirm_discard));
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    assert_eq!(drafts::list_from(&root).len(), 1);

    // Keep cancels the armed discard.
    cx.update(|window, cx| {
        note.update(cx, |note, cx| {
            note.keep_draft(&ClickEvent::default(), window, cx);
        });
    });
    assert!(!note.read_with(&cx, |note, _| note.confirm_discard));

    // Arm and confirm on the second click.
    cx.update(|window, cx| {
        note.update(cx, |note, cx| {
            note.discard_recovered(&ClickEvent::default(), window, cx);
            note.discard_recovered(&ClickEvent::default(), window, cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 0);
    assert!(drafts::list_from(&root).is_empty());
}

#[gpui::test]
fn startup_recovers_quit_recovery_journals(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let root = dir.join("data");
    let recovery = write_recovery("rescued at quit", "rescued", None, &root).expect("recovery");
    assert!(recovery.exists());

    cx.update(|cx| {
        cx.set_global(AppDataRoot(root.clone()));
        install(cx);
        recover_drafts(cx);
    });
    cx.run_until_parked();
    let windows = cx.read(|cx| cx.windows());
    assert_eq!(windows.len(), 1);
    let (text, recovered) = windows[0]
        .read::<NoteWindow, _, _>(cx, |note, cx| {
            let note = note.read(cx);
            (note.editor.read(cx).text().to_owned(), note.recovered)
        })
        .expect("recovered window");
    assert_eq!(text, "rescued at quit");
    assert!(recovered);
}

#[gpui::test]
fn continuous_typing_in_untitled_note_hits_draft_deadline(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let root = dir.join("data");
    let window = open_window_in_root(cx, &root, "");
    let mut cx = VisualTestContext::from_window(window.into(), cx);

    for _ in 0..12 {
        cx.simulate_input("a");
        cx.background_executor
            .advance_clock(std::time::Duration::from_millis(500));
        cx.run_until_parked();
    }
    let saved = drafts::list_from(&root);
    assert_eq!(
        saved.len(),
        1,
        "continuous typing never reached the draft deadline"
    );
    assert!(!saved[0].text.is_empty());
}

#[gpui::test]
fn conflict_overwrite_snapshots_external_file_into_backups(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let path = dir.join("conflict-backup.md");
    file::write_atomic(&path, b"mine").expect("fixture");
    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));
    let window = open_window_with_disk(cx, "mine", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);

    cx.simulate_input("!");
    file::write_atomic(&path, b"external version").expect("external edit");
    cx.dispatch_action(Save);
    cx.run_until_parked();
    // Second Save confirms the overwrite.
    cx.dispatch_action(Save);
    cx.run_until_parked();

    let versions = backups::versions(&data, &path);
    assert!(
        versions
            .iter()
            .any(|version| fs::read(version).expect("backup") == b"external version"),
        "conflict overwrite did not back up the external file: {versions:?}"
    );
}

#[gpui::test]
fn view_mode_menu_checkmarks_follow_focus_typewriter_and_reading(cx: &mut TestAppContext) {
    use pilcrow_commands::editor_actions::{FocusSentence, ToggleReading, ToggleTypewriter};

    let window = open_window(cx, "First sentence. Second sentence.", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);

    cx.dispatch_action(FocusSentence);
    cx.dispatch_action(ToggleTypewriter);
    cx.dispatch_action(ToggleReading);

    let (focus_checked, sentence_checked, typewriter_checked, reading_checked) =
        cx.update(|_window, cx| {
            let view_menu = cx
                .get_menus()
                .expect("menus")
                .into_iter()
                .find(|menu| menu.name == "View")
                .expect("View menu");
            let mut focus_checked = false;
            let mut sentence_checked = false;
            let mut typewriter_checked = false;
            let mut reading_checked = false;
            for item in view_menu.items {
                match item {
                    gpui::MenuItem::Action { name, checked, .. } => match name.as_str() {
                        "Typewriter" => typewriter_checked = checked,
                        "Reading View" => reading_checked = checked,
                        _ => {}
                    },
                    gpui::MenuItem::Submenu(submenu) if submenu.name == "Focus" => {
                        for sub in submenu.items {
                            if let gpui::MenuItem::Action { name, checked, .. } = sub {
                                match name.as_str() {
                                    "Focus Mode" => focus_checked = checked,
                                    "Sentence" => sentence_checked = checked,
                                    _ => {}
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            (
                focus_checked,
                sentence_checked,
                typewriter_checked,
                reading_checked,
            )
        });
    assert!(focus_checked, "Focus Mode menu item should be checked");
    assert!(
        sentence_checked,
        "Sentence scope menu item should be checked"
    );
    assert!(
        typewriter_checked,
        "Typewriter Scrolling menu item should be checked"
    );
    assert!(reading_checked, "Reading View menu item should be checked");
}

#[gpui::test]
fn error_banner_can_be_dismissed(cx: &mut TestAppContext) {
    let window = cx.update(|cx| {
        install(cx);
        open_note_window(
            cx,
            String::new(),
            None,
            None,
            None,
            None,
            None,
            false,
            Some("Could not open missing.md".to_owned()),
        )
    });
    let window = finish_open(cx, window);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("root");
    assert!(note.read_with(&cx, |note, _| note.error().is_some()));

    cx.update(|window, cx| {
        note.update(cx, |note, cx| {
            note.dismiss_error(&ClickEvent::default(), window, cx);
        });
    });
    assert_eq!(
        note.read_with(&cx, |note, _| note.error().map(str::to_owned)),
        None
    );
}

#[gpui::test]
fn pristine_startup_blank_window_is_closed_when_external_url_opens(cx: &mut TestAppContext) {
    let blank = open_window(cx, "", None, None);
    let _other = open_window(cx, "real note", None, None);
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);

    cx.update(|cx| {
        set_startup_blank(cx, Some(blank));
        close_startup_untitled_if_pristine(cx);
    });
    assert!(cx.read(|cx| cx.try_global::<StartupBlank>().and_then(|s| s.0).is_none()));
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
}

#[test]
fn launch_note_detection_covers_cli_path_and_errors() {
    let blank = InitialNote {
        text: String::new(),
        path: None,
        identity: None,
        disk: None,
        failed_path: None,
        error: None,
    };
    assert!(!has_launch_note(false, &blank));
    assert!(has_launch_note(true, &blank));

    let with_path = InitialNote {
        path: Some(PathBuf::from("/tmp/note.md")),
        ..blank
    };
    assert!(has_launch_note(false, &with_path));

    let with_error = InitialNote {
        text: String::new(),
        path: None,
        identity: None,
        disk: None,
        failed_path: Some(PathBuf::from("/tmp/unreadable.md")),
        error: Some("boom".to_owned()),
    };
    assert!(has_launch_note(false, &with_error));
}

#[gpui::test]
fn recent_menu_labels_disambiguate_duplicate_basenames(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let root = dir.join("data");
    let first = dir.join("alpha/README.md");
    let second = dir.join("beta/README.md");
    let unique = dir.join("unique.md");
    let labels = cx.update(|cx| {
        cx.set_global(AppDataRoot(root.clone()));
        install(cx);
        remember_recent(cx, &unique);
        remember_recent(cx, &second);
        remember_recent(cx, &first);
        recent_menu_labels(cx)
    });
    assert_eq!(
        labels,
        vec![
            ("README.md — alpha".to_owned(), first),
            ("README.md — beta".to_owned(), second),
            ("unique.md".to_owned(), unique),
        ]
    );
}

#[gpui::test]
fn session_restores_sentence_focus_scope(cx: &mut TestAppContext) {
    use pilcrow_commands::editor_actions::FocusSentence;

    let dir = TempDir::new();
    let root = dir.join("data");
    let path = dir.join("sentence.md");
    file::write_atomic(&path, b"First sentence. Second sentence.").expect("fixture");

    cx.update(|cx| cx.set_global(AppDataRoot(root.clone())));
    let window = open_window_with_disk(cx, "First sentence. Second sentence.", &path);
    {
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        vcx.dispatch_action(FocusSentence);
    }
    cx.update(persist_session);

    let saved = session::load(&root);
    assert_eq!(saved.windows.len(), 1);
    assert!(saved.windows[0].focus_sentence);

    let _ = window.update(cx, |_, window, _| window.remove_window());
    cx.run_until_parked();
    session::save(&root, &saved).expect("re-seed session from quit");
    cx.update(|cx| {
        cx.set_global(AppDataRoot(root.clone()));
        install(cx);
        assert_eq!(restore_session(cx), 1);
    });
    cx.run_until_parked();
    let restored = cx.read(|cx| cx.windows())[0];
    let scope = restored
        .read::<NoteWindow, _, _>(cx, |note, cx| note.read(cx).editor.read(cx).focus_scope())
        .expect("restored window");
    assert_eq!(scope, FocusScope::Sentence);
}

#[gpui::test]
fn save_as_remembers_recent_and_does_not_leak_source_backups(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let source = dir.join("source.md");
    let target = dir.join("target.md");
    file::write_atomic(&source, b"source text").expect("source");

    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));
    let window = open_window_with_disk(cx, "source text", &source);
    let mut cx = VisualTestContext::from_window(window.into(), cx);

    cx.simulate_keystrokes("end");
    cx.simulate_input(" updated");
    cx.dispatch_action(SaveAs);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(target.clone()));
    cx.run_until_parked();

    let recent = cx.read(current_recent);
    assert_eq!(recent.first().map(PathBuf::as_path), Some(target.as_path()));

    let target_versions = backups::versions(&data, &target);
    assert!(
        !target_versions
            .iter()
            .any(|version| fs::read(version).expect("backup") == b"source text"),
        "Save As leaked previous file bytes into target backups: {target_versions:?}"
    );
    assert!(
        target_versions
            .iter()
            .any(|version| fs::read(version).expect("backup") == b"source text updated"),
        "Save As did not record target's saved snapshot: {target_versions:?}"
    );
}

#[gpui::test]
fn conflict_reload_snapshots_dirty_buffer_into_backups(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let path = dir.join("reload-backup.md");
    file::write_atomic(&path, b"initial").expect("fixture");

    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));
    let window = open_window_with_disk(cx, "initial", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_keystrokes("end");
    cx.simulate_input(" local edit");
    file::write_atomic(&path, b"external").expect("external write");
    cx.dispatch_action(Save);
    cx.run_until_parked();
    assert!(note.read_with(&cx, |note, _| note.conflict));

    cx.update(|window, cx| {
        note.update(cx, |note, cx| {
            note.reload_conflict(&ClickEvent::default(), window, cx);
        });
    });
    cx.run_until_parked();

    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor.read(cx).text().to_owned()),
        "external"
    );
    assert!(!note.read_with(&cx, |note, _| note.conflict));

    let versions = backups::versions(&data, &path);
    assert!(
        versions
            .iter()
            .any(|version| fs::read(version).expect("backup") == b"initial local edit"),
        "Reload did not back up dirty buffer bytes before discarding: {versions:?}"
    );
}

#[gpui::test]
fn close_on_conflict_offers_two_step_close_without_saving(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let path = dir.join("close-conflict.md");
    file::write_atomic(&path, b"base").expect("fixture");

    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));
    let window = open_window_with_disk(cx, "base", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_keystrokes("end");
    cx.simulate_input(" unsaved");
    file::write_atomic(&path, b"external").expect("external edit");

    let may_close_immediately =
        cx.update(|window, cx| note.update(cx, |note, cx| note.should_close(window, cx)));
    assert!(!may_close_immediately);
    cx.run_until_parked();

    assert_eq!(
        note.read_with(&cx, |note, _| (
            note.conflict,
            note.offer_discard,
            note.confirm_discard
        )),
        (true, true, false)
    );
    cx.update(|window, cx| {
        note.update(cx, |note, cx| {
            note.discard_recovered(&ClickEvent::default(), window, cx);
        });
    });
    assert!(note.read_with(&cx, |note, _| note.confirm_discard));
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);

    cx.update(|window, cx| {
        note.update(cx, |note, cx| {
            note.discard_recovered(&ClickEvent::default(), window, cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 0);
    assert_eq!(file::read(&path).expect("external intact").0, "external");

    let versions = backups::versions(&data, &path);
    assert!(
        versions
            .iter()
            .any(|version| fs::read(version).expect("backup") == b"base unsaved"),
        "Close without saving did not back up dirty buffer bytes: {versions:?}"
    );
}

#[gpui::test]
fn quiet_autosave_hides_edited_badge_on_saved_notes_until_conflict(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("quiet.md");
    file::write_atomic(&path, b"initial").expect("fixture");

    let window = open_window_with_disk(cx, "initial", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_keystrokes("end");
    cx.simulate_input(" edit");
    note.read_with(&cx, |note, cx| {
        assert!(note.is_dirty(cx));
        assert!(
            !note.shows_edited_badge(cx),
            "normal saved-note edit should stay quiet"
        );
        assert_eq!(note.window_title(cx), "quiet");
    });

    note.update(&mut cx, |note, cx| {
        note.conflict = true;
        note.conflict_revision = Some(note.editor.read(cx).revision());
        cx.notify();
    });
    note.read_with(&cx, |note, cx| {
        assert!(note.shows_edited_badge(cx));
        assert_eq!(note.window_title(cx), "quiet — Edited");
    });
}

#[gpui::test]
fn footer_chrome_hides_while_typing_and_restores_on_stats_or_pointer(cx: &mut TestAppContext) {
    let window = open_window(cx, "alpha", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    assert!(!note.read_with(&cx, |note, cx| note.is_chrome_hidden(cx)));
    cx.simulate_input(" beta");
    assert!(
        note.read_with(&cx, |note, cx| note.is_chrome_hidden(cx)),
        "typing should hide footer chrome"
    );

    cx.background_executor
        .advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert!(
        !note.read_with(&cx, |note, cx| note.is_chrome_hidden(cx)),
        "idle stats completion should restore footer chrome"
    );

    // Recovered or conflicted notes keep chrome visible even mid-typing.
    note.update(&mut cx, |note, cx| {
        note.error = Some("disk full".to_owned());
        note.typing_chrome_hidden = true;
        cx.notify();
    });
    assert!(!note.read_with(&cx, |note, cx| note.is_chrome_hidden(cx)));
}

#[gpui::test]
fn command_palette_filters_and_dispatches_menu_actions(cx: &mut TestAppContext) {
    let window = open_window(cx, "hello", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.dispatch_action(ToggleCommandPalette);
    assert!(cx.debug_bounds("command-palette").is_some());

    // Type "typewriter" to filter down to View -> Typewriter Mode and press Enter.
    cx.simulate_keystrokes("t y p e w r i t e r enter");
    assert!(
        cx.debug_bounds("command-palette").is_none(),
        "Enter should close command palette"
    );
    assert!(
        note.read_with(&cx, |note, cx| note.editor.read(cx).typewriter_enabled()),
        "palette did not dispatch ToggleTypewriter"
    );
}

#[gpui::test]
fn browse_versions_loads_snapshots_and_restores_undoably(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let path = dir.join("history.md");
    file::write_atomic(&path, b"second version").expect("fixture");
    backups::snapshot(&data, &path, b"first version").expect("snap 1");

    cx.update(|cx| cx.set_global(AppDataRoot(data)));
    let window = open_window_with_disk(cx, "second version", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.dispatch_action(BrowseVersions);
    cx.run_until_parked();
    assert!(cx.debug_bounds("versions-modal").is_some());

    cx.simulate_keystrokes("enter");
    assert!(cx.debug_bounds("versions-modal").is_none());
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor.read(cx).text().to_owned()),
        "first version"
    );

    cx.dispatch_action(pilcrow_commands::editor_actions::Undo);
    assert_eq!(
        note.read_with(&cx, |note, cx| note.editor.read(cx).text().to_owned()),
        "second version"
    );
}

#[gpui::test]
fn cancelling_ime_rearms_autosave_for_prior_dirty_edit(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;

    let dir = TempDir::new();
    let path = dir.join("ime-autosave.md");
    file::write_atomic(&path, b"abc").expect("fixture");

    let window = open_window_with_disk(cx, "abc", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    // Make a real dirty edit at end of document so autosave is armed.
    cx.simulate_keystrokes("end");
    cx.simulate_input("d");
    assert!(note.read_with(&cx, |note, cx| note.is_dirty(cx)));

    // Start an IME composition before the autosave timer fires; this pauses
    // the timer while the preedit is active.
    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "に", Some(1..1), window, cx);
        });
    });
    assert!(note.read_with(&cx, |note, cx| note.editor.read(cx).has_composition()));

    // Wait past the autosave delay: nothing must be written during composition.
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(1600));
    cx.run_until_parked();
    let (mid, _) = file::read(&path).expect("read during composition");
    assert_eq!(mid, "abc");

    // Cancel the composition; typing chrome must not be re-hidden, and the
    // prior dirty edit must be re-armed and autosaved.
    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        note.update(cx, |note, _| note.typing_chrome_hidden = false);
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "", Some(0..0), window, cx);
            editor.unmark_text(window, cx);
        });
    });
    assert!(
        !note.read_with(&cx, |note, _| note.typing_chrome_hidden),
        "cancelling IME must not hide typing chrome"
    );

    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(1600));
    cx.run_until_parked();

    let (after, _) = file::read(&path).expect("read after cancel autosave");
    assert_eq!(after, "abcd");
    assert!(!note.read_with(&cx, |note, cx| note.is_dirty(cx)));
}

#[gpui::test]
fn cancelling_ime_rearms_draft_for_prior_dirty_edit(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;

    let dir = TempDir::new();
    let data = dir.join("data");
    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));

    let window = open_window(cx, "", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");
    let draft_id = note
        .read_with(&cx, |note, _| note.draft_id.clone())
        .expect("pathless note has a draft id");

    cx.simulate_input("draft");
    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "に", Some(1..1), window, cx);
            editor.replace_and_mark_text_in_range(None, "", Some(0..0), window, cx);
            editor.unmark_text(window, cx);
        });
    });

    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(800));
    cx.run_until_parked();

    assert_eq!(
        drafts::read_from(&data, &draft_id).expect("draft saved after IME cancel"),
        "draft"
    );
}

#[test]
fn version_stamp_formats_relative_buckets() {
    assert_eq!(
        overlays::format_version_stamp(1_000_000, 1_010_000),
        "Just now"
    );
    assert_eq!(overlays::format_version_stamp(0, 60_000), "1 minute ago");
    assert_eq!(
        overlays::format_version_stamp(0, 5 * 60_000),
        "5 minutes ago"
    );
    assert_eq!(overlays::format_version_stamp(0, 3_600_000), "1 hour ago");
    assert_eq!(
        overlays::format_version_stamp(0, 2 * 86_400_000),
        "2 days ago"
    );
}

#[gpui::test]
fn open_note_path_closes_pristine_startup_blank_after_read_succeeds(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let note_path = dir.join("opened.md");
    file::write_atomic(&note_path, b"hello world").expect("fixture");

    let blank = open_window(cx, "", None, None);
    cx.update(|cx| {
        set_startup_blank(cx, Some(blank));
        open_note_path(cx, note_path.clone());
    });
    cx.run_until_parked();

    let windows = cx.read(|cx| cx.windows().len());
    assert_eq!(
        windows, 1,
        "pristine startup blank should close once the opened note lands"
    );
    let remaining = cx.read(|cx| {
        cx.windows()[0]
            .downcast::<NoteWindow>()
            .expect("note window")
    });
    let text = remaining
        .read_with(cx, |note, cx| note.editor.read(cx).text().to_owned())
        .expect("read remaining");
    assert_eq!(text, "hello world");
}

#[gpui::test]
fn open_note_path_keeps_pristine_startup_blank_when_read_fails(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let missing = dir.join("does-not-exist.md");

    let blank = open_window(cx, "", None, None);
    cx.update(|cx| {
        set_startup_blank(cx, Some(blank));
        open_note_path(cx, missing);
    });
    cx.run_until_parked();

    assert_eq!(
        cx.read(|cx| cx.windows().len()),
        2,
        "a failed open must not close the pristine startup blank window"
    );
    assert!(
        blank.read_with(cx, |_, _| true).unwrap_or(false),
        "startup blank window should remain alive after a failed read"
    );
}

#[gpui::test]
fn open_note_path_does_not_close_dirty_startup_blank(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let note_path = dir.join("second.md");
    file::write_atomic(&note_path, b"second").expect("fixture");

    let blank = open_window(cx, "", None, None);
    cx.update(|cx| set_startup_blank(cx, Some(blank)));
    let mut vcx = VisualTestContext::from_window(blank.into(), cx);
    vcx.simulate_input("unsaved words");
    vcx.update(|_, cx| open_note_path(cx, note_path));
    vcx.run_until_parked();

    assert_eq!(
        vcx.read(|cx| cx.windows().len()),
        2,
        "dirty startup blank must never be auto-closed"
    );
}

#[gpui::test]
fn open_note_path_focuses_existing_note_and_closes_pristine_blank(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let note_path = dir.join("existing.md");
    file::write_atomic(&note_path, b"existing body").expect("fixture");

    let _existing = open_window_with_disk(cx, "existing body", &note_path);
    let blank = open_window(cx, "", None, None);
    cx.update(|cx| {
        set_startup_blank(cx, Some(blank));
        open_note_path(cx, note_path);
    });
    cx.run_until_parked();

    assert_eq!(
        cx.read(|cx| cx.windows().len()),
        1,
        "reopening an already-open note should close the pristine startup blank"
    );
}

#[cfg(unix)]
#[gpui::test]
fn save_as_refuses_when_symlink_swaps_before_write(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let target_a = dir.join("a.md");
    let target_other = dir.join("other.md");
    let link = dir.join("alias.md");
    file::write_atomic(&target_a, b"original a").expect("target a");
    file::write_atomic(&target_other, b"precious other").expect("target other");
    std::os::unix::fs::symlink(&target_a, &link).expect("symlink");

    let _other_window = open_window_with_disk(cx, "precious other", &target_other);
    let untitled = open_window(cx, "new draft", None, None);
    let mut cx = VisualTestContext::from_window(untitled.into(), cx);
    let note = untitled.root(&mut cx).expect("note root");

    let reserved_id = file::identity(&link).expect("reserved id");
    let target_stamp = file::stamp(&link).expect("stamp");
    let handle: AnyWindowHandle = untitled.into();
    assert!(cx.update(|_, cx| reserve_open(cx, &reserved_id, handle)));

    // Swap the symlink to another window's open file before pump_saves writes.
    fs::remove_file(&link).expect("remove old link");
    std::os::unix::fs::symlink(&target_other, &link).expect("swap link");

    cx.update(|_, cx| {
        note.update(cx, |note, cx| {
            note.queue_save(
                cx,
                SaveRequest::adopting(link.clone(), reserved_id.clone(), handle, target_stamp),
            );
            note.pump_saves(cx);
        });
    });
    cx.run_until_parked();

    assert_eq!(
        file::read(&target_other).expect("other intact").0,
        "precious other",
        "swapped symlink target must never be overwritten"
    );
    let (path, error, owner) = cx.update(|_, cx| {
        let n = note.read(cx);
        (
            n.path().map(Path::to_path_buf),
            n.error().map(str::to_owned),
            lookup_open(cx, &reserved_id),
        )
    });
    assert!(path.is_none(), "failed Save As must not adopt the path");
    assert!(
        error
            .as_deref()
            .is_some_and(|msg| msg.contains("changed destination")),
        "expected changed-destination error, got {error:?}"
    );
    assert!(
        owner.is_none(),
        "failed Save As must release its reservation"
    );
}

#[gpui::test]
fn finish_save_refuses_adoption_without_mutating_note_when_another_window_owns_identity(
    cx: &mut TestAppContext,
) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let other_path = dir.join("other.md");
    let chosen_path = dir.join("chosen.md");
    file::write_atomic(&other_path, b"other note").expect("other");
    file::write_atomic(&chosen_path, b"chosen").expect("chosen");
    let other_id = file::identity(&other_path).expect("other id");
    let chosen_id = file::identity(&chosen_path).expect("chosen id");
    let disk = file::stamp(&chosen_path).expect("stamp").expect("exists");

    let draft_id = drafts::new_id();
    drafts::save_to(&data, &draft_id, "draft text").expect("draft");

    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));
    let _other = open_window_with_disk(cx, "other note", &other_path);
    let untitled = cx.update(|cx| {
        open_note_window(
            cx,
            "draft text".to_owned(),
            None,
            None,
            None,
            None,
            Some(draft_id.clone()),
            true,
            None,
        )
    });
    let untitled = finish_open(cx, untitled);
    let mut cx = VisualTestContext::from_window(untitled.into(), cx);
    let note = untitled.root(&mut cx).expect("note root");
    let handle: AnyWindowHandle = untitled.into();
    assert!(cx.update(|_, cx| reserve_open(cx, &chosen_id, handle)));

    cx.update(|_, cx| {
        note.update(cx, |note, cx| {
            let generation = note
                .save
                .begin(chosen_path.clone(), Arc::from("draft text"), true);
            note.finish_save(
                SaveCompletion {
                    path: chosen_path.clone(),
                    identity: Some(chosen_id.clone()),
                    handle: Some(handle),
                    generation,
                    snapshot: Arc::from("draft text"),
                    from_conflict: false,
                    autosave: false,
                    result: Ok((disk, Some(other_id.clone()))),
                },
                cx,
            );
        });
    });
    cx.run_until_parked();

    let (path, identity, recovered, kept_draft, error, reserved_left) = cx.update(|_, cx| {
        let n = note.read(cx);
        (
            n.path().map(Path::to_path_buf),
            n.identity.clone(),
            n.recovered,
            n.draft_id.clone(),
            n.error().map(str::to_owned),
            lookup_open(cx, &chosen_id),
        )
    });
    assert!(path.is_none());
    assert!(identity.is_none());
    assert!(recovered);
    assert_eq!(kept_draft.as_deref(), Some(draft_id.as_str()));
    assert!(
        drafts::read_from(&data, &draft_id).is_ok(),
        "draft must survive refused adoption"
    );
    assert!(
        error
            .as_deref()
            .is_some_and(|msg| msg.contains("already open in another window")),
        "expected conflict error, got {error:?}"
    );
    assert!(reserved_left.is_none(), "reservation must be released");
}

#[gpui::test]
fn ctrl_tilde_and_ctrl_shift_backtick_both_dispatch_previous_note(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let a = dir.join("a.md");
    let b = dir.join("b.md");
    file::write_atomic(&a, b"alpha").expect("a");
    file::write_atomic(&b, b"beta").expect("b");

    let wa = open_window_with_disk(cx, "alpha", &a);
    let wb = open_window_with_disk(cx, "beta", &b);
    let mut cx = VisualTestContext::from_window(wb.into(), cx);
    // Reinstall Platform::Other bindings *after* opening windows because
    // open_window -> install(cx) appends host-platform bindings on macOS.
    cx.update(|window, cx| {
        cx.clear_key_bindings();
        install_keybindings_for(cx, Platform::Other);
        window.activate_window();
    });

    let bindings = cx.update(|window, _| window.bindings_for_action(&PreviousNote));
    let last = bindings
        .last()
        .expect("PreviousNote binding")
        .keystrokes()
        .iter()
        .map(|ks| ks.unparse(gpui::OperatingSystem::Linux))
        .collect::<Vec<_>>();
    assert_eq!(last, vec!["ctrl-shift-`"]);

    // Verify both the Linux/Windows shifted keystroke (`ctrl-~`) and literal
    // `ctrl-shift-`` resolve to PreviousNote in the NoteWindow context.
    let matches_for = |spec: &'static str| {
        let ks = gpui::Keystroke::parse(spec).expect("valid keystroke");
        bindings
            .iter()
            .any(|b| b.keystrokes().len() == 1 && ks.should_match(&b.keystrokes()[0]))
    };
    assert!(
        matches_for("ctrl-~"),
        "ctrl-~ must match PreviousNote on Platform::Other"
    );
    assert!(
        matches_for("ctrl-shift-`"),
        "ctrl-shift-` must match PreviousNote on Platform::Other"
    );

    assert_eq!(cx.read(|cx| cx.active_window()), Some(wb.into()));
    cx.simulate_keystrokes("ctrl-~");
    cx.run_until_parked();
    assert_eq!(
        cx.read(|cx| cx.active_window()),
        Some(wa.into()),
        "ctrl-~ must dispatch PreviousNote and focus the previous window"
    );
}

#[gpui::test]
fn browse_versions_ignores_stale_background_completion(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let path = dir.join("versions.md");
    file::write_atomic(&path, b"current").expect("fixture");
    backups::snapshot(&data, &path, b"snap one").expect("snap 1");
    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));

    let window = open_window_with_disk(cx, "current", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    // Open modal (gen 1), close it (gen 2), reopen it (gen 3), then let all
    // background tasks finish; only gen 3 may populate the open modal.
    cx.update(|window, cx| {
        note.update(cx, |note, cx| {
            note.browse_versions(&BrowseVersions, window, cx);
            note.browse_versions(&BrowseVersions, window, cx);
            note.browse_versions(&BrowseVersions, window, cx);
        });
    });
    let gen_open = note.read_with(&cx, |note, _| {
        note.versions_modal.as_ref().expect("modal open").generation
    });
    assert_eq!(gen_open, 3);

    cx.run_until_parked();
    let (loading, count) = note.read_with(&cx, |note, _| {
        let modal = note.versions_modal.as_ref().expect("modal open");
        (modal.loading, modal.entries.len())
    });
    assert!(!loading);
    assert_eq!(count, 1);

    // Explicitly simulate a stale generation-1 modal: verifying a mismatching
    // generation never mutates the active modal's entries.
    note.update(&mut cx, |note, _| {
        if let Some(modal) = note.versions_modal.as_mut() {
            modal.generation = 99;
            modal.loading = true;
            modal.entries.clear();
        }
        note.versions_generation = 99;
    });
    cx.update(|window, cx| {
        note.update(cx, |note, cx| {
            // Close & reopen to spawn a task, then advance modal generation
            // before parking so the in-flight task must be ignored.
            note.browse_versions(&BrowseVersions, window, cx);
            note.browse_versions(&BrowseVersions, window, cx);
            if let Some(modal) = note.versions_modal.as_mut() {
                modal.generation = 200;
            }
            note.versions_generation = 200;
        });
    });
    cx.run_until_parked();
    let (still_loading, still_empty) = note.read_with(&cx, |note, _| {
        let modal = note.versions_modal.as_ref().expect("modal open");
        (modal.loading, modal.entries.is_empty())
    });
    assert!(
        still_loading && still_empty,
        "stale background completion must not overwrite a newer Versions modal"
    );
}

#[gpui::test]
fn overwrite_conflict_clears_stale_permit_after_edit(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("conflict.md");
    file::write_atomic(&path, b"base").expect("fixture");

    let window = open_window_with_disk(cx, "base", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    // External edit A triggers a conflict on Save at revision 1.
    cx.simulate_input("1");
    file::write_atomic(&path, b"external A").expect("external A");
    cx.dispatch_action(Save);
    cx.run_until_parked();
    assert!(note.read_with(&cx, |note, _| note.conflict));

    // User edits the note again (before render clears the conflict banner) and
    // external edit B lands.
    file::write_atomic(&path, b"external B").expect("external B");
    cx.update(|window, cx| {
        use gpui::EntityInputHandler as _;
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.replace_text_in_range(None, "2", window, cx);
        });
        // While conflict is still true with a stale conflict_revision, clicking
        // Overwrite must NOT force-replace with the old permit; it must clear
        // the stale permit and run a normal checked save against self.disk.
        note.update(cx, |note, cx| {
            assert!(note.conflict, "conflict still armed before render");
            note.overwrite_conflict(&ClickEvent::default(), window, cx);
        });
    });
    cx.run_until_parked();

    assert_eq!(
        file::read(&path).expect("external B intact").0,
        "external B",
        "stale overwrite permit must not overwrite after the buffer changed"
    );
    assert!(
        note.read_with(&cx, |note, _| note.conflict),
        "checked save should re-raise conflict for the new revision"
    );
}

#[gpui::test]
fn normal_ime_commit_rearms_autosave_after_unmark(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;

    let dir = TempDir::new();
    let path = dir.join("ime-commit.md");
    file::write_atomic(&path, b"base").expect("fixture");

    let window = open_window_with_disk(cx, "base", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_keystrokes("end");
    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "ni", Some(2..2), window, cx);
            editor.replace_text_in_range(None, "你", window, cx);
        });
    });
    // Still awaiting unmark_text: composition is live so autosave waits.
    assert!(note.read_with(&cx, |note, cx| note.editor.read(cx).has_composition()));
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(1600));
    cx.run_until_parked();
    assert_eq!(file::read(&path).expect("before unmark").0, "base");

    // unmark_text ends the composition and must emit CompositionEnded so
    // autosave arms without waiting for another edit.
    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.unmark_text(window, cx);
        });
    });
    assert!(!note.read_with(&cx, |note, cx| note.editor.read(cx).has_composition()));
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(1600));
    cx.run_until_parked();

    assert_eq!(file::read(&path).expect("after unmark").0, "base你");
    assert!(!note.read_with(&cx, |note, cx| note.is_dirty(cx)));
}

#[gpui::test]
fn normal_ime_commit_rearms_draft_after_unmark(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;

    let dir = TempDir::new();
    let data = dir.join("data");
    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));

    let window = open_window(cx, "", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");
    let draft_id = note
        .read_with(&cx, |note, _| note.draft_id.clone())
        .expect("pathless note has a draft id");

    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "kanji", Some(5..5), window, cx);
            editor.replace_text_in_range(None, "漢字", window, cx);
        });
    });
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(800));
    cx.run_until_parked();
    assert!(
        drafts::read_from(&data, &draft_id).is_err(),
        "draft must wait until unmark_text finishes the composition"
    );

    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.unmark_text(window, cx);
        });
    });
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(800));
    cx.run_until_parked();

    assert_eq!(
        drafts::read_from(&data, &draft_id).expect("draft saved after unmark"),
        "漢字"
    );
}

#[gpui::test]
fn ime_skipped_unmark_empty_replace_rearms_autosave(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;

    let dir = TempDir::new();
    let path = dir.join("ime-skip-replace.md");
    file::write_atomic(&path, b"a").expect("fixture");
    let window = open_window_with_disk(cx, "a", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");
    cx.simulate_keystrokes("end");
    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "n", Some(1..1), window, cx);
            editor.replace_text_in_range(None, "ん", window, cx);
            editor.replace_text_in_range(None, "", window, cx);
        });
    });
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(1600));
    cx.run_until_parked();
    assert_eq!(file::read(&path).expect("saved").0, "aん");
}

#[gpui::test]
fn ime_skipped_unmark_empty_mark_rearms_autosave(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;

    let dir = TempDir::new();
    let path = dir.join("ime-skip-mark.md");
    file::write_atomic(&path, b"b").expect("fixture");
    let window = open_window_with_disk(cx, "b", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");
    cx.simulate_keystrokes("end");
    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "n", Some(1..1), window, cx);
            editor.replace_text_in_range(None, "ん", window, cx);
            editor.replace_and_mark_text_in_range(None, "", None, window, cx);
        });
    });
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(1600));
    cx.run_until_parked();
    assert_eq!(file::read(&path).expect("saved").0, "bん");
}

#[gpui::test]
fn commit_composition_on_click_rearms_autosave(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;

    let dir = TempDir::new();
    let path = dir.join("ime-click-commit.md");
    file::write_atomic(&path, b"base").expect("fixture");
    let window = open_window_with_disk(cx, "base", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");

    cx.simulate_keystrokes("end");
    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "ni", Some(2..2), window, cx);
            editor.replace_text_in_range(None, "你", window, cx);
        });
    });
    assert!(note.read_with(&cx, |note, cx| note.editor.read(cx).has_composition()));

    // Clicking on the page calls EditorView::commit_composition without
    // unmark_text; autosave must still arm and save the committed text.
    cx.simulate_click(gpui::point(px(200.0), px(200.0)), gpui::Modifiers::none());
    assert!(!note.read_with(&cx, |note, cx| note.editor.read(cx).has_composition()));

    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(1600));
    cx.run_until_parked();
    assert_eq!(file::read(&path).expect("saved after click").0, "base你");
    assert!(!note.read_with(&cx, |note, cx| note.is_dirty(cx)));
}

#[gpui::test]
fn commit_composition_on_click_rearms_draft(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;

    let dir = TempDir::new();
    let data = dir.join("data");
    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));
    let window = open_window(cx, "", None, None);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");
    let draft_id = note
        .read_with(&cx, |note, _| note.draft_id.clone())
        .expect("pathless note has a draft id");

    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "ni", Some(2..2), window, cx);
            editor.replace_text_in_range(None, "你", window, cx);
        });
    });
    cx.simulate_click(gpui::point(px(200.0), px(200.0)), gpui::Modifiers::none());
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(800));
    cx.run_until_parked();
    assert_eq!(
        drafts::read_from(&data, &draft_id).expect("draft saved after click commit"),
        "你"
    );
}

#[gpui::test]
fn ime_skipped_unmark_noop_ranged_replace_rearms_autosave(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;

    let dir = TempDir::new();
    let path = dir.join("ime-skip-noop-range.md");
    file::write_atomic(&path, b"a").expect("fixture");
    let window = open_window_with_disk(cx, "a", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");
    cx.simulate_keystrokes("end");
    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "n", Some(1..1), window, cx);
            editor.replace_text_in_range(None, "ん", window, cx);
            // No-op empty ranged replacement does not bump buffer.revision().
            editor.replace_text_in_range(Some(1..1), "", window, cx);
        });
    });
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(1600));
    cx.run_until_parked();
    assert_eq!(file::read(&path).expect("saved").0, "aん");
}

#[gpui::test]
fn ime_skipped_unmark_same_bytes_replace_rearms_autosave(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;

    let dir = TempDir::new();
    let path = dir.join("ime-skip-same-bytes.md");
    file::write_atomic(&path, b"a").expect("fixture");
    let window = open_window_with_disk(cx, "a", &path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut cx).expect("note root");
    cx.simulate_keystrokes("end");
    cx.update(|window, cx| {
        let editor = note.read(cx).editor.clone();
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "n", Some(1..1), window, cx);
            editor.replace_text_in_range(None, "ん", window, cx);
            // Replacing "a" with "a" does not bump buffer.revision().
            editor.replace_text_in_range(Some(0..1), "a", window, cx);
        });
    });
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(1600));
    cx.run_until_parked();
    assert_eq!(file::read(&path).expect("saved").0, "aん");
}

#[gpui::test]
fn open_note_path_retries_when_open_window_closes_mid_flight(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("race.md");
    file::write_atomic(&path, b"reopened").expect("fixture");

    let first = open_window_with_disk(cx, "reopened", &path);
    cx.update(|cx| {
        // Snapshot sees `first` as open, so the first background pass skips
        // reading the file. Closing `first` before parking forces the retry.
        open_note_path(cx, path.clone());
        let _ = first.update(cx, |_, window, _| window.remove_window());
    });
    cx.run_until_parked();

    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    let reopened = cx.read(|cx| {
        cx.windows()[0]
            .downcast::<NoteWindow>()
            .expect("note window")
    });
    let text = reopened
        .read_with(cx, |note, cx| note.editor.read(cx).text().to_owned())
        .expect("read reopened");
    assert_eq!(text, "reopened");
}

#[gpui::test]
fn open_note_dialog_keeps_pristine_startup_blank_when_read_fails(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let missing = dir.join("missing.md");

    let blank = open_window(cx, "", None, None);
    let mut cx = VisualTestContext::from_window(blank.into(), cx);
    cx.update(|_, cx| set_startup_blank(cx, Some(blank)));

    cx.dispatch_action(Open);
    assert!(cx.did_prompt_for_paths(), "Open must ask for a note");
    cx.simulate_path_prompt_response(|_| Some(vec![missing]));
    cx.run_until_parked();

    let windows = cx.read(|cx| cx.windows());
    assert_eq!(
        windows.len(),
        2,
        "read error via Open dialog must keep pristine startup blank open"
    );
    assert!(windows.iter().any(|w| w.window_id() == blank.window_id()));
    let error_window = windows
        .into_iter()
        .find(|w| w.window_id() != blank.window_id())
        .expect("error window");
    let has_error = error_window
        .read::<NoteWindow, _, _>(&cx, |note, cx| note.read(cx).error.is_some())
        .expect("read error window");
    assert!(has_error);
}

#[test]
fn parse_launch_arg_accepts_any_non_flag_path() {
    assert_eq!(
        parse_launch_arg(std::ffi::OsStr::new("notes/draft.qmd")),
        Some(PathBuf::from("notes/draft.qmd"))
    );
    assert_eq!(
        parse_launch_arg(std::ffi::OsStr::new("notes/README")),
        Some(PathBuf::from("notes/README"))
    );
    assert_eq!(parse_launch_arg(std::ffi::OsStr::new("")), None);
    assert_eq!(parse_launch_arg(std::ffi::OsStr::new("--open")), None);
    assert_eq!(parse_launch_arg(std::ffi::OsStr::new("-psn_0_1234")), None);
}

#[test]
fn load_version_entries_is_lazy_and_detail_counts_words_and_diff() {
    let dir = TempDir::new();
    let note = dir.join("note.md");
    let content = "# Heading\n\n- one two\n日本語";
    backups::snapshot(&dir.0, &note, content.as_bytes()).expect("snapshot");
    let entries = overlays::load_version_entries(&dir.0, &note);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].summary, format!("{} bytes", content.len()));

    let detail =
        overlays::load_version_detail(0, &entries[0].path, "# Heading\n\n- one three\n日本語")
            .expect("detail");
    let mut blocks = Vec::new();
    pilcrow_core::scan_blocks(content, &mut blocks);
    let expected = pilcrow_core::stats::count_words(content, &blocks);
    assert_eq!(detail.words, expected);
    assert_eq!(detail.diff.added, 1);
    assert_eq!(detail.diff.removed, 1);
    assert!(
        detail
            .diff
            .rows
            .iter()
            .any(|r| r.kind == overlays::DiffKind::Removed && r.text == "- one two")
    );
    assert!(
        detail
            .diff
            .rows
            .iter()
            .any(|r| r.kind == overlays::DiffKind::Added && r.text == "- one three")
    );
}

#[gpui::test]
fn the_registry_reserve_open_refuses_an_opening_identity(cx: &mut TestAppContext) {
    let window: AnyWindowHandle = open_window(cx, "save-as", None, None).into();
    let identity = Path::new("/tmp/pilcrow-reserve-open-vs-opening.md");
    cx.update(|cx| {
        let token = reserve_opening(cx, identity).expect("opening reservation");
        assert!(
            !reserve_open(cx, identity, window),
            "Save As must not reserve a path while another window is opening it"
        );
        assert_eq!(lookup_open(cx, identity), None);
        drop(token);
        assert!(
            reserve_open(cx, identity, window),
            "Save As must succeed once the opening reservation drops"
        );
    });
}

#[gpui::test]
fn finish_save_refuses_adoption_of_an_opening_identity(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let target_path = dir.join("target.md");
    let chosen_path = dir.join("chosen.md");
    file::write_atomic(&target_path, b"opening note").expect("target");
    file::write_atomic(&chosen_path, b"chosen").expect("chosen");
    let target_id = file::identity(&target_path).expect("target id");
    let chosen_id = file::identity(&chosen_path).expect("chosen id");
    let disk = file::stamp(&chosen_path).expect("stamp").expect("exists");

    let draft_id = drafts::new_id();
    drafts::save_to(&data, &draft_id, "draft text").expect("draft");

    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));
    let untitled = cx.update(|cx| {
        open_note_window(
            cx,
            "draft text".to_owned(),
            None,
            None,
            None,
            None,
            Some(draft_id.clone()),
            true,
            None,
        )
    });
    let untitled = finish_open(cx, untitled);
    let mut cx = VisualTestContext::from_window(untitled.into(), cx);
    let note = untitled.root(&mut cx).expect("note root");
    let handle: AnyWindowHandle = untitled.into();
    let opening_token = cx
        .update(|_, cx| reserve_opening(cx, &target_id))
        .expect("target opening token");
    assert!(cx.update(|_, cx| reserve_open(cx, &chosen_id, handle)));

    cx.update(|_, cx| {
        note.update(cx, |note, cx| {
            let generation = note
                .save
                .begin(chosen_path.clone(), Arc::from("draft text"), true);
            note.finish_save(
                SaveCompletion {
                    path: chosen_path.clone(),
                    identity: Some(chosen_id.clone()),
                    handle: Some(handle),
                    generation,
                    snapshot: Arc::from("draft text"),
                    from_conflict: false,
                    autosave: false,
                    result: Ok((disk, Some(target_id.clone()))),
                },
                cx,
            );
        });
    });
    cx.run_until_parked();

    let (path, identity, recovered, kept_draft, error) = cx.update(|_, cx| {
        let n = note.read(cx);
        (
            n.path().map(Path::to_path_buf),
            n.identity.clone(),
            n.recovered,
            n.draft_id.clone(),
            n.error().map(str::to_owned),
        )
    });
    assert!(path.is_none());
    assert!(identity.is_none());
    assert!(recovered);
    assert_eq!(kept_draft.as_deref(), Some(draft_id.as_str()));
    assert!(
        error
            .as_deref()
            .is_some_and(|e| e.contains("already open in another window")),
        "expected already-open error, got {error:?}"
    );
    drop(opening_token);
}

#[gpui::test]
fn export_html_refuses_an_opening_identity(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let source_path = dir.join("source.md");
    let target_html = dir.join("opening.html");
    file::write_atomic(&source_path, b"# Source").expect("source");
    file::write_atomic(&target_html, b"opening content").expect("target");
    let target_id = file::identity(&target_html).expect("target id");

    let window = open_window_with_disk(cx, "# Source", &source_path);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let opening_token = cx
        .update(|_, cx| reserve_opening(cx, &target_id))
        .expect("opening token");

    cx.dispatch_action(ExportHtml);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| Some(target_html.clone()));
    cx.run_until_parked();

    assert_eq!(
        file::read(&target_html).expect("target intact").0,
        "opening content",
        "export must not overwrite a file that is currently opening"
    );
    let note = window.root(&mut cx).expect("root");
    assert!(
        note.read_with(&cx, |note, _| note.error.clone())
            .is_some_and(|error| error.contains("Not exporting over the open note")),
        "export must report the opening conflict"
    );
    drop(opening_token);
}

#[gpui::test]
fn open_note_path_does_not_spin_while_identity_is_opening(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("opening.md");
    file::write_atomic(&path, b"in flight").expect("fixture");
    let identity = file::identity(&path).expect("identity");

    let token = cx
        .update(|cx| reserve_opening(cx, &identity))
        .expect("opening reservation");
    cx.update(|cx| open_note_path(cx, path.clone()));
    cx.run_until_parked();

    assert!(
        cx.read(|cx| cx.windows().is_empty()),
        "duplicate open_note_path must not open a second window while reserved as opening"
    );
    drop(token);
}

#[gpui::test]
fn recovered_drafts_cascade_window_positions(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let root = dir.join("data");
    drafts::save_to(&root, &drafts::new_id(), "first draft").expect("first draft");
    drafts::save_to(&root, &drafts::new_id(), "second draft").expect("second draft");

    cx.update(|cx| {
        cx.set_global(AppDataRoot(root.clone()));
        install(cx);
        let count = recover_drafts(cx);
        assert_eq!(count, 2);
    });
    cx.run_until_parked();

    let origins: Vec<(f32, f32)> = cx.update(|cx| {
        cx.windows()
            .into_iter()
            .filter_map(|handle| {
                handle
                    .update(cx, |_, window, _| {
                        let bounds = window.window_bounds().get_bounds();
                        (f32::from(bounds.origin.x), f32::from(bounds.origin.y))
                    })
                    .ok()
            })
            .collect()
    });
    assert_eq!(origins.len(), 2);
    assert_ne!(
        origins[0], origins[1],
        "multiple recovered drafts should cascade instead of stacking at {origins:?}"
    );
    assert_eq!(origins[1].0 - origins[0].0, 24.0);
    assert_eq!(origins[1].1 - origins[0].1, 24.0);
}

#[gpui::test]
fn restore_session_skips_identities_that_are_opening(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let root = dir.join("data");
    let path = dir.join("opening.md");
    file::write_atomic(&path, b"opening words").expect("fixture");
    let identity = file::identity(&path).expect("identity");
    session::save(
        &root,
        &session::Session {
            windows: vec![session::SavedWindow {
                path: path.clone(),
                ..session::SavedWindow::default()
            }],
            recent: Vec::new(),
        },
    )
    .expect("save session");

    let token = cx
        .update(|cx| reserve_opening(cx, &identity))
        .expect("opening reservation");
    let opened = cx.update(|cx| {
        cx.set_global(AppDataRoot(root.clone()));
        restore_session(cx)
    });
    cx.run_until_parked();
    assert_eq!(
        opened, 0,
        "restore_session must not count an identity that is already opening"
    );
    assert!(cx.read(|cx| cx.windows().is_empty()));
    drop(token);
}

#[gpui::test]
fn startup_blank_pending_closes_blank_window_when_dismissed_before_resolution(
    cx: &mut TestAppContext,
) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let path = dir.join("external.md");
    file::write_atomic(&path, b"external note").expect("fixture");

    cx.update(|cx| {
        cx.set_global(AppDataRoot(data.clone()));
        let empty = InitialNote {
            text: String::new(),
            path: None,
            identity: None,
            disk: None,
            failed_path: None,
            error: None,
        };
        open_startup_windows(cx, empty, false, false);
        assert!(
            cx.try_global::<StartupBlankPending>()
                .is_some_and(|pending| pending.0),
            "blank fallback should mark StartupBlankPending while opening"
        );
        // External open dismisses the blank before the blank window task resolves.
        open_note_path(cx, path.clone());
    });
    cx.run_until_parked();

    assert!(
        cx.read(|cx| cx
            .try_global::<StartupBlankPending>()
            .is_some_and(|pending| !pending.0)),
        "StartupBlankPending must clear after resolution"
    );
    let windows = cx.read(|cx| cx.windows());
    assert_eq!(
        windows.len(),
        1,
        "startup blank must close once it resolves after an external open dismissed it"
    );
    let text = windows[0]
        .read::<NoteWindow, _, _>(cx, |note, cx| {
            note.read(cx).editor.read(cx).text().to_owned()
        })
        .expect("read external note");
    assert_eq!(text, "external note");
}

#[gpui::test]
fn should_open_on_reopen_waits_for_pending_opens(cx: &mut TestAppContext) {
    cx.update(|cx| {
        assert!(should_open_on_reopen(cx));
        let token = begin_pending_open(cx);
        assert!(has_pending_opens(cx));
        assert!(
            !should_open_on_reopen(cx),
            "on_reopen must not spawn a blank window while an async open is in flight"
        );
        drop(token);
        assert!(!has_pending_opens(cx));
        assert!(should_open_on_reopen(cx));
    });
}

#[gpui::test]
fn launch_note_opens_before_recovered_drafts(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let launch_path = dir.join("launch.md");
    file::write_atomic(&launch_path, b"launch content").expect("launch note");
    let launch_identity = file::identity(&launch_path).expect("launch id");
    let (launch_text, launch_disk) = file::read(&launch_path).expect("read launch note");
    drafts::save_to(&data, &drafts::new_id(), "leftover draft").expect("draft");

    cx.update(|cx| {
        cx.set_global(AppDataRoot(data.clone()));
        let launch_note = InitialNote {
            text: launch_text,
            path: Some(launch_path.clone()),
            identity: Some(launch_identity),
            disk: Some(launch_disk),
            failed_path: None,
            error: None,
        };
        open_startup_windows(cx, launch_note, true, false);
    });
    cx.run_until_parked();

    let texts: Vec<String> = cx.update(|cx| {
        cx.windows()
            .into_iter()
            .filter_map(|handle| {
                handle.downcast::<NoteWindow>().and_then(|note_window| {
                    note_window
                        .read_with(cx, |note, cx| note.editor.read(cx).text().to_owned())
                        .ok()
                })
            })
            .collect()
    });
    assert_eq!(texts, vec!["launch content", "leftover draft"]);
}

#[gpui::test]
fn dirty_titled_quit_journal_is_durable_and_skips_clipboard_fallback(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let path = dir.join("titled.md");
    file::write_atomic(&path, b"original").expect("fixture");
    cx.update(|cx| cx.set_global(AppDataRoot(data.clone())));

    let window = open_window_with_disk(cx, "original", &path);
    {
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        vcx.simulate_keystrokes("end");
        vcx.simulate_input(" edited");
    }

    let (work, clipboard) = cx.update(prepare_quit);
    assert_eq!(work.len(), 1);
    assert!(
        work[0].journal.is_some(),
        "recovery journal should be written"
    );
    assert!(
        clipboard.is_empty(),
        "successful recovery journal must mark note durable and never trigger clipboard fallback: {clipboard:?}"
    );
    finish_quit(work);
    let (saved, _) = file::read(&path).expect("saved on quit");
    assert_eq!(saved, "original edited");
}

#[gpui::test]
fn other_platform_quote_shifted_fallback_and_palette_ctrl_n(cx: &mut TestAppContext) {
    cx.update(|cx| {
        pilcrow_commands::install_app_keybindings_for(cx, pilcrow_commands::Platform::Other);
    });
    let window = open_window(cx, "hello quote", None, None);
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut vcx).expect("note root");

    // On Linux/Windows US keyboards Shift+. folds into `>`; `ctrl->` must
    // dispatch Quote while `ctrl-shift-.` remains the last (displayed) binding.
    let quote_bindings = vcx
        .update(|window, _| window.bindings_for_action(&pilcrow_commands::editor_actions::Quote));
    assert!(quote_bindings.len() >= 2);
    let last_stroke = quote_bindings.last().unwrap().keystrokes()[0].clone();
    assert_eq!(last_stroke.key(), ".");
    assert!(last_stroke.modifiers().shift);

    vcx.simulate_keystrokes("ctrl->");
    assert_eq!(
        note.read_with(&vcx, |note, cx| note.editor.read(cx).text().to_owned()),
        "> hello quote"
    );

    // Open Command Palette and press Ctrl+N: must move selection down, NOT
    // dispatch NoteWindow's Ctrl+N -> NewNote to open a second window.
    vcx.dispatch_action(ToggleCommandPalette);
    assert!(vcx.debug_bounds("command-palette").is_some());
    let windows_before = vcx.update(|_, cx| cx.windows().len());
    vcx.simulate_keystrokes("ctrl-n");
    vcx.run_until_parked();
    let windows_after = vcx.update(|_, cx| cx.windows().len());
    assert_eq!(
        windows_after, windows_before,
        "Ctrl+N inside Command Palette must not open a new window"
    );
    assert_eq!(
        note.read_with(&vcx, |note, _| note
            .palette
            .as_ref()
            .expect("palette open")
            .selected),
        1
    );
    vcx.simulate_keystrokes("ctrl-p");
    assert_eq!(
        note.read_with(&vcx, |note, _| note
            .palette
            .as_ref()
            .expect("palette open")
            .selected),
        0
    );
    // Ctrl+Shift+P still toggles the Command Palette closed.
    vcx.simulate_keystrokes("ctrl-shift-p");
    assert!(vcx.debug_bounds("command-palette").is_none());
}

#[test]
fn windows_illegal_filename_characters_and_trailing_dots_are_sanitized() {
    assert_eq!(safe_file_stem("What is Pilcrow?"), "What is Pilcrow-");
    assert_eq!(
        safe_file_stem("\"Draft\" <1> | *a*..."),
        "-Draft- -1- - -a-"
    );
    assert_eq!(safe_file_stem("a\x00b\x1fc . . "), "a-b-c");
    assert_eq!(safe_file_stem("...   "), "note");
    assert_eq!(safe_file_stem("CON"), "CON-note");
    assert_eq!(safe_file_stem("nul"), "nul-note");
    assert_eq!(safe_file_stem("COM1"), "COM1-note");
    assert_eq!(safe_file_stem("lpt9.txt"), "lpt9-note.txt");
}

#[gpui::test]
fn suggested_save_name_sanitizes_windows_illegal_characters(cx: &mut TestAppContext) {
    let window = open_window(cx, "# What is Pilcrow? <1>", None, None);
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut vcx).expect("note root");
    let suggested = note.read_with(&vcx, |note, cx| note.suggested_save_name(cx));
    assert_eq!(suggested, "What is Pilcrow- -1-.md");

    let window2 = open_window(cx, "# ...", None, None);
    let mut vcx2 = VisualTestContext::from_window(window2.into(), cx);
    let note2 = window2.root(&mut vcx2).expect("note root 2");
    assert_eq!(
        note2.read_with(&vcx2, |note, cx| note.suggested_save_name(cx)),
        "Untitled.md"
    );

    let window3 = open_window(cx, "# CON", None, None);
    let mut vcx3 = VisualTestContext::from_window(window3.into(), cx);
    let note3 = window3.root(&mut vcx3).expect("note root 3");
    assert_eq!(
        note3.read_with(&vcx3, |note, cx| note.suggested_save_name(cx)),
        "CON-note.md"
    );

    let window4 = open_window(cx, "# .md", None, None);
    let mut vcx4 = VisualTestContext::from_window(window4.into(), cx);
    let note4 = window4.root(&mut vcx4).expect("note root 4");
    assert_eq!(
        note4.read_with(&vcx4, |note, cx| note.suggested_save_name(cx)),
        "Untitled.md"
    );
}

#[gpui::test]
fn editing_after_save_conflict_clears_stale_conflict_banner_error(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let path = dir.join("conflict-clear.md");
    file::write_atomic(&path, b"disk v1").expect("v1");

    let window = open_window_with_disk(cx, "disk v1", &path);
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut vcx).expect("note root");

    // External modification triggers a conflict on Save.
    file::write_atomic(&path, b"external v2").expect("v2");
    vcx.simulate_keystrokes("end");
    vcx.simulate_input(" local");
    vcx.dispatch_action(Save);
    vcx.run_until_parked();
    assert!(note.read_with(&vcx, |note, _| note.conflict && note.error.is_some()));

    // Making another edit must clear both the conflict permit AND the stale
    // "Save again to overwrite it." banner error on the next render.
    vcx.simulate_input("!");
    let _ = vcx.refresh();
    note.read_with(&vcx, |note, _| {
        assert!(!note.conflict, "conflict flag should clear on edit");
        assert!(
            note.error.is_none(),
            "stale conflict banner text lingered after edit: {:?}",
            note.error
        );
    });

    // Also verify calling Save immediately after editing (before a render frame)
    // clears `self.error` synchronously alongside `self.conflict`.
    file::write_atomic(&path, b"external v3").expect("v3");
    vcx.dispatch_action(Save);
    vcx.run_until_parked();
    assert!(note.read_with(&vcx, |note, _| note.conflict && note.error.is_some()));
    vcx.update(|window, cx| {
        note.update(cx, |note, cx| {
            note.editor.update(cx, |editor, cx| {
                editor.replace_document_undoable("disk v1 local!?", window, cx);
            });
            note.save(&Save, window, cx);
            assert!(!note.conflict);
            assert!(
                note.error.is_none(),
                "save() after edit must clear stale conflict error immediately: {:?}",
                note.error
            );
        });
    });
}

#[test]
fn compute_line_diff_handles_lcs_context_collapsing_and_truncation() {
    // Identical texts produce zero rows.
    let same = overlays::compute_line_diff("a\nb\n", "a\nb\n");
    assert_eq!(same.added, 0);
    assert_eq!(same.removed, 0);
    assert!(same.rows.is_empty());

    // Trailing-newline-only difference must NOT report "Matches current note".
    let added_nl = overlays::compute_line_diff("a\nb", "a\nb\n");
    assert_eq!(added_nl.added, 1);
    assert_eq!(added_nl.removed, 0);
    assert!(!added_nl.rows.is_empty());
    let removed_nl = overlays::compute_line_diff("a\nb\n", "a\nb");
    assert_eq!(removed_nl.added, 0);
    assert_eq!(removed_nl.removed, 1);
    assert!(!removed_nl.rows.is_empty());

    // Long unchanged middle collapses into a separator row.
    let mut old_lines = Vec::new();
    let mut new_lines = Vec::new();
    for i in 0..30 {
        old_lines.push(format!("line {i}"));
        if i == 15 {
            new_lines.push("line 15 edited".to_owned());
        } else {
            new_lines.push(format!("line {i}"));
        }
    }
    let diff = overlays::compute_line_diff(&old_lines.join("\n"), &new_lines.join("\n"));
    assert_eq!(diff.added, 1);
    assert_eq!(diff.removed, 1);
    assert!(
        diff.rows
            .iter()
            .any(|r| r.kind == overlays::DiffKind::Separator),
        "long unchanged runs should collapse into separators: {:?}",
        diff.rows
    );

    // Huge rewrite (> 250k DP cells) falls back cleanly and bounds displayed rows.
    let huge_old = (0..600)
        .map(|i| format!("old {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let huge_new = (0..600)
        .map(|i| format!("new {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let huge_diff = overlays::compute_line_diff(&huge_old, &huge_new);
    assert_eq!(huge_diff.added, 600);
    assert_eq!(huge_diff.removed, 600);
    assert!(huge_diff.truncated);
    assert_eq!(huge_diff.rows.len(), 200);
}

#[gpui::test]
fn browse_versions_switches_selection_lazily_and_toggles_diff_and_full_views(
    cx: &mut TestAppContext,
) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let path = dir.join("lazy.md");
    file::write_atomic(&path, b"alpha\nbeta\ngamma").expect("disk");
    backups::snapshot(&data, &path, b"alpha\nold-beta\ngamma").expect("snap 1");
    std::thread::sleep(std::time::Duration::from_millis(2));
    backups::snapshot(&data, &path, b"alpha\nbeta\nold-gamma").expect("snap 2");

    cx.update(|cx| cx.set_global(AppDataRoot(data)));
    let window = open_window_with_disk(cx, "alpha\nbeta\ngamma", &path);
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut vcx).expect("note root");

    vcx.dispatch_action(BrowseVersions);
    vcx.run_until_parked();
    note.read_with(&vcx, |note, _| {
        let modal = note.versions_modal.as_ref().expect("modal open");
        assert_eq!(modal.entries.len(), 2);
        let loaded = modal.loaded.as_ref().expect("first snapshot loaded");
        assert_eq!(loaded.index, 0);
        assert_eq!(&*loaded.text, "alpha\nbeta\nold-gamma");
        assert_eq!(loaded.diff.added, 1);
        assert_eq!(loaded.diff.removed, 1);
    });

    // Navigate down to load the second snapshot lazily.
    vcx.simulate_keystrokes("down");
    vcx.run_until_parked();
    note.read_with(&vcx, |note, _| {
        let modal = note.versions_modal.as_ref().expect("modal open");
        assert_eq!(modal.selected, 1);
        let loaded = modal.loaded.as_ref().expect("second snapshot loaded");
        assert_eq!(loaded.index, 1);
        assert_eq!(&*loaded.text, "alpha\nold-beta\ngamma");
    });

    // Toggle to Full view and back to Diff view.
    let full_bounds = vcx
        .debug_bounds("versions-mode-full")
        .expect("Full mode button");
    vcx.simulate_click(full_bounds.center(), gpui::Modifiers::none());
    assert_eq!(
        note.read_with(&vcx, |note, _| note
            .versions_modal
            .as_ref()
            .unwrap()
            .view_mode),
        overlays::VersionViewMode::Full
    );
    let diff_bounds = vcx
        .debug_bounds("versions-mode-diff")
        .expect("Diff mode button");
    vcx.simulate_click(diff_bounds.center(), gpui::Modifiers::none());
    assert_eq!(
        note.read_with(&vcx, |note, _| note
            .versions_modal
            .as_ref()
            .unwrap()
            .view_mode),
        overlays::VersionViewMode::Diff
    );
}

#[gpui::test]
fn browse_versions_enter_while_loading_or_on_error_does_not_dismiss_modal(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let data = dir.join("data");
    let path = dir.join("enter-guard.md");
    file::write_atomic(&path, b"current").expect("disk");
    backups::snapshot(&data, &path, b"older").expect("snap 1");
    std::thread::sleep(std::time::Duration::from_millis(2));
    backups::snapshot(&data, &path, b"newer").expect("snap 2");

    cx.update(|cx| cx.set_global(AppDataRoot(data)));
    let window = open_window_with_disk(cx, "current", &path);
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut vcx).expect("note root");

    vcx.dispatch_action(BrowseVersions);
    vcx.run_until_parked();

    // Move selection down to trigger async load, then press Enter immediately
    // BEFORE the background load finishes: modal must remain open and note unchanged.
    vcx.update(|window, cx| {
        note.update(cx, |note, cx| {
            note.select_version(1, cx);
            let m = note.versions_modal.as_ref().expect("modal");
            assert!(m.loading_selected && m.loaded.is_none());
            note.restore_selected_version(window, cx);
        });
    });
    assert!(
        note.read_with(&vcx, |note, _| note.versions_modal.is_some()),
        "Enter while snapshot is still loading must not dismiss the modal"
    );
    assert_eq!(
        note.read_with(&vcx, |note, cx| note.editor.read(cx).text().to_owned()),
        "current"
    );

    // Once loaded, simulate a load error state: Enter must still stay open.
    vcx.run_until_parked();
    vcx.update(|_, cx| {
        note.update(cx, |note, _| {
            let m = note.versions_modal.as_mut().expect("modal");
            m.loaded = None;
            m.selected_error = Some("Unreadable".into());
        });
    });
    vcx.simulate_keystrokes("enter");
    assert!(
        note.read_with(&vcx, |note, _| note.versions_modal.is_some()),
        "Enter on error state must not dismiss the modal"
    );

    // Re-select entry 0, let it load, then Enter restores and closes cleanly.
    vcx.simulate_keystrokes("up");
    vcx.run_until_parked();
    vcx.simulate_keystrokes("enter");
    assert!(note.read_with(&vcx, |note, _| note.versions_modal.is_none()));
    assert_eq!(
        note.read_with(&vcx, |note, cx| note.editor.read(cx).text().to_owned()),
        "newer"
    );
}

#[test]
fn session_word_delta_formats_quietly_only_when_nonzero() {
    let base = pilcrow_core::Stats {
        words: 10,
        chars: 50,
        reading_seconds: 3,
    };
    assert_eq!(session_word_delta_label(10, 10), None);
    assert_eq!(footer_stats_label(base, 10), base.footer_label());

    assert_eq!(session_word_delta_label(11, 10).as_deref(), Some("+1 word"));
    assert_eq!(
        session_word_delta_label(15, 10).as_deref(),
        Some("+5 words")
    );
    assert_eq!(session_word_delta_label(9, 10).as_deref(), Some("-1 word"));
    assert_eq!(session_word_delta_label(6, 10).as_deref(), Some("-4 words"));
    assert_eq!(
        footer_stats_label(base, 7),
        format!("{} · +3 words", base.footer_label())
    );
}

#[gpui::test]
fn note_window_tracks_session_word_delta_after_stats_pause(cx: &mut TestAppContext) {
    let window = open_window(cx, "one two", None, None);
    let mut vcx = VisualTestContext::from_window(window.into(), cx);
    let note = window.root(&mut vcx).expect("note root");

    assert_eq!(note.read_with(&vcx, |note, _| note.session_start_words), 2);
    vcx.simulate_keystrokes("end");
    vcx.simulate_input(" three four five");
    vcx.background_executor
        .advance_clock(std::time::Duration::from_millis(300));
    vcx.run_until_parked();
    let label = note.read_with(&vcx, |note, cx| {
        footer_stats_label(note.editor.read(cx).stats(), note.session_start_words)
    });
    assert!(
        label.ends_with("· +3 words"),
        "expected session word delta in footer label, got: {label}"
    );
}
