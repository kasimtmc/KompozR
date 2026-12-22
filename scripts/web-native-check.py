#!/usr/bin/env python3
"""The video's native layer on the web (stage 17 V7; CI's): the showcase served (`cargo xtask web serve showcase`)
opened in a headless browser with `KOMPOZ_MEDIA_CHECK=native` — the bars clip's `<video>` in a box under the canvas,
the canvas's hole showing it, the app's green controls drawn over it — and the page as the browser composites it shot,
then its colours checked as check-native-layer.py checks a compositor's shot; (stage 18) the page's console kept
(`console.log` in the out dir) and its "native layout:" line given to it (`--layout`: each bar where the check laid its
picture out, FillBounds stretched, Crop cut).
Chrome (the default) is driven through the DevTools protocol over `--remote-debugging-pipe` (no port); Firefox
(`--firefox`, stage 18) through WebDriver BiDi, its `--remote-debugging-port` WebSocket on 127.0.0.1 (a minimal
client here: the handshake and the frames), its console from `log.entryAdded` and its shot from
`browsingContext.captureScreenshot` — the page as Firefox's compositor draws it, the `<video>` under the canvas in it.
The browser: KOMPOZ_CHROME / KOMPOZ_FIREFOX (a program: a script starting a Flatpak's Firefox too), else the PATH's.
Usage: web-native-check.py [--firefox] <page URL> <out dir>"""

import base64
import fcntl
import json
import os
import shutil
import socket
import struct
import subprocess
import sys
import time

argv = sys.argv[1:]
firefox = "--firefox" in argv
argv = [a for a in argv if a != "--firefox"]
if len(argv) != 2:
    raise SystemExit("usage: web-native-check.py [--firefox] <page URL> <out dir>")
url, out = argv
os.makedirs(out, exist_ok=True)

# (the page's console lines, as they come: the check's "kompoz: media check: …")
console = []


def browser_from(variable, names):
    found = os.environ.get(variable) or next((p for p in map(shutil.which, names) if p), None)
    if not found:
        raise SystemExit(f"no browser ({variable} names one)")
    return found


class Chrome:
    """Headless Chrome on SwiftShader's WebGPU, the DevTools protocol over a pipe (fds 3 and 4)."""

    def __init__(self):
        chrome = browser_from("KOMPOZ_CHROME", ["google-chrome-stable", "google-chrome", "chromium", "chromium-browser"])

        def high(fd):
            # (above 4: the child's 3 and 4 set from them without one clobbering the other)
            moved = fcntl.fcntl(fd, fcntl.F_DUPFD, 100)
            os.close(fd)
            return moved

        to_chrome_r, to_chrome_w = map(high, os.pipe())
        from_chrome_r, from_chrome_w = map(high, os.pipe())

        def fds():
            os.dup2(to_chrome_r, 3)
            os.dup2(from_chrome_w, 4)

        profile = os.path.join(out, "chrome-profile")
        shutil.rmtree(profile, ignore_errors=True)
        log = open(os.path.join(out, "browser.log"), "w")
        args = [
            chrome, "--headless=new", f"--user-data-dir={profile}", "--no-first-run", "--no-default-browser-check",
            "--disable-extensions", "--no-sandbox", "--window-size=1000,1000", "--force-device-scale-factor=1",
            "--enable-unsafe-webgpu", "--enable-features=Vulkan", "--disable-gpu-watchdog",
            "--autoplay-policy=no-user-gesture-required", "--use-angle=vulkan", "--use-webgpu-adapter=swiftshader",
            "--use-vulkan=swiftshader", "--remote-debugging-pipe", "about:blank",
        ]
        self.process = subprocess.Popen(
            args, preexec_fn=fds, pass_fds=(3, 4, to_chrome_r, from_chrome_w), stdout=log, stderr=log
        )
        os.close(to_chrome_r)
        os.close(from_chrome_w)
        self.writer = os.fdopen(to_chrome_w, "wb", buffering=0)
        self.reader = os.fdopen(from_chrome_r, "rb", buffering=0)
        self.pending = b""
        self.next_id = 0
        self.session = None

    def call(self, method, params=None):
        self.next_id += 1
        message = {"id": self.next_id, "method": method, "params": params or {}}
        if self.session:
            message["sessionId"] = self.session
        self.writer.write(json.dumps(message).encode() + b"\0")
        while True:
            while b"\0" not in self.pending:
                chunk = self.reader.read(65536)
                if not chunk:
                    raise SystemExit("Chrome closed the pipe")
                self.pending += chunk
            raw, self.pending = self.pending.split(b"\0", 1)
            answer = json.loads(raw)
            if answer.get("method") == "Runtime.consoleAPICalled":
                parts = answer["params"].get("args", [])
                console.append(" ".join(str(a.get("value", a.get("description", ""))) for a in parts))
            if answer.get("id") == self.next_id:
                if "error" in answer:
                    raise SystemExit(f"{method}: {answer['error']}")
                return answer.get("result", {})

    def open(self, url):
        page = None
        for _ in range(100):
            page = next((t for t in self.call("Target.getTargets")["targetInfos"] if t["type"] == "page"), None)
            if page:
                break
            time.sleep(0.1)
        self.session = self.call("Target.attachToTarget", {"targetId": page["targetId"], "flatten": True})["sessionId"]
        # (the console listened to before the page is opened: none of its lines missed)
        self.call("Runtime.enable")
        self.call("Page.navigate", {"url": url})

    def evaluate(self, expression):
        return self.call("Runtime.evaluate", {"expression": expression, "returnByValue": True})["result"].get("value")

    def screenshot(self):
        return base64.b64decode(self.call("Page.captureScreenshot", {"format": "png"})["data"])

    def close(self):
        self.process.kill()
        self.process.wait()


