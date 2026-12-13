#!/usr/bin/env python3
"""The video's native layer on the web (stage 17 V7; CI's): the showcase served (`cargo xtask web serve showcase`)
opened in headless Chrome with `KOMPOZ_MEDIA_CHECK=native` — the bars clip's `<video>` in a box under the canvas,
the canvas's hole showing it, the app's green controls drawn over it — and the page as Chrome composites it shot
through the DevTools protocol (over `--remote-debugging-pipe`: no other port), then its colours checked as
check-native-layer.py checks a compositor's shot; (stage 18) the page's console kept (`console.log` in the out dir)
and its "native layout:" line given to it (`--layout`: each bar where the check laid its picture out, FillBounds
stretched, Crop cut). Usage: web-native-check.py <page URL> <out dir>"""

import base64
import json
import os
import shutil
import subprocess
import sys
import time

url, out = sys.argv[1], sys.argv[2]
os.makedirs(out, exist_ok=True)
chrome = os.environ.get("KOMPOZ_CHROME") or next(
    (p for p in map(shutil.which, ["google-chrome-stable", "google-chrome", "chromium", "chromium-browser"]) if p),
    None,
)
if not chrome:
    raise SystemExit("no Chrome (KOMPOZ_CHROME names one)")

import fcntl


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
browser = subprocess.Popen(args, preexec_fn=fds, pass_fds=(3, 4, to_chrome_r, from_chrome_w), stdout=log, stderr=log)
os.close(to_chrome_r)
os.close(from_chrome_w)
writer = os.fdopen(to_chrome_w, "wb", buffering=0)
reader = os.fdopen(from_chrome_r, "rb", buffering=0)
pending = b""
next_id = 0
# (the page's console lines, as they come: the check's "kompoz: media check: …")
console = []


def call(method, params=None, session=None):
    global next_id, pending
    next_id += 1
    message = {"id": next_id, "method": method, "params": params or {}}
    if session:
        message["sessionId"] = session
    writer.write(json.dumps(message).encode() + b"\0")
    while True:
        while b"\0" not in pending:
            chunk = reader.read(65536)
            if not chunk:
                raise SystemExit("Chrome closed the pipe")
            pending += chunk
        raw, pending = pending.split(b"\0", 1)
        answer = json.loads(raw)
        if answer.get("method") == "Runtime.consoleAPICalled":
            parts = answer["params"].get("args", [])
            console.append(" ".join(str(a.get("value", a.get("description", ""))) for a in parts))
        if answer.get("id") == next_id:
            if "error" in answer:
                raise SystemExit(f"{method}: {answer['error']}")
            return answer.get("result", {})


try:
    page = None
    for _ in range(100):
        page = next((t for t in call("Target.getTargets")["targetInfos"] if t["type"] == "page"), None)
        if page:
            break
        time.sleep(0.1)
    session = call("Target.attachToTarget", {"targetId": page["targetId"], "flatten": True})["sessionId"]
    # (the console listened to before the page is opened: none of its lines missed)
    call("Runtime.enable", {}, session)
    call("Page.navigate", {"url": url}, session)
    # The videos in their layers (a <video> in the page's DOM only while a layer shows it), playing, and the check's
    # layout logged.
    probe = "(() => { const v = document.querySelector('video'); return v ? v.currentTime : -1; })()"
    shown = False
    for _ in range(240):
        value = call("Runtime.evaluate", {"expression": probe, "returnByValue": True}, session)["result"].get("value")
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
    shot = call("Page.captureScreenshot", {"format": "png"}, session)["data"]
    path = os.path.join(out, "native-layer.png")
    open(path, "wb").write(base64.b64decode(shot))
finally:
    log_path = os.path.join(out, "console.log")
    open(log_path, "w").write("".join(line + "\n" for line in console))
    browser.kill()
    browser.wait()
here = os.path.dirname(os.path.abspath(__file__))
check = os.path.join(here, "check-native-layer.py")
sys.exit(subprocess.call([sys.executable, check, "--blended", "--layout", log_path, path]))
