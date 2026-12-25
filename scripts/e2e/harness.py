"""Drives the real Tempo app on a virtual screen through WebDriver, with a simulated desktop.

The app is unmodified. `gdbus` is replaced on its PATH, so the focused window, idle time and lock
state are whatever the test says they are. Everything lives in a throwaway folder.
"""

import base64
import ctypes
import json
import os
import pathlib
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request

ELEMENT = "element-6066-11e4-a52e-4f735466cecf"
MINUTE = 60_000

FAKE_GDBUS = """#!{python}
import json, sys
state = json.load(open({state!r}))
method = sys.argv[-1]
if method.endswith("GetIdletime"):
    print("(uint64 %d,)" % state["idle_ms"])
elif method.endswith("GetActive"):
    print("(true,)" if state["locked"] else "(false,)")
else:
    print("('%s',)" % json.dumps({{"wm_class": state["app"], "title": state["title"]}}))
"""


class App:
    def __init__(self, binary, driver, shots):
        self.binary = str(pathlib.Path(binary).resolve())
        self.driver_path = driver
        self.shots = pathlib.Path(shots)
        self.shots.mkdir(parents=True, exist_ok=True)
        self.root = pathlib.Path(tempfile.mkdtemp(prefix="tempo-e2e-"))
        self.db_path = self.root / "data/com.vormelacore.tempo/tempo.db"
        self.results = []
        self.processes = []
        self.session = None
        self.state = {"idle_ms": 0, "locked": False, "app": "editor", "title": "notes.txt"}

    # Lifecycle

    def start(self):
        for name in ("home", "data", "config", "cache", "bin"):
            (self.root / name).mkdir()
        self.desktop()
        shim = self.root / "bin/gdbus"
        shim.write_text(FAKE_GDBUS.format(python=sys.executable, state=str(self.root / "desktop.json")))
        shim.chmod(0o755)
        display = f":{90 + os.getpid() % 500}"
        self.spawn(["Xvfb", display, "-screen", "0", "1280x900x24", "-nolisten", "tcp"])
        time.sleep(1)
        self.env = dict(
            os.environ,
            DISPLAY=display,
            HOME=str(self.root / "home"),
            XDG_DATA_HOME=str(self.root / "data"),
            XDG_CONFIG_HOME=str(self.root / "config"),
            XDG_CACHE_HOME=str(self.root / "cache"),
            XDG_SESSION_TYPE="wayland",
            GDK_BACKEND="x11",
            WEBKIT_DISABLE_COMPOSITING_MODE="1",
            WEBKIT_DISABLE_DMABUF_RENDERER="1",
            TAURI_AUTOMATION="true",
            TAURI_WEBVIEW_AUTOMATION="true",
            PATH=f"{self.root / 'bin'}:{os.environ['PATH']}",
        )
        self.env.pop("WAYLAND_DISPLAY", None)
        bus = self.spawn(["dbus-daemon", "--session", "--nofork", "--print-address"], stdout=subprocess.PIPE)
        self.env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().decode().strip()
        self.spawn([self.driver_path, "--port=4791"])
        time.sleep(1)
        self.open()

    def open(self):
        options = {"webkitgtk:browserOptions": {"binary": self.binary, "args": []}}
        self.session = self.request("POST", "/session", {"capabilities": {"alwaysMatch": options}})["sessionId"]
        self.wait(lambda: self.js("return !!document.querySelector('h1')"), "the window to load")
        self.js("window.__errors=[]; addEventListener('error', e => __errors.push(String(e.message)));"
                "addEventListener('unhandledrejection', e => __errors.push(String(e.reason)));")

    def relaunch(self, **environment):
        """Restarts the driver, and so the app, with extra environment variables."""
        self.close()
        driver = self.processes.pop()
        driver.terminate()
        driver.wait(5)
        self.env.update(environment)
        self.spawn([self.driver_path, "--port=4791"])
        time.sleep(1)
        self.open()

    def close(self):
        if self.session:
            try:
                self.request("DELETE", f"/session/{self.session}")
            except OSError:
                pass
            self.session = None
        time.sleep(1)

    def stop(self):
        self.close()
        for process in reversed(self.processes):
            process.send_signal(signal.SIGTERM)
            try:
                process.wait(5)
            except subprocess.TimeoutExpired:
                process.kill()
        shutil.rmtree(self.root, ignore_errors=True)

    def spawn(self, command, **options):
        options.setdefault("stdout", subprocess.DEVNULL)
        process = subprocess.Popen(command, env=getattr(self, "env", None), stderr=subprocess.DEVNULL, **options)
        self.processes.append(process)
        return process

    # The simulated desktop

    def desktop(self, **change):
        self.state.update(change)
        temporary = self.root / "desktop.tmp"
        temporary.write_text(json.dumps(self.state))
        temporary.replace(self.root / "desktop.json")

    # Checks

    def check(self, name, condition, detail=""):
        self.results.append((name, bool(condition)))
        print(("  pass  " if condition else "  FAIL  ") + name + ("" if condition else f"   {detail}"), flush=True)

    def step(self, title, flow):
        print(title, flush=True)
        try:
            flow(self)
        except Exception as error:  # one broken flow must not hide the others
            self.check(f"{title} ran to the end", False, f"{type(error).__name__}: {error}")
            self.shot(f"failed-{title.split()[0].lower()}")

    def wait(self, predicate, what, seconds=12):
        end = time.time() + seconds
        while time.time() < end:
            value = predicate()
            if value:
                return value
            time.sleep(0.25)
        raise AssertionError(f"timed out waiting for {what}")

    def eventually(self, name, predicate, seconds=12):
        try:
            self.wait(predicate, name, seconds)
            self.check(name, True)
        except AssertionError as error:
            self.check(name, False, str(error))

    # The database

    def query(self, sql, *args):
        with sqlite3.connect(self.db_path, timeout=10) as db:
            return db.execute(sql, args).fetchall()

    def one(self, sql, *args):
        rows = self.query(sql, *args)
        return rows[0][0] if rows else None

    def settings(self):
        return json.loads(self.one("select value from setting where key='settings'") or "{}")

    def on_disk(self, text):
        files = self.db_path.parent.glob("tempo.db*")
        return any(text.encode() in f.read_bytes() for f in files)

    # The window

    def request(self, method, path, body=None):
        data = None if body is None else json.dumps(body).encode()
        request = urllib.request.Request("http://127.0.0.1:4791" + path, data, {"Content-Type": "application/json"}, method=method)
        try:
            with urllib.request.urlopen(request, timeout=60) as reply:
                return json.load(reply)["value"]
        except urllib.error.HTTPError as error:
            raise OSError(json.load(error)["value"]["message"]) from None

    def js(self, script, *args):
        return self.request("POST", f"/session/{self.session}/execute/sync", {"script": script, "args": list(args)})

    def find(self, xpath, seconds=12):
        def look():
            found = self.request("POST", f"/session/{self.session}/elements", {"using": "xpath", "value": xpath})
            return found[0][ELEMENT] if found else None

        return self.wait(look, xpath, seconds)

    def has(self, xpath):
        return bool(self.request("POST", f"/session/{self.session}/elements", {"using": "xpath", "value": xpath}))

    def click(self, xpath):
        self.request("POST", f"/session/{self.session}/element/{self.find(xpath)}/click", {})
        time.sleep(0.4)

    def button(self, label, within=""):
        self.click(f"{within}//button[normalize-space(.)='{label}']")

    def type(self, xpath, text):
        element = self.find(xpath)
        self.request("POST", f"/session/{self.session}/element/{element}/clear", {})
        self.request("POST", f"/session/{self.session}/element/{element}/value", {"text": text})
        time.sleep(0.2)

    def choose(self, xpath, value):
        """Sets a select, date or time input the way React notices."""
        self.find(xpath)
        self.js(
            "const e = document.evaluate(arguments[0], document, null, 9, null).singleNodeValue;"
            "let v = arguments[1];"
            "if (e.tagName === 'SELECT') { const o = [...e.options].find(o => o.text === v); if (o) v = o.value; }"
            "Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e), 'value').set.call(e, v);"
            "e.dispatchEvent(new Event('input', {bubbles: true})); e.dispatchEvent(new Event('change', {bubbles: true}));",
            xpath, value)
        time.sleep(0.5)

    def key(self, key, ctrl=False, shift=False):
        self.js("const t = document.activeElement || document.body;"
                "t.dispatchEvent(new KeyboardEvent('keydown', {key: arguments[0], ctrlKey: arguments[1], shiftKey: arguments[2], bubbles: true}))",
                key, ctrl, shift)
        time.sleep(0.5)

    def text(self, css="body"):
        return self.js("return (document.querySelector(arguments[0]) || {}).innerText || ''", css)

    def go(self, page):
        self.js("document.activeElement && document.activeElement.blur()")
        self.click(f"//nav//a[normalize-space(.)='{page}']")
        self.wait(lambda: self.text("h1") == page, page)

    def shot(self, name):
        data = self.request("GET", f"/session/{self.session}/screenshot")
        (self.shots / f"{name}.png").write_bytes(base64.b64decode(data))

    def close_window(self):
        """Asks the window to close, as its close button does."""
        x = ctypes.CDLL("libX11.so.6")
        x.XOpenDisplay.restype = ctypes.c_void_p
        display = x.XOpenDisplay(self.env["DISPLAY"].encode())
        ids = subprocess.run(["xwininfo", "-root", "-tree"], env=self.env, capture_output=True, text=True).stdout
        window = next(int(line.split()[0], 16) for line in ids.splitlines() if '"Tempo": ("' in line and "10x10" not in line)

        class Message(ctypes.Structure):
            _fields_ = [("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("send_event", ctypes.c_int),
                        ("display", ctypes.c_void_p), ("window", ctypes.c_ulong), ("message_type", ctypes.c_ulong),
                        ("format", ctypes.c_int), ("data", ctypes.c_long * 5), ("pad", ctypes.c_long * 12)]

        x.XInternAtom.restype = ctypes.c_ulong
        x.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
        x.XSendEvent.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_long, ctypes.c_void_p]
        x.XFlush.argtypes = [ctypes.c_void_p]
        message = Message(type=33, window=window, message_type=x.XInternAtom(display, b"WM_PROTOCOLS", 0), format=32)
        message.data[0] = x.XInternAtom(display, b"WM_DELETE_WINDOW", 0)
        x.XSendEvent(display, window, 0, 0, ctypes.byref(message))
        x.XFlush(display)
