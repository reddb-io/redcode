"""Benchmark Redcode GPUI on a private Windows desktop. Requires Python 3.10+, pywin32 and psutil."""
import argparse
import hashlib
import json
import os
import shutil
import statistics
import subprocess
import tempfile
import threading
import time
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from contextlib import contextmanager
from pathlib import Path

import psutil
import pywintypes
import win32con
import win32event
import win32gui
import win32process
import win32service

clock = time.perf_counter


class Fixture(ThreadingHTTPServer):
    request_queue_size = 32
    daemon_threads = True

    def __init__(self, home, delay):
        self.delay = delay / 1000
        self.streaming = threading.Event()
        self.stop = threading.Event()
        self.requests = {}
        self.events = 0
        sessions = [
            {"id": f"ses_{i:04}", "title": f"Research thread {i}",
             "location": {"directory": str(home / f"project-{i % 6}")}}
            for i in range(60)
        ]
        messages = [
            {"type": "user", "id": f"msg_{i}", "text": f"Summarize result {i}."}
            if i % 2 == 0 else
            {"type": "assistant", "id": f"msg_{i}", "content": [
                {"type": "text", "text": f"## Result {i}\n\n" + "A short **update** with a reference. " * 8}
            ]}
            for i in range(100)
        ]
        self.payloads = {
            "/api/info": {"version": "0.93.0", "urls": []},
            "/api/session": {"data": sessions},
            "/api/session/active": {"data": {}},
            "/api/session/ses_0000/message": {"data": messages},
            "/api/experimental/session/ses_0000/goal": {"data": None},
            "/api/harness": {"providers": [], "runs": []},
        }
        super().__init__(("127.0.0.1", 0), Handler)

    def handle_error(self, request, client_address):
        if not self.stop.is_set():
            super().handle_error(request, client_address)


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def do_GET(self):
        fixture = self.server
        path = self.path.split("?")[0]
        fixture.requests.setdefault(path, clock())
        if path == "/api/event":
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.end_headers()
            self.wfile.write(b'data: {"type":"server.connected","data":{}}\n\n')
            while not fixture.streaming.wait(.1):
                if fixture.stop.is_set():
                    return
            start = clock()
            for i in range(90):
                if fixture.stop.wait(max(0, start + i / 30 - clock())):
                    return
                frame = {"type": "session.renamed",
                         "data": {"sessionID": f"ses_{i % 60:04}", "title": f"Running step {i}"}}
                self.wfile.write(b"data: " + json.dumps(frame).encode() + b"\n\n")
                fixture.events += 1
            fixture.stop.wait(30)
            return
        time.sleep(fixture.delay)
        body = json.dumps(fixture.payloads.get(path, {"data": []})).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def cpu(process):
    usage = process.cpu_times()
    return usage.user + usage.system


def measure(process, seconds):
    begin = clock()
    before = cpu(process)
    memory = []
    while clock() - begin < seconds:
        memory.append(process.memory_info())
        time.sleep(.05)
    return {
        "cpu_one_core_pct": round((cpu(process) - before) * 100 / (clock() - begin), 3),
        "private_mib": round(statistics.median(m.private for m in memory) / 2**20, 2),
        "working_set_mib": round(statistics.median(m.rss for m in memory) / 2**20, 2),
    }


@contextmanager
def isolated_home():
    root = Path(tempfile.gettempdir()).resolve()
    home = Path(tempfile.mkdtemp(prefix="redcode-perf-", dir=root)).resolve()
    try:
        yield str(home)
    finally:
        # The GPU driver can briefly retain shader cache files after the process has exited.
        for attempt in range(5):
            if home.resolve().parent != root or not home.name.startswith("redcode-perf-"):
                raise RuntimeError("Unexpected test profile path")
            shutil.rmtree(home, ignore_errors=True)
            if not home.exists():
                break
            time.sleep(.25 * (attempt + 1))
        if home.exists():
            print("Locked test cache:", home)


