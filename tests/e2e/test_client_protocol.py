"""Client-protocol and harness tests that do not need a real window.

These exercise the transport itself (a timed-out request must not leave a
stale response in the receive buffer for the next command) and harness guards
and environment propagation.
"""

from __future__ import annotations

import json
import shutil
import socket
import sys
import tempfile
import threading
import time
from pathlib import Path
from typing import Any

import pytest

from conftest import _Launch, _child_env, _shutdown
from pilcrow import DriverTimeout, Pilcrow

pytestmark = pytest.mark.e2e


def _read_request(conn: socket.socket) -> dict[str, Any]:
    data = b""
    while b"\n" not in data:
        chunk = conn.recv(65536)
        if not chunk:
            raise EOFError("client closed")
        data += chunk
    line, _rest = data.split(b"\n", 1)
    return json.loads(line)


def _serve_delayed_then_fresh(
    listener: socket.socket, requests: list[dict[str, Any]]
) -> None:
    first, _ = listener.accept()
    with first:
        request = _read_request(first)
        requests.append(request)
        # Answer after the client's short deadline has expired.
        time.sleep(0.2)
        try:
            response = {"id": request["id"], "ok": True, "result": {"stale": True}}
            first.sendall(json.dumps(response).encode() + b"\n")
        except OSError:
            pass

    second, _ = listener.accept()
    with second:
        request = _read_request(second)
        requests.append(request)
        response = {
            "id": request["id"],
            "ok": True,
            "result": {"title": "fresh", "focused": True},
        }
        second.sendall(json.dumps(response).encode() + b"\n")


def test_timeout_reconnects_instead_of_reading_the_old_response(tmp_path: Path) -> None:
    if not hasattr(socket, "AF_UNIX"):
        pytest.skip("AF_UNIX sockets are not available on this platform")
    # pytest's tmp_path can exceed the short AF_UNIX path limit; keep the socket
    # in its own short-lived directory and use tmp_path only for artifacts.
    socket_dir = Path(tempfile.mkdtemp(prefix="pc-sock-"))
    socket_path = socket_dir / "driver.sock"
    listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    listener.bind(str(socket_path))
    listener.listen(2)
    requests: list[dict[str, Any]] = []
    thread = threading.Thread(
        target=_serve_delayed_then_fresh,
        args=(listener, requests),
        daemon=True,
    )
    thread.start()

    client = Pilcrow.connect(
        socket_path,
        "test-token",
        artifacts=tmp_path / "artifacts",
        timeout=0.5,
        connect_timeout=1.0,
    )
    try:
        with pytest.raises(DriverTimeout):
            client.status(timeout=0.05)

        # The retry must travel on a new connection with a new id, not consume
        # the late response from the timed-out connection.
        result = client.status()
        assert result["title"] == "fresh"
        thread.join(timeout=1.0)
        assert len(requests) == 2, requests
        assert requests[0]["id"] == 1, requests
        assert requests[1]["id"] == 2, requests
    finally:
        client.close()
        listener.close()
        thread.join(timeout=1.0)
        shutil.rmtree(socket_dir, ignore_errors=True)


def test_a_passed_test_fails_teardown_when_the_app_exits_nonzero(
    tmp_path: Path,
) -> None:
    class FakeProc:
        def poll(self) -> int:
            return 3

        def wait(self, timeout: float | None = None) -> int:
            return 3

    class FakeClient:
        closed = True

        def close(self) -> None:
            pass

    class Report:
        outcome = "passed"
        duration = 0.1

    class Node:
        rep_call = Report()

    class Request:
        node = Node()

    artifacts = tmp_path / "artifacts"
    artifacts.mkdir()
    run_dir = tmp_path / "run"
    run_dir.mkdir()
    state = _Launch(
        test_id="fake-test",
        artifacts=artifacts,
        run_dir=run_dir,
        home=run_dir,
        data=run_dir,
        tmp=run_dir,
        note=run_dir / "note.md",
        socket_path=run_dir / "driver.sock",
        proc=FakeProc(),
        client=FakeClient(),
    )

    problems = _shutdown(state, Request())  # type: ignore[arg-type]

    assert problems == ["app exited with status 3"], problems
    report = json.loads((artifacts / "report.json").read_text(encoding="utf-8"))
    assert report["outcome"] == "failed", report
    assert report["exit_code"] == 3, report
    assert report["teardown_error"] == "app exited with status 3", report


def _make_launch(tmp_path: Path) -> _Launch:
    artifacts = tmp_path / "artifacts"
    artifacts.mkdir(exist_ok=True)
    run_dir = tmp_path / "run"
    run_dir.mkdir(exist_ok=True)
    home = run_dir / "home"
    home.mkdir(exist_ok=True)
    return _Launch(
        test_id="fake-test",
        artifacts=artifacts,
        run_dir=run_dir,
        home=home,
        data=run_dir / "data",
        tmp=run_dir / "tmp",
        note=run_dir / "note.md",
        socket_path=run_dir / "driver.sock",
    )