class WebSocket:
    """A WebSocket client of the standard library's: the opening handshake (RFC 6455 §4) and text frames (§5),
    masked from here as a client's must be; fragments joined, pings answered."""

    def __init__(self, host, port, path):
        self.sock = socket.create_connection((host, port), timeout=60)
        key = base64.b64encode(os.urandom(16)).decode()
        self.sock.sendall(
            (
                f"GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
            ).encode()
        )
        head = b""
        while b"\r\n\r\n" not in head:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise ConnectionError("closed during the handshake")
            head += chunk
        head, self.pending = head.split(b"\r\n\r\n", 1)
        if b" 101 " not in head.split(b"\r\n", 1)[0]:
            raise ConnectionError(head.decode(errors="replace"))

    def exactly(self, count):
        while len(self.pending) < count:
            chunk = self.sock.recv(1 << 20)
            if not chunk:
                raise SystemExit("the browser closed its WebSocket")
            self.pending += chunk
        taken, self.pending = self.pending[:count], self.pending[count:]
        return taken

    def send_frame(self, opcode, payload):
        head = bytes([0x80 | opcode])
        size = len(payload)
        if size < 126:
            head += bytes([0x80 | size])
        elif size < 1 << 16:
            head += bytes([0x80 | 126]) + struct.pack(">H", size)
        else:
            head += bytes([0x80 | 127]) + struct.pack(">Q", size)
        mask = os.urandom(4)
        self.sock.sendall(head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(payload)))

    def send(self, text):
        self.send_frame(0x1, text.encode())

    def receive(self):
        message = b""
        while True:
            first, second = self.exactly(2)
            size = second & 0x7F
            if size == 126:
                (size,) = struct.unpack(">H", self.exactly(2))
            elif size == 127:
                (size,) = struct.unpack(">Q", self.exactly(8))
            mask = self.exactly(4) if second & 0x80 else None
            payload = self.exactly(size)
            if mask:
                payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
            opcode = first & 0x0F
            if opcode == 0x8:
                raise SystemExit("the browser closed its WebSocket")
            if opcode == 0x9:
                self.send_frame(0xA, payload)
                continue
            if opcode == 0xA:
                continue
            message += payload
            if first & 0x80:
                return message.decode()


