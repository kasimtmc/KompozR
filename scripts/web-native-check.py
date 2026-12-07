#!/usr/bin/env python3
"""The video's native layer on the web (stage 17 V7; CI's): the showcase served (`cargo xtask web serve showcase`)
opened in headless Chrome with `KOMPOZ_MEDIA_CHECK=native` — the bars clip's `<video>` in a box under the canvas,
the canvas's hole showing it, the app's green controls drawn over it — and the page as Chrome composites it shot
through the DevTools protocol (over `--remote-debugging-pipe`: no other port), then its colours checked as
check-native-layer.py checks a compositor's shot. Usage: web-native-check.py <page URL> <out dir>"""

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
    "--use-vulkan=swiftshader", "--remote-debugging-pipe", url,
]
browser = subprocess.Popen(args, preexec_fn=fds, pass_fds=(3, 4, to_chrome_r, from_chrome_w), stdout=log, stderr=log)
os.close(to_chrome_r)
os.close(from_chrome_w)
writer = os.fdopen(to_chrome_w, "wb", buffering=0)
reader = os.fdopen(from_chrome_r, "rb", buffering=0)
pending = b""
next_id = 0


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
    # The video in its layer (a <video> in the page's DOM only while a layer shows it), playing.
    probe = "(() => { const v = document.querySelector('video'); return v ? v.currentTime : -1; })()"
    shown = False
    for _ in range(240):
        value = call("Runtime.evaluate", {"expression": probe, "returnByValue": True}, session)["result"].get("value")
        if isinstance(value, (int, float)) and value > 1.0:
            shown = True
            break
        time.sleep(0.5)
    if not shown:
        raise SystemExit("the video never played in a layer under the canvas")
    time.sleep(1.0)
    shot = call("Page.captureScreenshot", {"format": "png"}, session)["data"]
    path = os.path.join(out, "native-layer.png")
    open(path, "wb").write(base64.b64decode(shot))
finally:
    browser.kill()
    browser.wait()
here = os.path.dirname(os.path.abspath(__file__))
sys.exit(subprocess.call([sys.executable, os.path.join(here, "check-native-layer.py"), "--blended", path]))