def test_af_unix_protocol_test_skips_when_af_unix_is_unavailable(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    monkeypatch.delattr(socket, "AF_UNIX", raising=False)
    with pytest.raises(pytest.skip.Exception, match="AF_UNIX"):
        test_timeout_reconnects_instead_of_reading_the_old_response(tmp_path)


def test_child_env_preserves_explicit_xauthority(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    host_home = tmp_path / "host-home"
    host_home.mkdir()
    (host_home / ".Xauthority").write_bytes(b"cookie")
    custom_auth = tmp_path / "custom.Xauthority"
    monkeypatch.setattr(sys, "platform", "linux")
    monkeypatch.setenv("HOME", str(host_home))
    monkeypatch.setenv("XAUTHORITY", str(custom_auth))

    state = _make_launch(tmp_path)
    env = _child_env(state, "token")

    assert env["HOME"] == str(state.home)
    assert env["XAUTHORITY"] == str(custom_auth)


@pytest.mark.parametrize("initial_value", [None, "", "   "])
def test_child_env_forwards_host_xauthority_on_linux(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, initial_value: str | None
) -> None:
    host_home = tmp_path / "host-home"
    host_home.mkdir()
    host_auth = host_home / ".Xauthority"
    host_auth.write_bytes(b"cookie")
    monkeypatch.setattr(sys, "platform", "linux")
    monkeypatch.setenv("HOME", str(host_home))
    if initial_value is None:
        monkeypatch.delenv("XAUTHORITY", raising=False)
    else:
        monkeypatch.setenv("XAUTHORITY", initial_value)

    state = _make_launch(tmp_path)
    env = _child_env(state, "token")

    assert env["HOME"] == str(state.home)
    assert env["XAUTHORITY"] == str(host_auth)


def test_child_env_resolves_relative_host_home_for_xauthority(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    host_home = tmp_path / "host-home"
    host_home.mkdir()
    host_auth = host_home / ".Xauthority"
    host_auth.write_bytes(b"cookie")
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(sys, "platform", "linux")
    monkeypatch.setenv("HOME", "host-home")
    monkeypatch.delenv("XAUTHORITY", raising=False)

    state = _make_launch(tmp_path)
    env = _child_env(state, "token")

    assert env["HOME"] == str(state.home)
    assert env["XAUTHORITY"] == str(host_auth)


def test_child_env_omits_xauthority_on_is_file_oserror(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    host_home = tmp_path / "host-home"
    host_home.mkdir()
    host_auth = host_home / ".Xauthority"
    host_auth.write_bytes(b"cookie")
    monkeypatch.setattr(sys, "platform", "linux")
    monkeypatch.setenv("HOME", str(host_home))
    monkeypatch.delenv("XAUTHORITY", raising=False)

    real_is_file = Path.is_file

    def raising_is_file(self: Path) -> bool:
        if self == host_auth:
            raise PermissionError(13, "Permission denied", str(self))
        return real_is_file(self)

    monkeypatch.setattr(Path, "is_file", raising_is_file)

    state = _make_launch(tmp_path)
    env = _child_env(state, "token")

    assert env["HOME"] == str(state.home)
    assert "XAUTHORITY" not in env


@pytest.mark.parametrize("initial_value", [None, "   "])
def test_child_env_omits_xauthority_when_host_file_is_missing(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, initial_value: str | None
) -> None:
    host_home = tmp_path / "host-home"
    host_home.mkdir()
    monkeypatch.setattr(sys, "platform", "linux")
    monkeypatch.setenv("HOME", str(host_home))
    if initial_value is None:
        monkeypatch.delenv("XAUTHORITY", raising=False)
    else:
        monkeypatch.setenv("XAUTHORITY", initial_value)

    state = _make_launch(tmp_path)
    env = _child_env(state, "token")

    assert env["HOME"] == str(state.home)
    assert "XAUTHORITY" not in env


@pytest.mark.parametrize("home_value", [None, "", "   "])
def test_child_env_omits_xauthority_when_host_home_is_unset_or_blank(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, home_value: str | None
) -> None:
    monkeypatch.setattr(sys, "platform", "linux")
    if home_value is None:
        monkeypatch.delenv("HOME", raising=False)
    else:
        monkeypatch.setenv("HOME", home_value)
    monkeypatch.delenv("XAUTHORITY", raising=False)

    state = _make_launch(tmp_path)
    env = _child_env(state, "token")

    assert env["HOME"] == str(state.home)
    assert "XAUTHORITY" not in env


def test_child_env_omits_xauthority_when_path_is_a_directory(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    host_home = tmp_path / "host-home"
    (host_home / ".Xauthority").mkdir(parents=True)
    monkeypatch.setattr(sys, "platform", "linux")
    monkeypatch.setenv("HOME", str(host_home))
    monkeypatch.delenv("XAUTHORITY", raising=False)

    state = _make_launch(tmp_path)
    env = _child_env(state, "token")

    assert env["HOME"] == str(state.home)
    assert "XAUTHORITY" not in env


@pytest.mark.parametrize("platform_name", ["darwin", "win32"])
def test_child_env_does_not_synthesize_xauthority_off_linux(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, platform_name: str
) -> None:
    host_home = tmp_path / "host-home"
    host_home.mkdir()
    (host_home / ".Xauthority").write_bytes(b"cookie")
    monkeypatch.setattr(sys, "platform", platform_name)
    monkeypatch.setenv("HOME", str(host_home))
    monkeypatch.delenv("XAUTHORITY", raising=False)

    state = _make_launch(tmp_path)
    env = _child_env(state, "token")

    assert env["HOME"] == str(state.home)
    assert "XAUTHORITY" not in env