class Firefox:
    """Headless Firefox with WebGPU on (xtask's open_firefox's prefs, web_gpu_test.rs), WebDriver BiDi on a port of
    its own on 127.0.0.1."""

    # (as open_firefox's, and the page at one pixel per CSS px as Chrome's --force-device-scale-factor=1)
    PREFS = [
        ("dom.webgpu.enabled", "true"),
        ("gfx.webgpu.ignore-blocklist", "true"),
        ("gfx.webgpu.force-enabled", "true"),
        ("webgl.disabled", "false"),
        ("webgl.enable-webgl2", "true"),
        ("webgl.force-enabled", "true"),
        ("webgl.forbid-software", "false"),
        ("webgl.disable-fail-if-major-performance-caveat", "true"),
        ("gfx.x11-egl.force-enabled", "true"),
        ("javascript.options.wasm_js_promise_integration", "true"),
        ("javascript.options.wasm_exnref", "true"),
        ("media.autoplay.default", "0"),
        ("media.autoplay.blocking_policy", "0"),
        ("browser.shell.checkDefaultBrowser", "false"),
        ("browser.aboutwelcome.enabled", "false"),
        ("datareporting.policy.dataSubmissionEnabled", "false"),
        ("toolkit.telemetry.reportingpolicy.firstRun", "false"),
        ("layout.css.devPixelsPerPx", '"1.0"'),
    ]

    def __init__(self):
        binary = browser_from("KOMPOZ_FIREFOX", ["firefox", "firefox-esr"])
        profile = os.path.abspath(os.path.join(out, "firefox-profile"))
        shutil.rmtree(profile, ignore_errors=True)
        os.makedirs(profile)
        with open(os.path.join(profile, "user.js"), "w") as prefs:
            prefs.writelines(f'user_pref("{name}", {value});\n' for name, value in self.PREFS)
        # (a free port, asked of the system; Firefox binds it a moment later)
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            self.port = probe.getsockname()[1]
        log = open(os.path.join(out, "browser.log"), "w")
        args = [
            binary, "--headless", "--no-remote", "--width=1000", "--height=1000", "--profile", profile,
            f"--remote-debugging-port={self.port}", "about:blank",
        ]
        self.process = subprocess.Popen(args, stdout=log, stderr=log)
        self.next_id = 0
        self.socket = None
        for _ in range(600):
            if self.process.poll() is not None:
                raise SystemExit(f"Firefox ended ({self.process.returncode}): {out}/browser.log")
            try:
                self.socket = WebSocket("127.0.0.1", self.port, "/session")
                break
            except (ConnectionError, OSError):
                time.sleep(0.1)
        if not self.socket:
            raise SystemExit("Firefox's WebDriver BiDi never answered")
        self.call("session.new", {"capabilities": {}})
        self.context = self.call("browsingContext.getTree")["contexts"][0]["context"]

    def call(self, method, params=None):
        self.next_id += 1
        self.socket.send(json.dumps({"id": self.next_id, "method": method, "params": params or {}}))
        while True:
            answer = json.loads(self.socket.receive())
            if answer.get("method") == "log.entryAdded":
                console.append(answer["params"].get("text") or "")
            if answer.get("id") == self.next_id:
                if answer.get("type") == "error":
                    raise SystemExit(f"{method}: {answer.get('error')}: {answer.get('message')}")
                return answer.get("result", {})

    def open(self, url):
        # (the console listened to before the page is opened: none of its lines missed)
        self.call("session.subscribe", {"events": ["log.entryAdded"]})
        self.call("browsingContext.navigate", {"context": self.context, "url": url, "wait": "none"})

    def evaluate(self, expression):
        answer = self.call(
            "script.evaluate",
            {"expression": expression, "target": {"context": self.context}, "awaitPromise": False},
        )
        return answer.get("result", {}).get("value") if answer.get("type") == "success" else None

    def screenshot(self):
        answer = self.call("browsingContext.captureScreenshot", {"context": self.context, "origin": "viewport"})
        return base64.b64decode(answer["data"])

    def close(self):
        # (closed by its own protocol: a Flatpak's Firefox is not this process but bubblewrap's child)
        try:
            self.call("browser.close")
        except (SystemExit, OSError):
            pass
        try:
            self.process.wait(timeout=30)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()


browser = Firefox() if firefox else Chrome()
path = os.path.join(out, "native-layer.png")
log_path = os.path.join(out, "console.log")
try:
    browser.open(url)
    # The videos in their layers (a <video> in the page's DOM only while a layer shows it), playing, and the check's
    # layout logged.
    probe = "(() => { const v = document.querySelector('video'); return v ? v.currentTime : -1; })()"
    shown = False
    for _ in range(240):
        value = browser.evaluate(probe)
        if any("FAILED" in line for line in console):
            break
        if isinstance(value, (int, float)) and value > 1.0 and any("native layout:" in line for line in console):
            shown = True
            break
        time.sleep(0.5)
    if not shown:
        print("\n".join(console))
        raise SystemExit("the videos never played in layers under the canvas with their layout logged")
    time.sleep(1.0)
    open(path, "wb").write(browser.screenshot())
finally:
    open(log_path, "w").write("".join(line + "\n" for line in console))
    browser.close()
here = os.path.dirname(os.path.abspath(__file__))
check = os.path.join(here, "check-native-layer.py")
sys.exit(subprocess.call([sys.executable, check, "--blended", "--layout", log_path, path]))