def sample(executable, delay):
    with isolated_home() as tmp:
        home = Path(tmp)
        name = "RedcodePerf" + uuid.uuid4().hex
        desktop = win32service.CreateDesktop(name, 0, win32con.GENERIC_ALL, None)
        env = {key: os.environ[key] for key in ("SystemRoot", "WINDIR", "COMSPEC", "PATH") if key in os.environ}
        env.update({key: tmp for key in ("USERPROFILE", "HOME", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP")})
        prefs = home / "desktop.json"
        prefs.write_text(json.dumps({"auto_spawn_daemon": False, "quit_daemon_on_exit": False}))
        env["REDCODE_DESKTOP_PREFS"] = str(prefs)
        si = win32process.STARTUPINFO()
        si.lpDesktop = name
        proc = None
        with Fixture(home, delay) as fixture:
            thread = threading.Thread(target=fixture.serve_forever, daemon=True)
            thread.start()
            try:
                url = f"http://127.0.0.1:{fixture.server_port}"
                command = subprocess.list2cmdline([str(executable), "--url", url])
                begin = clock()
                proc, primary, pid, _ = win32process.CreateProcess(
                    str(executable), command, None, None, False, win32con.CREATE_NO_WINDOW, env, tmp, si)
                primary.Close()
                process = psutil.Process(pid)
                # All independent catalogs must have started before the idle sample.
                expected = {
                    "/api/event", "/api/info", "/api/agent", "/api/command", "/api/model", "/api/provider",
                    "/api/session", "/api/session/active", "/api/harness", "/api/workers", "/api/reference",
                    "/api/skill", "/api/fs/find", "/api/experimental/session/ses_0000/goal",
                    *(f"/api/session/ses_0000/{name}" for name in ["message", "diff", "form", "inbox", "permission", "todo"]),
                }
                while not expected.issubset(fixture.requests):
                    if win32event.WaitForSingleObject(proc, 10) == 0:
                        raise RuntimeError(f"Desktop exited with {win32process.GetExitCodeProcess(proc)}")
                    if clock() - begin > 40:
                        raise RuntimeError(f"Fixture could not load: {list(fixture.requests)}")
                result = {
                    "catalog_request_ms": round((max(fixture.requests[key] for key in expected) - begin) * 1000, 1),
                    "goal_request_ms": round((fixture.requests["/api/experimental/session/ses_0000/goal"] - begin) * 1000, 1),
                    "first_http_ms": round((min(fixture.requests.values()) - begin) * 1000, 1),
                }
                time.sleep(1.5)
                result["initial_requests"] = sorted(fixture.requests)
                result["idle"] = measure(process, 3)
                fixture.streaming.set()
                result["active"] = measure(process, 3.2)
                if fixture.events != 90:
                    raise RuntimeError("The event stream did not complete")
                result["events_sent"] = fixture.events
                return result
            finally:
                fixture.stop.set()
                try:
                    if proc:
                        for hwnd in desktop.EnumDesktopWindows():
                            try:
                                if win32process.GetWindowThreadProcessId(hwnd)[1] == pid:
                                    win32gui.PostMessage(hwnd, win32con.WM_CLOSE, 0, 0)
                            except pywintypes.error as error:
                                if error.winerror != 1400:  # Window already closed.
                                    raise
                        if win32event.WaitForSingleObject(proc, 10000) == win32event.WAIT_TIMEOUT:
                            try:
                                win32process.TerminateProcess(proc, 1)
                            except pywintypes.error as error:
                                # Windows can refuse termination while the process is already exiting.
                                if error.winerror != 5:
                                    raise
                            if win32event.WaitForSingleObject(proc, 60000) != win32event.WAIT_OBJECT_0:
                                raise RuntimeError(f"Test desktop process {pid} did not stop")
                finally:
                    if proc:
                        proc.Close()
                    fixture.shutdown()
                    thread.join()
                    desktop.CloseDesktop()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executables", nargs="+", type=Path)
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--delay-ms", type=float, default=0)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--resume", action="store_true", help="Continue a partial run with the same binaries and delay")
    args = parser.parse_args()
    if args.runs < 1 or args.delay_ms < 0:
        parser.error("Use at least one run and a non-negative delay.")
    builds = []
    for name in args.executables:
        path = name.resolve(strict=True)
        builds.append({"exe": str(path), "bytes": path.stat().st_size,
                       "sha256": hashlib.sha256(path.read_bytes()).hexdigest(), "samples": []})
    if args.resume:
        saved = json.loads(args.out.read_text())
        if saved.get("version") != 2 or saved["delay_ms"] != args.delay_ms or [b["sha256"] for b in saved["builds"]] != [b["sha256"] for b in builds]:
            parser.error("The saved delay or binary hashes differ.")
        for build, previous in zip(builds, saved["builds"]):
            if "warmup" in previous:
                build["warmup"] = previous["warmup"]
            build["samples"] = previous["samples"]
    for index in range(args.runs + 1):
        for build in (builds if index % 2 == 0 else reversed(builds)):
            if ("warmup" in build and index == 0) or (index and len(build["samples"]) >= index):
                continue
            result = sample(Path(build["exe"]), args.delay_ms)
            print(index, build["bytes"], result["goal_request_ms"], result["idle"], result["active"], flush=True)
            if index:
                build["samples"].append(result)
            else:
                build["warmup"] = result
            args.out.write_text(json.dumps({"version": 2, "delay_ms": args.delay_ms, "builds": builds}, indent=2))


if __name__ == "__main__":
    main()
