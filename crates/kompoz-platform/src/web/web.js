// The web platform's calls (kompoz-platform's web/: sys.rs declares them, run.rs and window.rs make them), a part of
// the web glue (kompoz-web's js/kompoz.js), and the page's side of the app's loop:
//
// - The page's listeners only gather: each event a record (a line, its fields between tabs, strings
//   percent-encoded), taken by the module at its next turn (web_events). A turn is asked for (an animation frame;
//   a timeout while the page is hidden) as events come, as the app's waker asks, and as work the page did for the
//   app settles (a buffer read back, an image decoded: the glue's onSettled). A hidden page's turns draw nothing:
//   they run what needs no frame (the app's coroutines and timers due), a worker's timer waking the page as the next
//   is due (wakeIn).
// - The module is called only between its own calls (`call`: never while Rust runs — a listener a call of Rust's
//   sets off, as focusing the text area does, only gathers). A Rust panic that escapes a call stops the app.
// - The canvas: the page's element of the id the module names, else one made to fill the page; its pixels its CSS
//   size times the device pixel ratio (its device-pixel content box where the browser tells it).
// - Typing goes into a hidden text area holding the focused field's text (the module keeps it so): what the
//   keyboard types, an input method composes, a phone's keyboard corrects, comes back as its input and composition
//   events. Keys that type are the text area's; the others (moving, editing, Enter, Tab, shortcuts) are the app's
//   alone, except Ctrl+C, Ctrl+X and Ctrl+V, whose copy, cut and paste events bring the clipboard: copy and cut call
//   the module at once (the app's copy goes into the event); Ctrl+V's key waits for its paste event's data.
// - Drops: a drop's strings and files read before the module is told (a file's bytes are read asynchronously).
//   Drags out: a drag the browser begins (`dragstart`) of a press the app's drag within it already took.
// - Screen readers: the ARIA mirror (aria.rs says what it is): elements over the canvas, made and changed by the
//   module's operations (web_aria), transparent and letting the pointer through; what a screen reader does to them
//   (activates, asks a context menu of, focuses, steps a slider, scrolls, a custom action's button, a selection in
//   the text area) recorded as `aria` and `select` records. A field's element while it is typed into is the text
//   area (a password field's: a password input, whose text screen readers don't read out).
//
//   import { instantiate } from "./kompoz.js";
//   import { gpuImports, requestGpu } from "./webgpu.js";
//   import { platformImports, runApp } from "./platform.js";
//   const { glue } = await instantiate(fetch("app.wasm"), { parts: [gpuImports, platformImports], before: [requestGpu] });
//   runApp(glue);

// A clickable mirrored element's own click listener (what it does is the mirror's root's).
function ariaClickable() {}

const TEXT_TYPES = new Set(["text/plain", "text/html", "text/uri-list"]);
const APPLE = /Mac|iPhone|iPad|iPod/.test(navigator.platform || navigator.userAgent || "");
// How much faster than asked a media plays through a silence when skipping silences (see mediaSilence).
const MEDIA_SILENCE_RATE = 4;

function encoded(s) {
    return encodeURIComponent(s);
}

// The modifiers held as the module reads them: Shift 1, Ctrl 2, Alt 4, Meta 8 (Command is Ctrl on Apple's systems;
// AltGr is neither Ctrl nor Alt: what it types isn't a shortcut).
function modifiers(e) {
    const altGr = e.getModifierState && e.getModifierState("AltGraph");
    let m = e.shiftKey ? 1 : 0;
    if (!altGr && (e.ctrlKey || (APPLE && e.metaKey))) m |= 2;
    if (!altGr && e.altKey) m |= 4;
    if (!APPLE && e.metaKey) m |= 8;
    return m;
}

class WebPlatform {
    constructor(glue) {
        this.glue = glue;
        this.queue = [];
        this.depth = 0;
        this.dead = false;
        this.ended = false;
        this.framePending = false;
        this.frames = 0;
        this.hiddenTimer = 0;
        this.wakeTimer = 0;
        this.canvas = null;
        this.textArea = null;
        this.fieldActive = false;
        this.devicePixels = [0, 0];
        this.refresh = 60;
        this.lastFrame = 0;
        this.clip = [];
        this.clipEvent = null;
        this.heldPaste = null;
        this.dragStart = null;
        this.ownDrag = false;
        this.images = new Map();
        this.nextImage = 1;
        // (the media player's elements by their handles; what its work brought — a thumbnail's frame, a file
        // fetched — by the work's id, until the module takes it)
        this.media = new Map();
        this.mediaJobs = new Map();
        // (stage 18: KompozR's decoding worker, made the first time a picture is decoded: undefined until then)
        this.dw = undefined;
        this.devices = { microphone: false, camera: false };
        this.wakeLock = null;
        this.wantAwake = false;
        this.hash = location.hash;
        this.measureContext = null;
        this.drawCanvas = null;
        this.aria = null;
        // (stage 19) The app's picture-in-picture window (Document Picture-in-Picture), the elements it took and
        // where they go back to, its size observer; asked and not yet open; its size for the browser's own entering
        // (the media session's "enterpictureinpicture": none, not asked).
        this.pipWindow = null;
        this.pipHome = [];
        this.pipObserver = null;
        this.pipAsked = false;
        this.pipAuto = null;
        this.pageListeners = { window: [], document: [] };
        this.composing = false;
        this.surfaceSelection = [0, 0];
        // Hooks a page sets (the test runner's): a file the app writes, an error it shows, its end, each animation
        // frame before the app's turn (its number from 1).
        glue.onFrame = glue.onFrame || null;
        glue.onFile = glue.onFile || null;
        glue.onAlert = glue.onAlert || null;
        glue.onEnded = glue.onEnded || null;
        glue.onSettled = () => this.schedule();
    }

    // ---- The module's turns ----

    // An export of the module, unless Rust runs now (then nothing: the caller only gathers).
    call(name, ...args) {
        if (this.depth > 0 || this.dead || !this.glue.instance) return 0;
        const f = this.glue.instance.exports[name];
        if (!f) return 0;
        this.depth++;
        try {
            return f(...args);
        } catch (e) {
            this.dead = true;
            this.glue.log(2, `kompoz: the app stopped: ${e}${e && e.stack ? `\n${e.stack}` : ""}`);
            this.end(101);
            return 0;
        } finally {
            this.depth--;
        }
    }

    record(...fields) {
        this.queue.push(fields.join("\t"));
        this.schedule();
    }

    // Whether the app is in sight: the page shown, or the app in its picture-in-picture window (stage 19: the page's
    // tab may be hidden behind it).
    inSight() {
        return document.visibilityState === "visible" || this.pipWindow !== null;
    }

    // A turn soon: the next animation frame (a timeout while the page is hidden: the browser runs no frames then).
    schedule() {
        if (this.ended || this.dead) return;
        if (this.inSight()) {
            this.requestFrame();
        } else if (!this.hiddenTimer) {
            this.hiddenTimer = setTimeout(() => {
                this.hiddenTimer = 0;
                this.call("kompoz_web_turn", 0, performance.now());
            }, 0);
        }
    }

    // (stage 19) A turn in `ms` milliseconds (less than 0: none), as the app's next timer is due. While the page is
    // hidden its own timers are slowed (to whole seconds, after five minutes to one a minute), so a worker's timer
    // wakes it then (a worker's aren't slowed; its message reaches the page as it comes): a hidden page's coroutines
    // go on as they would in sight — a progress notification's steps, a long job's.
    wakeIn(ms) {
        clearTimeout(this.wakeTimer);
        this.wakeTimer = 0;
        if (this.wakeWorker) this.wakeWorker.postMessage(-1);
        if (ms < 0) return;
        if (!this.inSight() && this.wakeWorkerOf()) {
            this.wakeWorker.postMessage(ms);
            return;
        }
        this.wakeTimer = setTimeout(() => this.schedule(), ms);
    }

    // The worker whose timer wakes a hidden page (none where the page may make no worker).
    wakeWorkerOf() {
        if (this.wakeWorker === undefined) {
            this.wakeWorker = null;
            try {
                const code = "let t = 0; onmessage = (e) => { clearTimeout(t); if (e.data >= 0) t = setTimeout(() => postMessage(0), e.data); };";
                const url = URL.createObjectURL(new Blob([code], { type: "text/javascript" }));
                this.wakeWorker = new Worker(url);
                URL.revokeObjectURL(url);
                // (hidden still: the turn now, not after another of the page's slowed timers)
                this.wakeWorker.onmessage = () => {
                    if (this.ended || this.dead) return;
                    if (this.inSight()) this.schedule();
                    else this.call("kompoz_web_turn", 0, performance.now());
                };
            } catch (e) {
                // (a page whose policy allows no worker: its own timers, slowed)
            }
        }
        return this.wakeWorker;
    }

    requestFrame() {
        if (this.framePending || this.ended || this.dead) return;
        this.framePending = true;
        // (In picture-in-picture: its window's frames, which run while the page's tab is hidden.)
        (this.pipWindow || window).requestAnimationFrame((time) => {
            this.framePending = false;
            this.measureRefresh(time);
            this.frames++;
            if (this.glue.onFrame) this.glue.onFrame(this.frames);
            this.call("kompoz_web_turn", 1, time);
        });
    }

    // The display's rate, from the frames' intervals (an average of the last ones).
    measureRefresh(time) {
        if (this.lastFrame) {
            const interval = time - this.lastFrame;
            if (interval > 3 && interval < 60) {
                const rate = 1000 / interval;
                this.refresh = this.refresh * 0.9 + rate * 0.1;
            }
        }
        this.lastFrame = time;
    }

    end(code) {
        if (this.ended) return;
        this.ended = true;
        clearTimeout(this.wakeTimer);
        clearTimeout(this.hiddenTimer);
        if (this.wakeWorker) this.wakeWorker.terminate();
        this.wakeWorker = null;
        if (this.glue.onEnded) this.glue.onEnded(code);
    }

    // ---- The page ----

    start(canvasId) {
        if (typeof document === "undefined") return 0;
        const unavailable = this.glue.page.get("gpu.unavailable");
        if (unavailable) this.glue.log(2, `kompoz: no WebGPU: ${unavailable}`);
        let canvas = document.getElementById(canvasId);
        if (!canvas) {
            canvas = document.createElement("canvas");
            canvas.id = canvasId;
            document.body.appendChild(canvas);
        }
        this.canvas = canvas;
        Object.assign(canvas.style, {
            display: "block",
            touchAction: "none",
            outline: "none",
            userSelect: "none",
            webkitUserSelect: "none",
        });
        if (!canvas.style.width) this.fill(true);
        canvas.tabIndex = 0;
        canvas.draggable = true;
        this.glue.page.set("kompoz.canvas", canvas);

        // The surfaces typing goes into: the text area, and for a password field the mirror links (screen readers
        // read a text area's text out, a password input's not) a password input; `textArea` the one in use.
        const ta = document.createElement("textarea");
        const pw = document.createElement("input");
        pw.type = "password";
        this.textArea = ta;
        this.surfaces = [ta, pw];
        ta.id = "kompoz-text";
        pw.id = "kompoz-password";
        for (const surface of this.surfaces) this.surfaceStyle(surface);
        document.body.appendChild(ta);
        document.body.appendChild(pw);

        // The safe area's insets, as CSS has them.
        const probe = document.createElement("div");
        Object.assign(probe.style, {
            position: "fixed",
            visibility: "hidden",
            pointerEvents: "none",
            paddingLeft: "env(safe-area-inset-left, 0px)",
            paddingTop: "env(safe-area-inset-top, 0px)",
            paddingRight: "env(safe-area-inset-right, 0px)",
            paddingBottom: "env(safe-area-inset-bottom, 0px)",
        });
        document.body.appendChild(probe);
        this.safeProbe = probe;

        this.listen();
        this.listDevices();
        return 1;
    }

    // A surface typing goes into: hidden from sight (and from screen readers until the mirror links it to a field),
    // where the field is.
    surfaceStyle(el) {
        el.setAttribute("aria-hidden", "true");
        el.setAttribute("autocomplete", "off");
        el.tabIndex = -1;
        Object.assign(el.style, {
            position: "fixed",
            left: "0px",
            top: "0px",
            width: "1px",
            height: "1px",
            opacity: "0",
            fontSize: "16px", // (iOS zooms into a field with a smaller font)
            resize: "none",
            overflow: "hidden",
            border: "0",
            padding: "0",
            margin: "0",
            outline: "none",
            pointerEvents: "none",
            caretColor: "transparent",
            background: "transparent",
            color: "transparent",
            whiteSpace: "pre",
        });
    }

    isSurface(t) {
        return this.surfaces.includes(t);
    }

    // The canvas's size in device pixels, where the browser tells them, as `win` (the page's window, or its
    // picture-in-picture window: an observer sees the elements of its own document) observes it.
    observeCanvas(win) {
        if (typeof win.ResizeObserver !== "function") return null;
        const observer = new win.ResizeObserver((entries) => {
            for (const entry of entries) {
                const box = entry.devicePixelContentBoxSize && entry.devicePixelContentBoxSize[0];
                this.devicePixels = box ? [box.inlineSize, box.blockSize] : [0, 0];
            }
            this.record("page", "resize");
        });
        try {
            observer.observe(this.canvas, { box: "device-pixel-content-box" });
        } catch {
            observer.observe(this.canvas);
        }
        return observer;
    }

    // A listener of the page's window or document (`target`) that its picture-in-picture window's gets too (the keys,
    // the clipboard, the selection: what goes to the document with the focus).
    pageListener(target, type, f) {
        target.addEventListener(type, f);
        this.pageListeners[target === window ? "window" : "document"].push([type, f]);
    }

    // ---- (stage 19) Picture-in-picture: Document Picture-in-Picture (Chromium's) ----

    // Whether the browser has it.
    pipSupported() {
        const d = window.documentPictureInPicture;
        return !!(d && typeof d.requestWindow === "function");
    }

    // Into picture-in-picture, `width` × `height` CSS pixels: the browser's picture-in-picture window asked for (a
    // click's or the media session's user activation needed), the canvas, its typing surfaces and its ARIA mirror
    // moved into it as it opens. Again while in it: that size. 0: the browser has none (Firefox, Safari).
    pipEnter(width, height) {
        if (this.pipWindow) {
            try {
                this.pipWindow.resizeTo(Math.round(width), Math.round(height));
            } catch {}
            return 1;
        }
        if (!this.pipSupported()) return 0;
        if (this.pipAsked) return 1;
        this.pipAsked = true;
        const size = { width: Math.max(1, Math.round(width)), height: Math.max(1, Math.round(height)) };
        window.documentPictureInPicture
            .requestWindow(size)
            .then((w) => this.pipOpened(w))
            .catch((e) => {
                this.glue.log(1, `kompoz: picture-in-picture: ${(e && e.message) || e}`);
                this.pipAsked = false;
                this.record("page", "pip");
            });
        return 1;
    }

    pipOpened(w) {
        this.pipAsked = false;
        this.pipWindow = w;
        const doc = w.document;
        doc.title = document.title;
        doc.documentElement.style.height = "100%";
        Object.assign(doc.body.style, { margin: "0", height: "100%", overflow: "hidden", background: "black" });
        const c = this.canvas;
        const moved = [c, ...this.surfaces];
        if (this.aria !== null) moved.push(this.aria.root, this.aria.polite, this.aria.assertive);
        this.pipHome = moved.map((el) => ({ el, parent: el.parentNode, next: el.nextSibling }));
        this.pipCanvasSize = [c.style.width, c.style.height];
        for (const el of moved) doc.body.appendChild(el);
        Object.assign(c.style, { width: "100vw", height: "100vh" });
        for (const [type, f] of this.pageListeners.window) w.addEventListener(type, f);
        for (const [type, f] of this.pageListeners.document) doc.addEventListener(type, f);
        w.addEventListener("resize", () => this.record("page", "resize"));
        w.addEventListener("focus", () => this.record("page", "focus"));
        w.addEventListener("blur", () => this.record("page", "focus"));
        // (closed by the user, or by the page: everything back where it was)
        w.addEventListener("pagehide", () => this.pipClosed(w), { once: true });
        this.devicePixels = [0, 0];
        this.pipObserver = this.observeCanvas(w);
        this.framePending = false; // (the page's frame asked may never come while its tab is hidden)
        this.record("page", "pip");
        this.record("page", "resize");
    }

    pipClosed(w) {
        if (this.pipWindow !== w) return;
        if (this.pipObserver) this.pipObserver.disconnect();
        this.pipObserver = null;
        for (const { el, parent, next } of this.pipHome) {
            if (!parent) continue;
            if (next && next.parentNode === parent) parent.insertBefore(el, next);
            else parent.appendChild(el);
        }
        this.pipHome = [];
        const [width, height] = this.pipCanvasSize || ["100vw", "100vh"];
        Object.assign(this.canvas.style, { width, height });
        this.pipWindow = null;
        this.devicePixels = [0, 0];
        this.framePending = false;
        this.record("page", "pip");
        this.record("page", "resize");
    }

    // Out of picture-in-picture: its window closed (the elements back as it goes).
    pipLeave() {
        this.pipAsked = false;
        if (this.pipWindow) this.pipWindow.close();
    }

    // The browser's own entering of picture-in-picture (the media session's "enterpictureinpicture" action: Chromium
    // offers it as a page playing media is left, its user activation the action's) at `width` × `height`; 0 by 0: not.
    pipAutoEnter(width, height) {
        const ms = navigator.mediaSession;
        if (!ms || typeof ms.setActionHandler !== "function" || !this.pipSupported()) return;
        const on = width > 0 && height > 0;
        if (on === (this.pipAuto !== null)) {
            this.pipAuto = on ? [width, height] : null;
            return;
        }
        this.pipAuto = on ? [width, height] : null;
        try {
            ms.setActionHandler("enterpictureinpicture", on ? () => this.pipEnter(...this.pipAuto) : null);
        } catch (e) {
            this.glue.log(1, `kompoz: picture-in-picture by itself: ${(e && e.message) || e}`);
        }
    }

    // The canvas fills the page (or not: the app's size).
    fill(on) {
        const c = this.canvas;
        if (on) {
            document.documentElement.style.height = "100%";
            Object.assign(document.body.style, { margin: "0", height: "100%", overflow: "hidden" });
            Object.assign(c.style, { width: "100vw", height: "100vh" });
        }
    }

    state() {
        const c = this.canvas;
        this.ariaPlace();
        const r = c.getBoundingClientRect();
        // (the window the canvas is in: the page's, or its picture-in-picture window's)
        const view = (c.ownerDocument && c.ownerDocument.defaultView) || window;
        const pipFocused = this.pipWindow !== null && this.pipWindow.document.hasFocus();
        const m = (q) => (matchMedia(q).matches ? 1 : 0);
        const safe = getComputedStyle(this.safeProbe);
        const px = (v) => parseFloat(v) || 0;
        const hash = location.hash.length > 1 ? location.hash.substring(1) : "";
        let decodedHash = hash;
        try {
            decodedHash = decodeURIComponent(hash);
        } catch {}
        return [
            `width=${r.width}`,
            `height=${r.height}`,
            `ratio=${view.devicePixelRatio || 1}`,
            `device_width=${this.devicePixels[0]}`,
            `device_height=${this.devicePixels[1]}`,
            `dark=${m("(prefers-color-scheme: dark)")}`,
            `reduced_motion=${m("(prefers-reduced-motion: reduce)")}`,
            `fine=${m("(any-pointer: fine)")}`,
            `coarse=${m("(any-pointer: coarse)")}`,
            `focused=${document.hasFocus() || pipFocused ? 1 : 0}`,
            `visible=${this.inSight() ? 1 : 0}`,
            `pip=${this.pipWindow !== null || this.pipAsked ? 1 : 0}`,
            `fullscreen=${document.fullscreenElement ? 1 : 0}`,
            `hash=${encoded(decodedHash)}`,
            `safe=${px(safe.paddingLeft)},${px(safe.paddingTop)},${px(safe.paddingRight)},${px(safe.paddingBottom)}`,
            `screen=${screen.width},${screen.height}`,
            `microphone=${this.devices.microphone ? 1 : 0}`,
            `camera=${this.devices.camera ? 1 : 0}`,
            `refresh=${this.refresh}`,
        ].join("\n");
    }

    listDevices() {
        const md = navigator.mediaDevices;
        if (!md || !md.enumerateDevices) return;
        md.enumerateDevices()
            .then((list) => {
                this.devices = {
                    microphone: list.some((d) => d.kind === "audioinput"),
                    camera: list.some((d) => d.kind === "videoinput"),
                };
                this.record("page", "devices");
            })
            .catch(() => {});
    }

    listen() {
        const c = this.canvas;
        const at = (e) => {
            const r = c.getBoundingClientRect();
            return [e.clientX - r.left, e.clientY - r.top];
        };

        // The canvas's size, in device pixels where the browser tells them.
        this.observeCanvas(window);
        window.addEventListener("resize", () => this.record("page", "resize"));
        // The device pixel ratio's changes (zoom, another screen): a query for the ratio now, again each time.
        const watchRatio = () => {
            const q = matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
            q.addEventListener("change", () => {
                this.record("page", "resize");
                watchRatio();
            }, { once: true });
        };
        watchRatio();
        for (const [query, what] of [
            ["(prefers-color-scheme: dark)", "theme"],
            ["(prefers-reduced-motion: reduce)", "motion"],
            ["(any-pointer: fine)", "pointer"],
            ["(any-pointer: coarse)", "pointer"],
        ]) {
            matchMedia(query).addEventListener("change", () => this.record("page", what));
        }
        window.addEventListener("focus", () => this.record("page", "focus"));
        window.addEventListener("blur", () => this.record("page", "focus"));
        document.addEventListener("visibilitychange", () => {
            const visible = document.visibilityState === "visible";
            this.record("page", visible ? "shown" : "hidden");
            if (visible && this.wantAwake) this.keepAwake(true);
            // (The state kept as the page hides: a phone may end a hidden tab without a pagehide.)
            if (!visible) this.call("kompoz_web_turn", 0, performance.now());
            if (this.sounds) this.soundTicker();
        });
        document.addEventListener("fullscreenchange", () => this.record("page", "fullscreen"));
        window.addEventListener("hashchange", () => {
            if (location.hash !== this.hash) {
                this.hash = location.hash;
                this.record("page", "hash");
            }
        });
        window.addEventListener("pagehide", () => this.call("kompoz_web_save"));
        if (navigator.mediaDevices && navigator.mediaDevices.addEventListener) {
            navigator.mediaDevices.addEventListener("devicechange", () => this.listDevices());
        }

        // Pointers: mice, pens, fingers. A mouse's or pen's press captures the pointer (its release comes outside the
        // canvas too); captured, it is told until it is let go or called off.
        const captured = new Set();
        const pointer = (phase) => (e) => {
            const [x, y] = at(e);
            if (phase === "down" && e.pointerType !== "touch") {
                try {
                    c.setPointerCapture(e.pointerId);
                    captured.add(e.pointerId);
                } catch {}
                if (!this.fieldActive) c.focus({ preventScroll: true });
            }
            if (phase === "up" || phase === "cancel") captured.delete(e.pointerId);
            this.record(
                "pointer",
                phase,
                e.pointerId,
                e.pointerType || "mouse",
                x,
                y,
                e.button,
                e.buttons,
                e.pressure,
                modifiers(e),
                e.timeStamp,
            );
        };
        c.addEventListener("pointerdown", pointer("down"));
        c.addEventListener("pointermove", (e) => {
            // (The moves the browser gathered between frames, each.)
            const all = e.getCoalescedEvents ? e.getCoalescedEvents() : [];
            if (all.length > 1) for (const one of all) pointer("move")(one);
            else pointer("move")(e);
        });
        c.addEventListener("pointerup", pointer("up"));
        c.addEventListener("pointercancel", pointer("cancel"));
        // The capture lost before the release (an element of the page's, an iframe, took it; the release then goes
        // there): the press called off, as a platform's window losing the mouse's capture is.
        c.addEventListener("lostpointercapture", (e) => {
            if (captured.has(e.pointerId)) pointer("cancel")(e);
        });
        c.addEventListener("pointerleave", (e) => {
            if (e.pointerType === "touch" || (e.pointerType === "mouse" && e.buttons)) return;
            pointer("leave")(e);
        });
        // (A press keeps the focus on the text area while a field has it.)
        c.addEventListener("mousedown", (e) => {
            if (this.fieldActive) e.preventDefault();
        });
        c.addEventListener("contextmenu", (e) => e.preventDefault());
        c.addEventListener(
            "wheel",
            (e) => {
                e.preventDefault(); // (Ctrl+wheel, a touchpad's pinch, would zoom the page)
                const [x, y] = at(e);
                this.record("wheel", x, y, e.deltaX, e.deltaY, e.deltaMode, modifiers(e), e.timeStamp);
            },
            { passive: false },
        );

        // Keys.
        const ours = (e) => {
            const t = e.target;
            const pip = this.pipWindow;
            return (
                this.isSurface(t) ||
                t === c ||
                t === document.body ||
                t === document.documentElement ||
                t === window ||
                (pip !== null && (t === pip || t === pip.document.body || t === pip.document.documentElement)) ||
                (this.aria !== null && this.aria.root.contains(t))
            );
        };
        this.pageListener(window, "keydown", (e) => {
            if (!ours(e) || e.isComposing || e.keyCode === 229) return; // (an input method's)
            const m = modifiers(e);
            const rec = ["key", 1, encoded(e.code), encoded(e.key), m, e.timeStamp].join("\t");
            const shortcut = (m & (2 | 4 | 8)) !== 0;
            const lower = e.key.length === 1 ? e.key.toLowerCase() : "";
            const clipboard = (m & 2) !== 0 && !(m & 4) && (lower === "c" || lower === "x" || lower === "v");
            const types = !shortcut && ([...e.key].length === 1 || e.key === "Dead");
            if (clipboard && lower === "v" && !e.repeat) {
                // (Held until the paste event brought the clipboard, or 100 ms.)
                this.releasePaste();
                this.heldPaste = { rec, timer: setTimeout(() => this.releasePaste(), 100) };
                return;
            }
            this.queue.push(rec);
            this.schedule();
            if (!types && !clipboard) e.preventDefault();
        });
        this.pageListener(window, "keyup", (e) => {
            if (!ours(e) || e.isComposing || e.keyCode === 229) return;
            this.record("key", 0, encoded(e.code), encoded(e.key), modifiers(e), e.timeStamp);
        });

        // The text area: what is typed, composed, corrected.
        // (Each surface's; the selection they leave kept: a selection that moves by itself after it is a screen
        // reader's.)
        for (const ta of this.surfaces) {
            const sel = () => (this.surfaceSelection = [ta.selectionStart, ta.selectionEnd]);
            ta.addEventListener("input", () => this.record("input", encoded(ta.value), ...sel()));
            ta.addEventListener("compositionstart", () => {
                this.composing = true;
                this.record("compositionstart");
            });
            ta.addEventListener("compositionupdate", (e) =>
                this.record("compositionupdate", encoded(e.data || ""), encoded(ta.value), ...sel()),
            );
            ta.addEventListener("compositionend", (e) => {
                this.composing = false;
                this.record("compositionend", encoded(e.data || ""), encoded(ta.value), ...sel());
            });
            ta.addEventListener("select", () => this.selectionMoved());
        }
        this.pageListener(document, "selectionchange", () => this.selectionMoved());

        // The clipboard.
        const copy = (cut) => (e) => {
            if (!ours(e)) return;
            this.clipEvent = e;
            this.clipSet = false;
            this.call("kompoz_web_clipboard", cut ? 1 : 0);
            this.clipEvent = null;
            if (this.clipSet) e.preventDefault();
        };
        this.pageListener(document, "copy", copy(false));
        this.pageListener(document, "cut", copy(true));
        this.pageListener(document, "paste", (e) => {
            if (!ours(e)) return;
            e.preventDefault();
            const held = this.heldPaste;
            if (held) clearTimeout(held.timer);
            this.heldPaste = null;
            this.readTransfer(e.clipboardData).then((handle) => {
                if (handle) this.queue.push(`paste\t${handle}`);
                if (held) this.queue.push(held.rec);
                this.schedule();
            });
        });

        // Drops in, and the app's own drags out and back.
        const drag = (phase) => (e) => {
            e.preventDefault();
            const [x, y] = at(e);
            if (phase === "over") {
                e.dataTransfer.dropEffect = this.ownDrag && e.dataTransfer.effectAllowed.includes("ove") ? "move" : "copy";
                this.record("drag", "over", x, y, 0);
            } else if (phase === "enter") {
                if (this.dragInside) return;
                this.dragInside = true;
                const handle = this.ownDrag ? 0 : this.glue.add({ items: this.describe(e.dataTransfer) });
                this.record("drag", "enter", x, y, handle);
            } else if (phase === "leave") {
                if (e.relatedTarget && c.contains(e.relatedTarget)) return;
                this.dragInside = false;
                this.record("drag", "leave", x, y, 0);
            } else {
                this.dragInside = false;
                if (this.ownDrag) {
                    this.record("drag", "drop", x, y, 0);
                    return;
                }
                this.readTransfer(e.dataTransfer).then((handle) => this.record("drag", "drop", x, y, handle || 0));
            }
        };
        c.addEventListener("dragenter", drag("enter"));
        c.addEventListener("dragover", drag("over"));
        c.addEventListener("dragleave", drag("leave"));
        c.addEventListener("drop", drag("drop"));
        c.addEventListener("dragstart", (e) => {
            const [x, y] = at(e);
            this.dragStart = e;
            const taken = this.call("kompoz_web_drag_start", x, y);
            this.dragStart = null;
            if (!taken) {
                e.preventDefault();
                return;
            }
            this.ownDrag = true;
        });
        c.addEventListener("dragend", (e) => {
            if (!this.ownDrag) return;
            this.ownDrag = false;
            this.dragInside = false;
            this.record("dragend", e.dataTransfer ? e.dataTransfer.dropEffect : "none");
        });
    }

    releasePaste() {
        const held = this.heldPaste;
        if (!held) return;
        clearTimeout(held.timer);
        this.heldPaste = null;
        this.queue.push(held.rec);
        this.schedule();
    }

    // A transfer's items as its types say (before its drop: no data).
    describe(dt) {
        const items = [];
        for (const item of dt.items || []) items.push({ kind: item.kind, mime: item.type, name: "" });
        if (!items.length) for (const type of dt.types || []) items.push({ kind: "string", mime: type, name: "" });
        return items;
    }

    // A transfer's strings and files (their bytes read) kept in the glue's table: its handle (0: nothing).
    async readTransfer(dt) {
        if (!dt) return 0;
        const items = [];
        for (const type of dt.types || []) {
            if (type === "Files") continue;
            try {
                items.push({ kind: "string", mime: type, name: "", data: dt.getData(type) });
            } catch {}
        }
        const files = [...(dt.files || [])];
        const read = await Promise.all(
            files.map((f) =>
                f
                    .arrayBuffer()
                    .then((b) => ({ kind: "file", mime: f.type, name: f.name, data: new Uint8Array(b) }))
                    .catch(() => null),
            ),
        );
        for (const r of read) if (r) items.push(r);
        return items.length ? this.glue.add({ items }) : 0;
    }

    // ---- The text area ----

    textInput(active, x, y, w, h, kind) {
        const ta = this.textArea;
        const [mode, enter, capitalize, correct] = kind.split(" ");
        this.fieldActive = !!active;
        if (!active) {
            if (document.activeElement === ta) {
                ta.blur();
                this.canvas.focus({ preventScroll: true });
            }
            return;
        }
        const r = this.canvas.getBoundingClientRect();
        Object.assign(ta.style, {
            left: `${r.left + x}px`,
            top: `${r.top + y}px`,
            width: `${Math.max(1, w)}px`,
            height: `${Math.max(1, h)}px`,
        });
        ta.inputMode = mode || "text";
        ta.enterKeyHint = enter || "enter";
        ta.setAttribute("autocapitalize", capitalize || "off");
        ta.setAttribute("autocorrect", correct || "on");
        ta.spellcheck = correct === "on";
        if (document.activeElement !== ta) ta.focus({ preventScroll: true });
    }

    textSet(text, start, end) {
        const ta = this.textArea;
        if (ta.value !== text) ta.value = text;
        if (ta.selectionStart !== start || ta.selectionEnd !== end) ta.setSelectionRange(start, end);
        this.surfaceSelection = [start, end];
    }

    // The surface's selection moved, neither by a key (the app's: it sets it) nor by what was typed (its input
    // events): a screen reader's, the field's (only while the mirror links a field: its node takes it).
    selectionMoved() {
        const ta = this.textArea;
        if (!this.aria || !this.aria.linked || this.composing || document.activeElement !== ta) return;
        const [start, end] = [ta.selectionStart, ta.selectionEnd];
        if (start === null || (start === this.surfaceSelection[0] && end === this.surfaceSelection[1])) return;
        this.surfaceSelection = [start, end];
        this.record("select", start, end);
    }

    // `el` the surface typing goes into (the text area, or the password input): what the other held moved to it,
    // the focus too; the other emptied.
    useSurface(el) {
        const old = this.textArea;
        if (old === el) return;
        el.value = old.value;
        for (const k of ["left", "top", "width", "height"]) el.style[k] = old.style[k];
        el.inputMode = old.inputMode;
        el.enterKeyHint = old.enterKeyHint;
        for (const a of ["autocapitalize", "autocorrect"]) {
            const v = old.getAttribute(a);
            if (v !== null) el.setAttribute(a, v);
        }
        try {
            el.setSelectionRange(old.selectionStart, old.selectionEnd);
        } catch {}
        const focused = document.activeElement === old;
        this.textArea = el;
        if (focused) el.focus({ preventScroll: true });
        old.value = "";
    }

    // ---- Screen readers: the ARIA mirror (aria.rs) ----

    // The mirror's root (over the canvas, just after it on the page: read where the app is), its live regions,
    // its listeners: made at its first operations.
    ariaStart() {
        const root = document.createElement("div");
        root.id = "kompoz-aria";
        Object.assign(root.style, {
            position: "fixed",
            left: "0px",
            top: "0px",
            width: "0px",
            height: "0px",
            margin: "0",
            padding: "0",
            pointerEvents: "none",
            color: "transparent",
            background: "transparent",
            userSelect: "none",
            webkitUserSelect: "none",
            font: "12px sans-serif",
            whiteSpace: "pre",
            overflow: "visible",
        });
        this.canvas.after(root);
        // (What is said: written into a live region after it was emptied, so that the same words are said again.)
        const region = (assertive) => {
            const d = document.createElement("div");
            d.setAttribute("aria-live", assertive ? "assertive" : "polite");
            d.setAttribute("aria-atomic", "true");
            Object.assign(d.style, {
                position: "fixed",
                left: "0px",
                top: "0px",
                width: "1px",
                height: "1px",
                overflow: "hidden",
                clipPath: "inset(50%)",
                whiteSpace: "nowrap",
                pointerEvents: "none",
            });
            root.after(d);
            return d;
        };
        this.aria = {
            root,
            nodes: new Map(),
            linked: null,
            focused: "",
            focusing: false,
            polite: region(false),
            assertive: region(true),
        };
        const nodeOf = (t) => {
            for (let e = t; e && e !== root; e = e.parentElement) if (e._kz) return e;
            return null;
        };
        root.addEventListener("click", (e) => {
            e.preventDefault();
            const action = e.target.closest && e.target.closest("[data-kz-action]");
            if (action && action._kzNode) {
                this.record("aria", action._kzNode, "custom", action.getAttribute("data-kz-action"));
                return;
            }
            const el = nodeOf(e.target);
            if (el) this.record("aria", el._kz.id, "click");
        });
        root.addEventListener("contextmenu", (e) => {
            e.preventDefault();
            const el = nodeOf(e.target);
            if (el) this.record("aria", el._kz.id, "longclick");
        });
        root.addEventListener("focusin", (e) => {
            if (this.aria.focusing) return;
            const el = nodeOf(e.target);
            if (el && el === e.target) this.record("aria", el._kz.id, "focus");
        });
        // A slider's keys while it isn't the app's focused node (a screen reader's increment: its arrow keys sent to
        // the element): its value stepped. The focused one's keys are the app's, as any.
        root.addEventListener(
            "keydown",
            (e) => {
                const el = nodeOf(e.target);
                if (!el || el !== e.target || el._kz.id === this.aria.focused) return;
                const a = el._kz.attrs;
                const step = Number(a.get("data-step"));
                if (!step || !a.has("aria-valuenow")) return;
                const [now, min, max] = ["aria-valuenow", "aria-valuemin", "aria-valuemax"].map((k) => Number(a.get(k)));
                const v = {
                    ArrowUp: now + step,
                    ArrowRight: now + step,
                    ArrowDown: now - step,
                    ArrowLeft: now - step,
                    PageUp: now + 2 * step,
                    PageDown: now - 2 * step,
                    Home: min,
                    End: max,
                }[e.key];
                if (v === undefined) return;
                e.preventDefault();
                e.stopPropagation();
                this.record("aria", el._kz.id, "progress", Math.min(max, Math.max(min, v)));
            },
            true,
        );
        // A scrollable's element scrolls (a screen reader's scrolling, a page at a time): a page of the app's,
        // forward or back; the element back in its middle. (Less than half its size is a screen reader bringing an
        // element into view: not a page.)
        root.addEventListener(
            "scroll",
            (e) => {
                const el = e.target;
                if (!el._kz || !el._kz.scroll) return;
                const k = el._kz;
                const [px, py] = k.pad;
                const [dx, dy] = [el.scrollLeft - px, el.scrollTop - py];
                if (!dx && !dy) return;
                let direction = 0;
                if (Math.abs(dy) >= Math.abs(dx)) {
                    if (Math.abs(dy) >= py / 2) direction = Math.sign(dy);
                } else if (Math.abs(dx) >= px / 2) {
                    direction = Math.sign(dx);
                }
                if (direction) this.record("aria", k.id, "scroll", direction > 0 ? "forward" : "backward");
                el.scrollLeft = px;
                el.scrollTop = py;
            },
            true,
        );
    }

    // The root over the canvas.
    ariaPlace() {
        if (!this.aria) return;
        const r = this.canvas.getBoundingClientRect();
        Object.assign(this.aria.root.style, {
            left: `${r.left}px`,
            top: `${r.top}px`,
            width: `${r.width}px`,
            height: `${r.height}px`,
        });
    }

    // The module's operations (aria.rs's lines), done; then each element touched drawn as its attributes say, and
    // the keyboard's focus put where the app's is.
    ariaApply(text) {
        if (!this.aria) this.ariaStart();
        const m = this.aria;
        const touched = new Set();
        const active = document.activeElement;
        let moved = false;
        const node = (id) => m.nodes.get(id);
        for (const line of text.split("\n")) {
            const f = line.split("\t");
            const op = f[0];
            if (op === "new") {
                const el = document.createElement("div");
                el.id = `kompoz-node-${f[1]}`;
                el._kz = { id: f[1], attrs: new Map(), applied: new Set(), text: null, actions: null, spacer: null, scroll: false, pad: [0, 0] };
                Object.assign(el.style, { position: "absolute", boxSizing: "border-box", margin: "0", padding: "0", outline: "none" });
                m.nodes.set(f[1], el);
                touched.add(el);
            } else if (op === "attr" || op === "unattr") {
                const el = node(f[1]);
                if (!el) continue;
                if (op === "attr") el._kz.attrs.set(f[2], decodeURIComponent(f[3] || ""));
                else el._kz.attrs.delete(f[2]);
                touched.add(el);
            } else if (op === "order") {
                const parent = f[1] === "" ? m.root : node(f[1]);
                if (!parent) continue;
                // (Only what is out of place moved: moving an element takes the focus from it.)
                const managed = (n) => n && n.nodeType === 1 && (n._kz || n._kzActions);
                const nextManaged = (n) => {
                    while (n && !managed(n)) n = n.nextSibling;
                    return n;
                };
                let cursor = nextManaged(parent.firstChild);
                for (const id of f[2] ? f[2].split(",") : []) {
                    const el = node(id);
                    if (!el) continue;
                    for (const w of el._kz.actions ? [el, el._kz.actions] : [el]) {
                        if (cursor === w) {
                            cursor = nextManaged(w.nextSibling);
                        } else {
                            parent.insertBefore(w, cursor);
                            touched.add(el);
                        }
                    }
                }
            } else if (op === "remove") {
                const el = node(f[1]);
                if (!el) continue;
                if (el._kz.actions) el._kz.actions.remove();
                el.remove();
                m.nodes.delete(f[1]);
                for (const d of el.querySelectorAll("div")) if (d._kz && m.nodes.get(d._kz.id) === d) m.nodes.delete(d._kz.id);
                if (m.linked && !m.nodes.has(m.linked.id)) this.ariaLink(null);
            } else if (op === "link") {
                const was = m.linked && node(m.linked.id);
                if (was) touched.add(was);
                this.ariaLink(f[1] ? { id: f[1], multiLine: f[2] === "1", password: f[3] === "1" } : null);
                const now = m.linked && node(m.linked.id);
                if (now) touched.add(now);
            } else if (op === "focus") {
                m.focused = f[1] || "";
                moved = true;
            } else if (op === "say") {
                const region = f[1] === "1" ? m.assertive : m.polite;
                const words = decodeURIComponent(f[2] || "");
                region.textContent = "";
                setTimeout(() => (region.textContent = words), 50);
            }
        }
        // (Parents before their children: a child's place is from its parent's.)
        const depth = (el) => {
            let d = 0;
            for (let e = el; e && e !== m.root; e = e.parentElement) d++;
            return d;
        };
        for (const el of [...touched].sort((a, b) => depth(a) - depth(b))) {
            if (el.isConnected) this.ariaDraw(el, touched);
        }
        this.ariaPlace();
        // The keyboard's focus where the app's went (the text area's while a field is typed into: not taken from it).
        const focusOn = (el) => {
            m.focusing = true;
            try {
                el.focus({ preventScroll: true });
            } finally {
                m.focusing = false;
            }
        };
        const target = m.focused ? node(m.focused) : null;
        const typing = this.fieldActive && this.isSurface(document.activeElement);
        if (moved && target && !typing && !(m.linked && m.linked.id === m.focused)) {
            if (document.activeElement !== target) focusOn(target);
        } else if (moved && !target && m.root.contains(document.activeElement)) {
            focusOn(this.canvas);
        } else if (active && active !== document.activeElement && m.root.contains(active) && !typing) {
            focusOn(active); // (moved: its focus given back)
        }
    }

    // The text area (a password field's: the password input) linked to a field's node (its element while it is),
    // or unlinked (hidden from screen readers again).
    ariaLink(link) {
        const m = this.aria;
        for (const surface of this.surfaces) {
            surface.setAttribute("aria-hidden", "true");
            for (const k of ["aria-label", "aria-description", "aria-invalid", "aria-disabled", "aria-multiline"]) {
                surface.removeAttribute(k);
            }
        }
        m.linked = link;
        if (!link) {
            if (this.textArea !== this.surfaces[0]) this.useSurface(this.surfaces[0]);
            return;
        }
        this.useSurface(link.password ? this.surfaces[1] : this.surfaces[0]);
        this.textArea.removeAttribute("aria-hidden");
    }

    // A node's element as its attributes say: ARIA's and the platform's attributes, its text, where it is (from its
    // parent's corner; in a scrollable's element, from the middle it is kept at), a scrollable's scrolling, its
    // custom actions' buttons beside it. A linked field's element owns the text area, which has its name and states.
    ariaDraw(el, touched) {
        const m = this.aria;
        const k = el._kz;
        const a = k.attrs;
        const linked = m.linked && m.linked.id === k.id;
        const want = new Map();
        for (const [name, value] of a) if (!name.startsWith("#") && name !== "data-actions") want.set(name, value);
        if (linked) {
            const surface = this.textArea;
            for (const name of ["aria-label", "aria-description", "aria-invalid", "aria-disabled"]) {
                if (a.has(name)) surface.setAttribute(name, a.get(name));
                else surface.removeAttribute(name);
                want.delete(name);
            }
            if (surface.tagName === "TEXTAREA") surface.setAttribute("aria-multiline", m.linked.multiLine ? "true" : "false");
            want.delete("tabindex");
            want.set("role", "none");
            want.set("aria-owns", surface.id);
        }
        for (const name of k.applied) if (!want.has(name)) el.removeAttribute(name);
        for (const [name, value] of want) if (el.getAttribute(name) !== value) el.setAttribute(name, value);
        k.applied = new Set(want.keys());
        // (A clickable's own listener: browsers tell screen readers an element with one can be clicked.)
        el.onclick = a.has("data-click") ? ariaClickable : null;
        const text = linked ? "" : a.get("#text") || "";
        const lines = text ? a.get("#lines") || "" : "";
        // (Laid out: a line each where the canvas draws it, its text stretched to the line's width, so that what a
        // screen reader highlights and its characters' extents are there; else one text node flowing.)
        const shape = lines ? `${text}\u0000${lines}` : "";
        if (text && !lines) {
            if (k.text && k.text.nodeType !== Node.TEXT_NODE) {
                k.text.remove();
                k.text = null;
            }
            if (!k.text) {
                k.text = document.createTextNode("");
                el.insertBefore(k.text, el.firstChild);
            }
            if (k.text.data !== text) k.text.data = text;
            k.shape = "";
        } else if (text) {
            if (k.text && k.text.nodeType === Node.TEXT_NODE) {
                k.text.remove();
                k.text = null;
            }
            if (!k.text) {
                k.text = document.createElement("span");
                el.insertBefore(k.text, el.firstChild);
            }
            if (k.shape !== shape) {
                k.shape = shape;
                k.text.replaceChildren(
                    ...lines.split(";").map((line) => {
                        const [start, end, lx, ly, lw, lh] = line.split(" ").map(Number);
                        const span = document.createElement("span");
                        span.textContent = text.slice(start, end);
                        Object.assign(span.style, {
                            position: "absolute",
                            left: `${lx}px`,
                            top: `${ly}px`,
                            height: `${lh}px`,
                            lineHeight: `${lh}px`,
                            fontSize: `${Math.max(1, lh * 0.8)}px`,
                            whiteSpace: "pre",
                            transformOrigin: "0 0",
                        });
                        span._kzWidth = lw;
                        return span;
                    }),
                );
                // (Its own width measured once it is in the page: scaled to the line's.)
                for (const span of k.text.children) {
                    const natural = span.getBoundingClientRect().width;
                    span.style.transform = natural > 0 ? `scaleX(${span._kzWidth / natural})` : "";
                }
            }
        } else if (k.text) {
            k.text.remove();
            k.text = null;
            k.shape = "";
        }
        const [x, y, w, h] = (a.get("#rect") || "0 0 0 0").split(" ").map(Number);
        const p = el.parentElement;
        const [px, py] = p && p._kz && p._kz.scroll ? p._kz.pad : [0, 0];
        Object.assign(el.style, { left: `${x + px}px`, top: `${y + py}px`, width: `${w}px`, height: `${h}px` });
        const scroll = a.has("data-scroll");
        if (scroll !== k.scroll || (scroll && (k.pad[0] !== w || k.pad[1] !== h))) {
            k.scroll = scroll;
            k.pad = scroll ? [w, h] : [0, 0];
            Object.assign(el.style, { overflow: scroll ? "scroll" : "visible", scrollbarWidth: scroll ? "none" : "" });
            if (scroll && !k.spacer) {
                k.spacer = document.createElement("div");
                k.spacer.setAttribute("aria-hidden", "true");
                Object.assign(k.spacer.style, { position: "absolute", left: "0px", top: "0px" });
                el.insertBefore(k.spacer, k.text ? k.text.nextSibling : el.firstChild);
            } else if (!scroll && k.spacer) {
                k.spacer.remove();
                k.spacer = null;
            }
            if (k.spacer) Object.assign(k.spacer.style, { width: `${3 * w}px`, height: `${3 * h}px` });
            el.scrollLeft = k.pad[0];
            el.scrollTop = k.pad[1];
            // (Its children's places are from its middle now.)
            for (const c of el.children) if (c._kz && !touched.has(c)) this.ariaDraw(c, touched);
        }
        const labels = a.has("data-actions") ? a.get("data-actions").split("\n") : [];
        if (labels.length) {
            if (!k.actions) {
                k.actions = document.createElement("div");
                k.actions._kzActions = true;
                k.actions.setAttribute("role", "group");
                el.after(k.actions);
            }
            const box = k.actions;
            Object.assign(box.style, { position: "absolute", left: el.style.left, top: el.style.top, width: `${w}px`, height: `${h}px` });
            if (box.getAttribute("data-labels") !== labels.join("\n")) {
                box.setAttribute("data-labels", labels.join("\n"));
                box.replaceChildren(
                    ...labels.map((label, i) => {
                        const b = document.createElement("div");
                        b.setAttribute("role", "button");
                        b.setAttribute("data-kz-action", String(i));
                        b.tabIndex = -1;
                        b._kzNode = k.id;
                        b.onclick = ariaClickable;
                        b.textContent = label;
                        Object.assign(b.style, { position: "absolute", inset: "0px", outline: "none" });
                        return b;
                    }),
                );
            }
        } else if (k.actions) {
            k.actions.remove();
            k.actions = null;
        }
    }

    // ---- The clipboard ----

    clipCommit(inEvent) {
        const decoder = new TextDecoder();
        const items = this.clip;
        this.clip = [];
        if (inEvent && this.clipEvent && this.clipEvent.clipboardData) {
            const data = this.clipEvent.clipboardData;
            for (const { mime, bytes } of items) {
                if (TEXT_TYPES.has(mime) || mime.startsWith("text/")) data.setData(mime, decoder.decode(bytes));
            }
            this.clipSet = true;
            // (An image goes through the Clipboard API: an event's data holds strings only.)
            const images = items.filter((i) => i.mime.startsWith("image/"));
            if (!images.length) return;
            this.clipWrite(images.concat(items.filter((i) => i.mime === "text/plain" || i.mime === "text/html")));
            return;
        }
        this.clipWrite(items);
    }

    clipWrite(items) {
        const cb = navigator.clipboard;
        if (!cb) return;
        const supported = items.filter(
            (i) => i.mime === "text/plain" || i.mime === "text/html" || i.mime === "image/png",
        );
        const write = supported.length && typeof ClipboardItem === "function" && cb.write
            ? cb.write([new ClipboardItem(Object.fromEntries(supported.map((i) => [i.mime, new Blob([i.bytes], { type: i.mime })])))])
            : cb.writeText
              ? cb.writeText("")
              : null;
        if (write) write.catch((e) => this.glue.log(1, `kompoz: the clipboard refused the copy: ${(e && e.message) || e}`));
    }

    // The app's drag handed to the browser's (only in a dragstart): what it carries, the actions it allows.
    dragOut(actions) {
        const e = this.dragStart;
        const items = this.clip;
        this.clip = [];
        if (!e || !e.dataTransfer) return 0;
        const dt = e.dataTransfer;
        const decoder = new TextDecoder();
        let label = "";
        for (const { mime, bytes } of items) {
            if (!mime.startsWith("text/")) continue;
            const text = decoder.decode(bytes);
            dt.setData(mime, text);
            if (mime === "text/plain") label = text;
        }
        const copy = actions & 1, move = actions & 2, link = actions & 4;
        dt.effectAllowed = copy && move && link ? "all" : copy && move ? "copyMove" : copy && link ? "copyLink"
            : move && link ? "linkMove" : move ? "move" : link ? "link" : "copy";
        // The decoration drawn by the app, read back as its drag began (WebGPU reads back a turn later: the drag's
        // own `dragstart` can't wait for it); a label of what it carries where it isn't there yet.
        const drawn = this.dragImage;
        this.dragImage = null;
        if (drawn) {
            document.body.appendChild(drawn.canvas);
            dt.setDragImage(drawn.canvas, drawn.x, drawn.y);
            setTimeout(() => drawn.canvas.remove(), 0);
            return 1;
        }
        const image = document.createElement("canvas");
        const g = image.getContext("2d");
        g.font = "13px sans-serif";
        const text = label.length > 40 ? `${label.slice(0, 39)}…` : label || "⋯";
        const w = Math.ceil(g.measureText(text).width) + 16;
        image.width = w;
        image.height = 24;
        Object.assign(image.style, { position: "fixed", left: "-1000px", top: "0px" });
        g.fillStyle = "rgba(60,60,60,0.85)";
        g.fillRect(0, 0, w, 24);
        g.fillStyle = "#fff";
        g.font = "13px sans-serif";
        g.fillText(text, 8, 16);
        document.body.appendChild(image);
        dt.setDragImage(image, 0, 0);
        setTimeout(() => image.remove(), 0);
        return 1;
    }

    // ---- Text drawn by the browser ----

    measure(text, font) {
        if (!this.measureContext) {
            const canvas = typeof OffscreenCanvas === "function" ? new OffscreenCanvas(1, 1) : document.createElement("canvas");
            this.measureContext = canvas.getContext("2d");
        }
        const g = this.measureContext;
        g.font = font;
        const m = g.measureText(text);
        const ascent = m.fontBoundingBoxAscent ?? m.actualBoundingBoxAscent;
        const descent = m.fontBoundingBoxDescent ?? m.actualBoundingBoxDescent;
        return [
            m.width,
            m.actualBoundingBoxLeft,
            m.actualBoundingBoxRight,
            m.actualBoundingBoxAscent,
            m.actualBoundingBoxDescent,
            ascent,
            descent,
        ].join(" ");
    }

    draw(text, font, w, h, x, y) {
        if (!this.drawCanvas) {
            this.drawCanvas = typeof OffscreenCanvas === "function" ? new OffscreenCanvas(w, h) : document.createElement("canvas");
        }
        const canvas = this.drawCanvas;
        if (canvas.width < w) canvas.width = w;
        if (canvas.height < h) canvas.height = h;
        const g = canvas.getContext("2d", { willReadFrequently: true });
        g.clearRect(0, 0, w, h);
        g.font = font;
        g.textBaseline = "alphabetic";
        g.fillStyle = "#fff";
        g.fillText(text, x, y);
        return new Uint8Array(g.getImageData(0, 0, w, h).data.buffer);
    }

    // ---- Images from http(s) ----

    // `url` fetched and decoded by the browser, scaled down to fit `w` by `h` (to cover it with `fill`; 0: as it
    // is), its EXIF orientation applied as `exif` says (0: none; 1: not a PNG's; 2: any), and further to fit `maxW`
    // by `maxH` (Coil's maxBitmapSize; 0: no limit that way): its pixels, after the width and height and the picture's
    // own (upright), kept for the module (web_image_result). With `exif` + 4 a JPEG with a gain map (Ultra HDR) comes as its file's bytes, after a
    // width and height of 0: KompozR decodes it (the browser's pixels have no gain map). With `exif` + 8 so does a GIF or
    // an animated WebP (the browser gives its first frame).
    loadImage(url, w, h, fill, exif, maxW, maxH) {
        const load = async () => {
            const response = await fetch(url);
            if (!response.ok) throw new Error(`HTTP ${response.status}`);
            return response.blob();
        };
        return this.decodeImage(url, load, w, h, fill, exif, maxW, maxH);
    }

    // What `load` gives (a Blob: a file's bytes) decoded as loadImage says; `name`: what it is called in the log.
    decodeImage(name, load, w, h, fill, exif, maxW, maxH) {
        const hdr = (exif & 4) !== 0;
        const animated = (exif & 8) !== 0;
        exif &= 3;
        const id = this.nextImage++;
        const entry = { done: false, bytes: null };
        this.images.set(id, entry);
        const work = (async () => {
            const blob = await load();
            const whole = async () => {
                const bytes = new Uint8Array(16 + blob.size);
                bytes.set(new Uint8Array(await blob.arrayBuffer()), 16);
                entry.bytes = bytes;
            };
            const magic = new Uint8Array(await blob.slice(0, 21).arrayBuffer());
            const text = String.fromCharCode(...magic);
            const moves = text.startsWith("GIF8") || (text.startsWith("WEBPVP8X", 8) && (magic[20] & 2) !== 0);
            if (animated && moves) return whole();
            if (hdr && magic[0] === 0xff && magic[1] === 0xd8) {
                // (said in its metadata: the file's start)
                const start = new TextDecoder("latin1").decode(await blob.slice(0, 1 << 18).arrayBuffer());
                if (start.includes("hdr-gain-map/1.0/") || start.includes("urn:iso:std:iso:ts:21496:-1")) {
                    return whole();
                }
            }
            const png = magic[0] === 0x89 && magic[1] === 0x50 && magic[2] === 0x4e && magic[3] === 0x47;
            // (the browser's default, "from-image", applies it; "none" leaves the pixels as stored)
            const upright = exif === 2 || (exif === 1 && !png);
            // ("none" is the older name of leaving it, some browsers know only "from-image": then the default)
            const bitmap = await createImageBitmap(blob, { imageOrientation: upright ? "from-image" : "none" }).catch(
                (e) => (e instanceof TypeError ? createImageBitmap(blob) : Promise.reject(e)),
            );
            let [tw, th] = [bitmap.width, bitmap.height];
            if (w > 0 && h > 0) {
                const k = fill ? Math.max(w / tw, h / th) : Math.min(w / tw, h / th);
                if (k < 1) [tw, th] = [Math.max(1, Math.round(tw * k)), Math.max(1, Math.round(th * k))];
            }
            const most = Math.min(maxW > 0 ? maxW / tw : 1, maxH > 0 ? maxH / th : 1);
            if (most < 1) [tw, th] = [Math.max(1, Math.floor(tw * most)), Math.max(1, Math.floor(th * most))];
            const canvas = typeof OffscreenCanvas === "function" ? new OffscreenCanvas(tw, th) : document.createElement("canvas");
            canvas.width = tw;
            canvas.height = th;
            const g = canvas.getContext("2d", { willReadFrequently: true });
            // (scaled down as an area average does it, not by its nearest pixels)
            g.imageSmoothingQuality = "high";
            g.drawImage(bitmap, 0, 0, tw, th);
            const [fullW, fullH] = [bitmap.width, bitmap.height];
            bitmap.close();
            const pixels = g.getImageData(0, 0, tw, th).data;
            const bytes = new Uint8Array(16 + pixels.length);
            const head = new DataView(bytes.buffer);
            head.setUint32(0, tw, true);
            head.setUint32(4, th, true);
            head.setUint32(8, fullW, true);
            head.setUint32(12, fullH, true);
            bytes.set(pixels, 16);
            entry.bytes = bytes;
        })()
            .catch((e) => this.glue.log(1, `kompoz: can't load ${name}: ${(e && e.message) || e}`))
            .finally(() => {
                entry.done = true;
            });
        this.glue.track(work);
        return id;
    }

    imageResult(id) {
        const entry = this.images.get(id);
        if (!entry) return -1;
        if (!entry.done) return -2;
        this.images.delete(id);
        return this.glue.hold(entry.bytes);
    }

    // ---- The rest ----

    keepAwake(on) {
        this.wantAwake = !!on;
        if (!on) {
            if (this.wakeLock) this.wakeLock.release().catch(() => {});
            this.wakeLock = null;
            return;
        }
        if (!navigator.wakeLock || this.wakeLock) return;
        navigator.wakeLock
            .request("screen")
            .then((lock) => {
                this.wakeLock = lock;
                lock.addEventListener("release", () => {
                    if (this.wakeLock === lock) this.wakeLock = null;
                });
            })
            .catch(() => {});
    }

    storageKey(key) {
        return `kompoz:${location.pathname}:${key}`;
    }

    saveFile(path, bytes) {
        if (this.glue.onFile) return this.glue.onFile(path, bytes);
        const a = document.createElement("a");
        a.href = URL.createObjectURL(new Blob([bytes]));
        a.download = path.split(/[\\/]/).pop() || "file";
        a.click();
        setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    }

    // ---- File dialogs (FileKit's: kompoz-platform's web/filekit.rs) ------------------------------------------------
    //
    // The browser's pickers: showOpenFilePicker, showDirectoryPicker and showSaveFilePicker where it has them (their
    // handles kept, so that what the app writes goes to the user's file), else a file input (what it picked read;
    // a save then a download of what is written, under its name). What was picked comes back as a `filepick` record:
    // the dialog's id, a transfer of its items (their paths under the pick, their bytes; folders as `dir` items), or
    // why it failed. Handles are kept by `<id>/<path>`, the app's file's key.

    pickTypes(accept) {
        if (!accept) return undefined;
        const parts = accept.split(",").filter((p) => p);
        const extensions = parts.filter((p) => p.startsWith("."));
        const types = {};
        if (extensions.length) types["application/octet-stream"] = extensions;
        for (const m of parts.filter((p) => !p.startsWith("."))) types[m] = [];
        return [{ description: accept, accept: types }];
    }

    async readDirectory(id, dir, path, items) {
        for await (const [name, h] of dir.entries()) {
            const at = `${path}/${name}`;
            this.fileHandles.set(`${id}/${at}`, h);
            if (h.kind === "file") {
                const f = await h.getFile();
                items.push({ kind: "file", mime: f.type, name: at, data: new Uint8Array(await f.arrayBuffer()) });
            } else {
                items.push({ kind: "dir", mime: "", name: at });
                await this.readDirectory(id, h, at, items);
            }
        }
    }

    // kind: 0 files to open, 1 a folder, 2 where to save.
    async pickFiles(id, kind, accept, multiple, name) {
        if (!this.fileHandles) this.fileHandles = new Map();
        const done = (items, error) =>
            this.record("filepick", id, items && items.length ? this.glue.add({ items }) : 0, encoded(error || ""));
        const aborted = (e) => e && e.name === "AbortError";
        try {
            if (kind === 2) {
                if (window.showSaveFilePicker) {
                    let handle;
                    try {
                        handle = await showSaveFilePicker({ suggestedName: name, types: this.pickTypes(accept) });
                    } catch (e) {
                        if (aborted(e)) return done([]);
                        throw e;
                    }
                    this.fileHandles.set(`${id}/${handle.name}`, handle);
                    return done([{ kind: "file", mime: "", name: handle.name }]);
                }
                // (no save picker: written, it is downloaded under its name)
                return done([{ kind: "file", mime: "", name: name || "file" }]);
            }
            if (kind === 1 && window.showDirectoryPicker) {
                let dir;
                try {
                    dir = await showDirectoryPicker({ mode: "readwrite" });
                } catch (e) {
                    if (aborted(e)) return done([]);
                    throw e;
                }
                const items = [{ kind: "dir", mime: "", name: dir.name }];
                this.fileHandles.set(`${id}/${dir.name}`, dir);
                await this.readDirectory(id, dir, dir.name, items);
                return done(items);
            }
            if (kind === 0 && window.showOpenFilePicker) {
                let handles;
                try {
                    handles = await showOpenFilePicker({ multiple: !!multiple, types: this.pickTypes(accept) });
                } catch (e) {
                    if (aborted(e)) return done([]);
                    throw e;
                }
                const items = [];
                for (const h of handles) {
                    const f = await h.getFile();
                    this.fileHandles.set(`${id}/${f.name}`, h);
                    items.push({ kind: "file", mime: f.type, name: f.name, data: new Uint8Array(await f.arrayBuffer()) });
                }
                return done(items);
            }
            const input = document.createElement("input");
            input.type = "file";
            input.accept = accept;
            input.multiple = !!multiple;
            if (kind === 1) input.webkitdirectory = true;
            let answered = false;
            input.addEventListener("change", async () => {
                if (answered) return;
                answered = true;
                const items = [];
                const files = [...input.files];
                // (a folder: the one picked, the first part of its files' paths; an empty one isn't told)
                if (kind === 1 && files.length) items.push({ kind: "dir", mime: "", name: files[0].webkitRelativePath.split("/")[0] });
                for (const f of files) {
                    const at = kind === 1 && f.webkitRelativePath ? f.webkitRelativePath : f.name;
                    const data = new Uint8Array(await f.arrayBuffer().catch(() => new ArrayBuffer(0)));
                    items.push({ kind: "file", mime: f.type, name: at, data });
                }
                done(items);
            });
            input.addEventListener("cancel", () => {
                if (!answered) {
                    answered = true;
                    done([]);
                }
            });
            input.click();
        } catch (e) {
            done(null, `kompoz: the browser's file dialog failed: ${(e && e.message) || e}`);
        }
    }

    // What the app wrote to a picked file (`key`: `<id>/<path>`): to the user's file through its handle (a new one
    // made in a picked folder's), else downloaded under its name.
    async fileWrite(key, bytes) {
        const handles = this.fileHandles || new Map();
        try {
            let handle = handles.get(key);
            if (!handle) {
                const slash = key.lastIndexOf("/");
                const dir = handles.get(key.substring(0, slash));
                if (dir && dir.kind === "directory") {
                    handle = await dir.getFileHandle(key.substring(slash + 1), { create: true });
                    handles.set(key, handle);
                }
            }
            if (handle && handle.kind === "file" && handle.createWritable) {
                const w = await handle.createWritable();
                await w.write(bytes);
                await w.close();
                return;
            }
        } catch (e) {
            this.glue.log(1, `kompoz: can't write ${key}: ${(e && e.message) || e}`);
            return;
        }
        this.saveFile(key, bytes);
    }

    // A folder made in a picked folder (through its handle), or an entry of one removed.
    async fileFolder(key, remove) {
        const handles = this.fileHandles || new Map();
        const slash = key.lastIndexOf("/");
        const dir = handles.get(key.substring(0, slash));
        if (!dir || dir.kind !== "directory") return;
        const name = key.substring(slash + 1);
        try {
            if (remove) {
                await dir.removeEntry(name, { recursive: true });
                for (const k of [...handles.keys()]) if (k === key || k.startsWith(`${key}/`)) handles.delete(k);
            } else {
                handles.set(key, await dir.getDirectoryHandle(name, { create: true }));
            }
        } catch (e) {
            this.glue.log(1, `kompoz: ${key}: ${(e && e.message) || e}`);
        }
    }

    // ---- Media: a <video> each, never in the page (kompoz-platform's web/media_player.rs) ------------------------
    //
    // A session's element is a handle of the glue's table: the WebGPU device copies its frames from it (webgpu.js's
    // gpu_copy_external). What it does comes back as `media` records (the handle, what, the rest): ready, buffering,
    // seeked (a seek of the app's done), looped (the element's own loop wrapped), ended, resize, paused (by the
    // browser: an autoplay policy, the system), error (a MediaError's code, whether the server answered, the
    // message), tracks, cues, metadata; and done (the work of an id — a thumbnail, a fetch — done: its bytes kept
    // until the module takes them).

    mediaNew(audioOnly) {
        const v = document.createElement(audioOnly ? "audio" : "video");
        v.controls = false;
        v.autoplay = false;
        v.loop = false;
        v.preload = "auto";
        v.setAttribute("playsinline", "");
        v.setAttribute("webkit-playsinline", "");
        const handle = this.glue.add(v);
        const m = {
            v,
            audioOnly: !!audioOnly,
            listeners: [],
            urls: [],
            src: "",
            cors: false,
            retried: false,
            ready: false,
            buffering: false,
            playing: false,
            ownSeeks: 0,
            released: false,
            // (the audio effects and silences: what was asked, the WebAudio graph once one is made, the rate asked)
            fx: null,
            skip: false,
            graph: null,
            rate: 1,
            fast: false,
            skipTimer: 0,
            crossOrigin: false,
            // (frames: settling ones after an event, those requestVideoFrameCallback told, the time last looked at)
            dirty: 0,
            frames: 0,
            seenFrames: 0,
            lastTime: -1,
            mediaTime: -1,
            reported: new WeakSet(),
        };
        this.media.set(handle, m);
        this.mediaListen(m, handle);
        return handle;
    }

    // The element's events as the session's records (again for a new element of the session's: mediaAudioOnly).
    mediaListen(m, handle) {
        const v = m.v;
        const audioOnly = m.audioOnly;
        const rec = (what, ...fields) => {
            if (!m.released) this.record("media", handle, what, ...fields);
        };
        const on = (target, type, f) => {
            target.addEventListener(type, f);
            m.listeners.push([target, type, f]);
        };
        // (a decoder may hand the frame a moment after the event: looked at a few turns after it)
        const settle = () => {
            m.dirty = 3;
            this.schedule();
        };
        const buffering = (on) => {
            if (!m.ready || m.buffering === on) return;
            m.buffering = on;
            rec("buffering", on ? 1 : 0);
        };
        const ready = () => {
            if (m.ready) return;
            m.ready = true;
            const d = v.duration;
            const sound = v.mozHasAudio !== undefined ? v.mozHasAudio : v.audioTracks ? v.audioTracks.length > 0 : null;
            rec("ready", Number.isFinite(d) && d > 0 ? Math.round(d * 1000) : 0, this.mediaWidth(m), this.mediaHeight(m),
                sound === null ? "" : sound ? 1 : 0, "");
            this.mediaTracks(m, rec);
            this.mediaAudio(m);
            settle();
        };
        on(v, "loadeddata", ready);
        on(v, "canplay", () => {
            ready();
            buffering(false);
        });
        on(v, "waiting", () => buffering(true));
        on(v, "playing", () => buffering(false));
        on(v, "seeked", () => {
            settle();
            if (!m.ready) return;
            // (stage 18: the place an element of the session's took over from: no seek of the app's, nor a loop)
            if (m.swapSeek) {
                m.swapSeek = false;
                return;
            }
            // (a burst of seeks ends with one: it answers them all)
            if (m.ownSeeks > 0) {
                m.ownSeeks = 0;
                rec("seeked", Math.round(v.currentTime * 1000));
            } else if (v.loop) {
                rec("looped");
            }
        });
        on(v, "ended", () => {
            if (m.ready) rec("ended");
        });
        on(v, "resize", () => {
            settle();
            if (m.ready && this.mediaWidth(m) > 0) rec("resize", this.mediaWidth(m), this.mediaHeight(m));
        });
        on(v, "pause", () => {
            // (a pause of the app's set `playing` first; the media's end is told as its end)
            if (m.ready && m.playing && !v.ended) {
                m.playing = false;
                rec("paused");
            }
        });
        on(v, "error", () => this.mediaError(m, rec));
        for (const list of [v.textTracks, v.audioTracks, v.videoTracks]) {
            if (!list) continue;
            for (const type of ["addtrack", "removetrack", "change"]) on(list, type, () => this.mediaTracks(m, rec));
        }
        if (!audioOnly && typeof v.requestVideoFrameCallback === "function") {
            const each = (now, meta) => {
                if (m.released) return;
                m.frames++;
                m.mediaTime = meta && typeof meta.mediaTime === "number" ? meta.mediaTime : -1;
                v.requestVideoFrameCallback(each);
            };
            v.requestVideoFrameCallback(each);
        }
    }

    mediaWidth(m) {
        return m.audioOnly ? 0 : m.v.videoWidth || 0;
    }

    mediaHeight(m) {
        return m.audioOnly ? 0 : m.v.videoHeight || 0;
    }

    // Plays `src`: with CORS where it is another origin's (so that its picture can be drawn).
    mediaAttach(m, src) {
        let cors = false;
        try {
            const url = new URL(src, location.href);
            cors = (url.protocol === "http:" || url.protocol === "https:") && url.origin !== location.origin;
        } catch {}
        m.src = src;
        m.cors = cors;
        m.crossOrigin = cors;
        if (cors) m.v.crossOrigin = "anonymous";
        else m.v.removeAttribute("crossorigin");
        m.v.src = src;
        m.v.load();
        if (m.wantAudio) {
            const handle = m.wantAudio;
            m.wantAudio = 0;
            this.mediaAudioOnly(handle);
        }
    }

    mediaSource(handle, uri, headers) {
        const m = this.media.get(handle);
        if (!m) return;
        if (!headers) return this.mediaAttach(m, uri);
        // An element sends no headers of the app's: the file fetched whole with them, then played from a blob.
        const h = {};
        for (const line of headers.split("\n")) {
            const tab = line.indexOf("\t");
            if (tab > 0) h[line.substring(0, tab)] = line.substring(tab + 1);
        }
        fetch(uri, { headers: h, cache: "no-store" })
            .then(async (r) => {
                if (m.released) return;
                if (!r.ok) {
                    this.record("media", handle, "error", 100 + r.status, 1, "");
                    return;
                }
                const url = URL.createObjectURL(await r.blob());
                if (m.released) return URL.revokeObjectURL(url);
                m.urls.push(url);
                this.mediaAttach(m, url);
            })
            .catch((e) => {
                if (!m.released) this.record("media", handle, "error", 0, 0, encoded(String((e && e.message) || e)));
            });
    }

    mediaBytes(handle, bytes, mime) {
        const m = this.media.get(handle);
        if (!m) return;
        const url = URL.createObjectURL(new Blob([bytes], mime ? { type: mime } : {}));
        m.urls.push(url);
        this.mediaAttach(m, url);
    }

    mediaError(m, rec) {
        const v = m.v;
        const code = v.error ? v.error.code : 0;
        const message = (v.error && v.error.message) || "";
        // A media of another origin asked for with CORS that the server doesn't allow: once more without (it plays;
        // the browser forbids the page its picture).
        // (A server that doesn't answer at all is told as the network's failure, not tried again.)
        if (m.cors && !m.retried && (code === 2 || code === 4)) {
            m.retried = true;
            fetch(m.src, { method: "HEAD", mode: "no-cors", cache: "no-store" }).then(
                () => {
                    if (m.released) return;
                    m.cors = false;
                    this.glue.log(1, `kompoz: ${m.src} can't be read with CORS: played without, its picture can't be drawn`);
                    v.removeAttribute("crossorigin");
                    v.src = m.src;
                    v.load();
                },
                () => rec("error", code === 4 ? 4 : 2, 0, encoded(message)),
            );
            return;
        }
        if (code !== 4) return rec("error", code, 1, encoded(message));
        // (The spec folds every failure before the metadata into code 4: a refused connection, an HTTP error, an
        // unknown container. A probe of the URL tells them apart: answered, the source; not, the network. A source of
        // the page's own — a Media Source's, a blob's, a data URL — has no server: it was there, the media is what
        // failed; a HEAD request of it fails whatever it holds.)
        if (m.streamed || !this.mediaServed(m.src)) return rec("error", 4, 1, encoded(message));
        fetch(m.src, { method: "HEAD", mode: "no-cors", cache: "no-store" }).then(
            () => rec("error", 4, 1, encoded(message)),
            () => rec("error", 4, 0, encoded(message)),
        );
    }

    // (stage 18) The element's source again (it failed a codec the browser takes now), from where it was; playing
    // if it was asked to.
    mediaRetry(handle) {
        const m = this.media.get(handle);
        if (!m || !m.src) return;
        const v = m.v;
        const at = v.currentTime || 0;
        if (at > 0) v.addEventListener("loadedmetadata", () => (v.currentTime = at), { once: true });
        v.src = m.src;
        v.load();
        if (m.playing) v.play().catch(() => {});
    }

    // Whether `src` is a server's (http or https, a relative URL the page's server's).
    mediaServed(src) {
        try {
            const protocol = new URL(src, location.href).protocol;
            return protocol === "http:" || protocol === "https:";
        } catch {
            return false;
        }
    }

    // The element's tracks (a line each: `<v|a|t>:<index>`, label, language, width, height, bitrate, selected),
    // its text tracks' cues watched: the shown one's as cues, the metadata ones' as timed metadata.
    mediaTracks(m, rec) {
        if (m.streamed) return;
        const v = m.v;
        const clean = (s) => String(s || "").replace(/[\t\n\r]/g, " ");
        const lines = [];
        const text = v.textTracks;
        for (let i = 0; text && i < text.length; i++) {
            const t = text[i];
            if (!t._kzWatched) {
                t._kzWatched = true;
                t.addEventListener("cuechange", () => this.mediaCues(m, t, rec));
            }
            if (t.kind === "metadata") {
                // (always read: its cues are timed metadata, not subtitles)
                if (t.mode === "disabled") t.mode = "hidden";
                continue;
            }
            lines.push(`t:${i}\t${clean(t.label)}\t${clean(t.language)}\t0\t0\t0\t${t.mode !== "disabled" ? 1 : 0}`);
        }
        const audio = v.audioTracks;
        for (let i = 0; audio && i < audio.length; i++) {
            const t = audio[i];
            lines.push(`a:${i}\t${clean(t.label)}\t${clean(t.language)}\t0\t0\t0\t${t.enabled ? 1 : 0}`);
        }
        const video = v.videoTracks;
        for (let i = 0; video && i < video.length; i++) {
            const t = video[i];
            const [w, h] = t.selected ? [v.videoWidth, v.videoHeight] : [0, 0];
            lines.push(`v:${i}\t${clean(t.label)}\t${clean(t.language)}\t${w}\t${h}\t0\t${t.selected ? 1 : 0}`);
        }
        const tracks = lines.join("\n");
        if (m.ready && tracks !== m.tracks) {
            m.tracks = tracks;
            rec("tracks", encoded(tracks));
        }
    }

    mediaCues(m, track, rec) {
        const cues = track.activeCues ? Array.from(track.activeCues) : [];
        if (track.kind === "metadata") {
            for (const cue of cues) {
                if (m.reported.has(cue)) continue;
                m.reported.add(cue);
                // (WebKit's DataCue: an ID3 frame's key and data; a VTTCue's text)
                const value = cue.value && typeof cue.value === "object" ? cue.value : null;
                const data = value ? (typeof value.data === "string" ? value.data : value.info || "") : cue.text || "";
                const start = Math.round(cue.startTime * 1000);
                const end = Number.isFinite(cue.endTime) ? Math.round(cue.endTime * 1000) : start;
                rec("metadata", encoded(cue.type || track.inBandMetadataTrackDispatchType || track.label || ""),
                    encoded((value && value.key) || ""), encoded(cue.id || ""), encoded(String(data)), start, end - start);
            }
            return;
        }
        if (track.mode === "disabled") return;
        rec("cues", encoded(cues.map((c) => c.text || "").join("\u0001")));
    }

    mediaSelect(handle, id) {
        const m = this.media.get(handle);
        if (!m) return;
        const [kind, index] = [id.split(":")[0], Number(id.split(":")[1])];
        const v = m.v;
        if (kind === "t" && v.textTracks) {
            // (shown by the app: "hidden", its cues read, nothing drawn by the browser)
            for (let i = 0; i < v.textTracks.length; i++) {
                const t = v.textTracks[i];
                if (t.kind !== "metadata") t.mode = i === index ? "hidden" : "disabled";
            }
        } else if (kind === "a" && v.audioTracks) {
            for (let i = 0; i < v.audioTracks.length; i++) v.audioTracks[i].enabled = i === index;
        } else if (kind === "v" && v.videoTracks && v.videoTracks[index]) {
            v.videoTracks[index].selected = true;
        }
        this.mediaTracks(m, (...f) => this.record("media", handle, ...f));
    }

    mediaClear(handle, kind) {
        const m = this.media.get(handle);
        if (!m) return;
        const v = m.v;
        const rec = (...f) => this.record("media", handle, ...f);
        if (kind === 2 && v.textTracks) {
            for (let i = 0; i < v.textTracks.length; i++) {
                if (v.textTracks[i].kind !== "metadata") v.textTracks[i].mode = "disabled";
            }
            rec("cues", "");
        } else if (kind === 1 && v.audioTracks) {
            // (the default: the first, as the element starts)
            for (let i = 0; i < v.audioTracks.length; i++) v.audioTracks[i].enabled = i === 0;
        } else if (kind === 0 && v.videoTracks && v.videoTracks.length) {
            v.videoTracks[0].selected = true;
        }
        this.mediaTracks(m, rec);
    }

    mediaPlay(handle) {
        const m = this.media.get(handle);
        if (!m) return;
        m.playing = true;
        const p = m.v.play();
        // (an autoplay policy refusing it fires no event: its promise says so)
        if (p && p.catch) {
            p.catch((e) => {
                if (!m.released && m.playing && e && e.name === "NotAllowedError") {
                    m.playing = false;
                    this.record("media", handle, "paused");
                }
            });
        }
    }

    mediaPause(handle) {
        const m = this.media.get(handle);
        if (!m) return;
        m.playing = false;
        m.v.pause();
    }

    mediaSeek(handle, ms, fast) {
        const m = this.media.get(handle);
        if (!m) return;
        m.ownSeeks++;
        m.mediaTime = -1; // (the frame shown is told again once one of the new place is)
        if (fast && typeof m.v.fastSeek === "function") m.v.fastSeek(ms / 1000);
        else m.v.currentTime = ms / 1000;
    }

    mediaSet(handle, what, value) {
        const m = this.media.get(handle);
        if (!m) return;
        const v = m.v;
        if (what === 0) v.volume = Math.min(1, Math.max(0, value));
        else if (what === 1) {
            m.rate = value;
            v.defaultPlaybackRate = value;
            v.playbackRate = m.fast ? value * MEDIA_SILENCE_RATE : value;
        } else if (what === 2) v.loop = !!value;
        // (the stream player's own move, not the app's seek: a live stream started at its edge, a gap at the start
        // stepped over; no `seeked` told for it)
        else if (what === 5) v.currentTime = value / 1000;
        else if (what === 4) {
            m.skip = !!value;
            this.mediaAudio(m);
        }
        else if (what === 3) {
            v.preservesPitch = !!value;
            if ("mozPreservesPitch" in v) v.mozPreservesPitch = !!value;
            if ("webkitPreservesPitch" in v) v.webkitPreservesPitch = !!value;
        }
    }

    // ---- KompozR's own sound (stage 18) ----
    //
    // The sound KompozR's own engine decodes (a media whose sound the browser doesn't play): an AudioContext per
    // stream, at the stream's rate where the browser allows it, the module's samples (interleaved floats) scheduled on
    // it as buffers one after another, a few hundred milliseconds ahead, at each turn of the platform's loop. Pausing
    // suspends the context (its time stands still, what is scheduled stays); a seek stops what is scheduled.
    //
    // A hidden page runs no animation frames and its timers are slowed: while one of these sounds plays there, the
    // turns come from a worker's timer (a worker's aren't slowed; its messages reach the page as they come), and the
    // sound is scheduled further ahead (soundTarget), so a late turn doesn't leave a gap.

    soundOpen(rate, channels) {
        const Ctx = window.AudioContext || window.webkitAudioContext;
        if (!Ctx) return 0;
        let ctx;
        try {
            ctx = new Ctx({ sampleRate: rate });
        } catch (e) {
            try {
                ctx = new Ctx();
            } catch (e2) {
                this.glue.log(1, `kompoz: no AudioContext (${e2 && e2.message}): no sound`);
                return 0;
            }
        }
        const id = (this.nextSound = (this.nextSound || 0) + 1);
        const s = {
            ctx,
            rate,
            channels,
            next: 0,
            sources: new Set(),
            running: false,
        };
        (this.sounds || (this.sounds = new Map())).set(id, s);
        // (stage 18) A context the browser stops while it plays (suspended, interrupted, closed: not KompozR's pause)
        // told, with what it holds: what tells a sound the browser stopped from a page that stopped.
        ctx.addEventListener("statechange", () => {
            if (!s.running || ctx.state === "running" || !this.sounds.has(id)) return;
            this.glue.log(
                1,
                `kompoz: media: KompozR's sound ${id}: the browser's context ${ctx.state} as it plays (its time ` +
                    `${ctx.currentTime.toFixed(3)} s, ${Math.max(0, s.next - ctx.currentTime).toFixed(3)} s ` +
                    `scheduled ahead, ${s.sources.size} buffers, the page ${document.visibilityState})`,
            );
        });
        return id;
    }

    // How far ahead the sound is to be scheduled (seconds): further while the page is hidden.
    soundTarget() {
        return document.visibilityState === "visible" ? 0.3 : 1.5;
    }

    // The turns of a hidden page playing KompozR's sound: a worker's timer, or (where the page may make no worker) a
    // timer of its own, slowed as the browser slows it.
    soundTicker() {
        const want =
            document.visibilityState !== "visible" &&
            !!this.sounds &&
            [...this.sounds.values()].some((s) => s.running);
        if (want === !!this.soundTick) return;
        if (!want) {
            this.soundTick.stop();
            this.soundTick = null;
            return;
        }
        const turn = () => this.call("kompoz_web_turn", 0, performance.now());
        try {
            const code = "setInterval(() => postMessage(0), 100);";
            const url = URL.createObjectURL(new Blob([code], { type: "text/javascript" }));
            const worker = new Worker(url);
            URL.revokeObjectURL(url);
            worker.onmessage = turn;
            this.soundTick = { stop: () => worker.terminate() };
        } catch (e) {
            const timer = setInterval(turn, 100);
            this.soundTick = { stop: () => clearInterval(timer) };
        }
    }

    // `frames` frames of interleaved floats at `pointer`, played after what is scheduled.
    soundQueue(id, pointer, frames) {
        const s = this.sounds && this.sounds.get(id);
        if (!s || frames <= 0) return;
        const view = this.glue.view(pointer, frames * s.channels * 4);
        const samples = new Float32Array(view.buffer, view.byteOffset, frames * s.channels);
        const buffer = s.ctx.createBuffer(s.channels, frames, s.rate);
        for (let c = 0; c < s.channels; c++) {
            const out = buffer.getChannelData(c);
            for (let i = 0, j = c; i < frames; i++, j += s.channels) out[i] = samples[j];
        }
        const source = s.ctx.createBufferSource();
        source.buffer = buffer;
        source.connect(s.ctx.destination);
        // (after what is scheduled; after a gap (an underrun, the start), a little ahead of now)
        const at = Math.max(s.next, s.ctx.currentTime + 0.01);
        source.start(at);
        s.next = at + frames / s.rate;
        s.sources.add(source);
        source.onended = () => s.sources.delete(source);
    }

    // The seconds scheduled and not yet played; -1 while the context doesn't run (not yet allowed to by the page's
    // user, or suspended).
    soundAhead(id) {
        const s = this.sounds && this.sounds.get(id);
        if (!s) return -1;
        if (s.ctx.state !== "running") return -1;
        return Math.max(0, s.next - s.ctx.currentTime);
    }

    // The context's time (seconds); -1 while it doesn't run. A playing sound's context still suspended — made before
    // the page's user allowed sound, or by a browser whose output didn't start — is asked to resume again (one ask
    // at a time: a browser with no output may never answer), so the sound is heard once it may be.
    soundTime(id) {
        const s = this.sounds && this.sounds.get(id);
        if (!s) return -1;
        if (s.ctx.state === "running") return s.ctx.currentTime;
        if (s.running && s.ctx.state === "suspended" && !s.resuming) {
            s.resuming = true;
            s.ctx
                .resume()
                .catch(() => {})
                .finally(() => (s.resuming = false));
        }
        return -1;
    }

    soundRun(id, running) {
        const s = this.sounds && this.sounds.get(id);
        if (!s) return;
        s.running = !!running;
        if (running) s.ctx.resume().catch(() => {});
        else s.ctx.suspend().catch(() => {});
        this.soundTicker();
    }

    soundFlush(id) {
        const s = this.sounds && this.sounds.get(id);
        if (!s) return;
        for (const source of s.sources) {
            try {
                source.stop();
            } catch (e) {}
        }
        s.sources.clear();
        s.next = 0;
    }

    // The context's own latency and the output's (seconds).
    soundLatency(id) {
        const s = this.sounds && this.sounds.get(id);
        return s ? (s.ctx.baseLatency || 0) + (s.ctx.outputLatency || 0) : 0;
    }

    soundClose(id) {
        const s = this.sounds && this.sounds.get(id);
        if (!s) return;
        this.soundFlush(id);
        s.ctx.close().catch(() => {});
        this.sounds.delete(id);
        this.soundTicker();
    }

    // ---- The audio effects and silences (Nucleus's WebAudioGraph) ----
    //
    // The element's sound through a WebAudio graph: its source, the equalizer's peaking filters, the loudness gain,
    // an analyser (the output level) before the speakers; and an analyser of the source itself (the silences). Made
    // once the media is ready, when an effect or the skipping is first asked for: routing an element through WebAudio
    // silences a media of another origin that the server doesn't allow with CORS (the page may not read it), so such
    // a media gets no graph — no effects, no level, no skipping — and keeps its sound.

    // The loudness (dB) and the bands ("hz,dB" each, ';' between) asked for.
    mediaEffects(handle, gainDb, bands) {
        const m = this.media.get(handle);
        if (!m) return;
        m.fx = { gainDb, bands };
        this.mediaAudio(m);
    }

    // Makes the graph if it is wanted and may be, then sets its effects and the skipping.
    mediaAudio(m) {
        const flat = !m.fx || (m.fx.gainDb === 0 && !m.fx.bands);
        if (!m.graph && ((flat && !m.skip) || !m.ready || (m.crossOrigin && !m.cors))) return;
        const g = m.graph || (m.graph = this.mediaGraph(m));
        if (!g) return;
        const fx = m.fx || { gainDb: 0, bands: "" };
        g.source.disconnect();
        for (const f of g.filters) f.disconnect();
        g.filters = [];
        g.source.connect(g.input);
        let node = g.source;
        for (const band of fx.bands.split(";")) {
            if (!band) continue;
            const [hz, db] = band.split(",").map(Number);
            if (!(hz > 0) || hz >= g.ctx.sampleRate / 2 || db === 0) continue;
            const f = g.ctx.createBiquadFilter();
            f.type = "peaking";
            f.frequency.value = hz;
            f.Q.value = 1.41; // about an octave (the native engines' own)
            f.gain.value = db;
            node.connect(f);
            node = f;
            g.filters.push(f);
        }
        node.connect(g.gain);
        g.gain.gain.value = Math.pow(10, fx.gainDb / 20);
        if (m.skip && !m.skipTimer) m.skipTimer = setInterval(() => this.mediaSilence(m), 20);
        if (!m.skip && m.skipTimer) {
            clearInterval(m.skipTimer);
            m.skipTimer = 0;
            this.mediaFast(m, false);
        }
    }

    mediaGraph(m) {
        const Ctx = window.AudioContext || window.webkitAudioContext;
        if (!Ctx) return null;
        try {
            const ctx = new Ctx();
            const g = {
                ctx,
                source: ctx.createMediaElementSource(m.v),
                filters: [],
                gain: ctx.createGain(),
                output: ctx.createAnalyser(),
                input: ctx.createAnalyser(),
                silentSince: -1,
            };
            g.output.fftSize = 2048;
            g.input.fftSize = 512;
            g.gain.connect(g.output);
            g.output.connect(ctx.destination);
            // (made outside a user's gesture, the context starts suspended: playing resumes it)
            const resume = () => {
                if (ctx.state !== "running") ctx.resume().catch(() => {});
            };
            m.v.addEventListener("play", resume);
            m.listeners.push([m.v, "play", resume]);
            if (!m.v.paused) resume();
            return g;
        } catch (e) {
            this.glue.log(1, `kompoz: no WebAudio graph for the media (${e && e.message}): no audio effects`);
            return null;
        }
    }

    // The RMS level of the graph's output now, in dBFS (-100 for silence); NaN without a graph.
    mediaLevel(handle) {
        const m = this.media.get(handle);
        const g = m && m.graph;
        if (!g || g.ctx.state !== "running") return NaN;
        const data = new Float32Array(g.output.fftSize);
        g.output.getFloatTimeDomainData(data);
        let sum = 0;
        for (let i = 0; i < data.length; i++) sum += data[i] * data[i];
        const rms = Math.sqrt(sum / data.length);
        return rms > 0 ? Math.max(-100, 20 * Math.log10(rms)) : -100;
    }

    // Skipping silences: the element can't look ahead, so a silence is played fast instead of jumped over — once
    // the source has been silent (no sample reaching ExoPlayer's threshold, about -30 dBFS) for 100 ms, at
    // MEDIA_SILENCE_RATE times the rate asked (ExoPlayer keeps a fifth of a silence; above 4× browsers mute), back
    // to the rate asked at the first sound.
    mediaSilence(m) {
        const g = m.graph;
        if (!g || m.released) return;
        if (m.v.paused || g.ctx.state !== "running") {
            g.silentSince = -1;
            return this.mediaFast(m, false);
        }
        const data = new Float32Array(g.input.fftSize);
        g.input.getFloatTimeDomainData(data);
        let peak = 0;
        for (let i = 0; i < data.length; i++) peak = Math.max(peak, Math.abs(data[i]));
        const now = performance.now();
        if (peak >= 1024 / 32767) {
            g.silentSince = -1;
            return this.mediaFast(m, false);
        }
        if (g.silentSince < 0) g.silentSince = now;
        if (now - g.silentSince >= 100) this.mediaFast(m, true);
    }

    mediaFast(m, fast) {
        if (m.fast === fast) return;
        m.fast = fast;
        m.v.playbackRate = fast ? m.rate * MEDIA_SILENCE_RATE : m.rate;
    }

    // Whether the element may show another frame since it was last asked: its size packed (w << 16 | h), or 0.
    // ---- Adaptive streams over Media Source Extensions: KompozR's own HLS, DASH and Smooth Streaming player
    // (kompoz-platform's web/media_stream.rs) decides; this opens, feeds and asks the MediaSource it says ------------

    mseOpen(id, handle) {
        const m = this.media.get(handle);
        const done = (ok) => {
            this.mediaJobs.set(id, new Uint8Array([ok ? 1 : 0]));
            this.record("media", id, "done");
        };
        if (!m || typeof MediaSource === "undefined") return done(false);
        const ms = new MediaSource();
        m.streamed = true;
        m.ms = ms;
        m.sbs = [];
        ms.addEventListener("sourceopen", () => done(!m.released), { once: true });
        const url = URL.createObjectURL(ms);
        m.urls.push(url);
        m.src = url;
        m.cors = false;
        m.v.removeAttribute("crossorigin");
        m.v.src = url;
    }

    mseAdd(handle, mime) {
        const m = this.media.get(handle);
        if (!m || !m.ms || m.ms.readyState !== "open") return -1;
        try {
            const sb = m.ms.addSourceBuffer(mime);
            m.sbs.push(sb);
            return m.sbs.length - 1;
        } catch (e) {
            this.glue.log(1, `kompoz: the browser takes no ${mime}: ${(e && e.message) || e}`);
            return -1;
        }
    }

    mseChange(handle, index, mime) {
        const m = this.media.get(handle);
        const sb = m && m.sbs && m.sbs[index];
        if (sb && typeof sb.changeType === "function") {
            try {
                sb.changeType(mime);
            } catch {}
        }
    }

    // An update of a buffer (append, remove), its job done with one byte: 0 done, 1 full (quota), 2 failed.
    mseUpdate(id, handle, index, start) {
        const m = this.media.get(handle);
        const sb = m && m.sbs && m.sbs[index];
        const done = (code) => {
            this.mediaJobs.set(id, new Uint8Array([code]));
            this.record("media", id, "done");
        };
        // (an element that failed — a browser with no sound output fails a stream's sound — updates nothing: its update
        // failed at once, or as it fails, not waited for)
        if (!sb || m.released || m.v.error) return done(2);
        let over = false;
        const finish = (code) => {
            if (over) return;
            over = true;
            sb.removeEventListener("updateend", ok);
            sb.removeEventListener("error", bad);
            m.v.removeEventListener("error", bad);
            done(code);
        };
        const ok = () => finish(0);
        const bad = () => finish(2);
        sb.addEventListener("updateend", ok);
        sb.addEventListener("error", bad);
        m.v.addEventListener("error", bad);
        try {
            start(sb);
        } catch (e) {
            finish(e && e.name === "QuotaExceededError" ? 1 : 2);
        }
    }

    mseBuffered(handle, index) {
        const m = this.media.get(handle);
        const sb = m && m.sbs && m.sbs[index];
        if (!sb) return this.glue.hold("");
        const out = [];
        try {
            const b = sb.buffered;
            for (let i = 0; i < b.length; i++) out.push(`${b.start(i) * 1000} ${b.end(i) * 1000}`);
        } catch {}
        return this.glue.hold(out.join(";"));
    }

    mseDuration(handle, ms) {
        const m = this.media.get(handle);
        if (!m || !m.ms || m.ms.readyState !== "open" || m.sbs.some((b) => b.updating)) return;
        try {
            m.ms.duration = ms < 0 ? Infinity : ms / 1000;
        } catch {}
    }

    mseLive(handle, start, end) {
        const m = this.media.get(handle);
        if (!m || !m.ms || m.ms.readyState !== "open" || typeof m.ms.setLiveSeekableRange !== "function") return;
        try {
            m.ms.setLiveSeekableRange(start / 1000, end / 1000);
        } catch {}
    }

    mseEnd(handle) {
        const m = this.media.get(handle);
        if (!m || !m.ms || m.ms.readyState !== "open" || m.sbs.some((b) => b.updating)) return;
        try {
            m.ms.endOfStream();
        } catch {}
    }

    // A stream's manifest or segment: the network's (its headers, a byte range), or a stored download's (Cache
    // Storage, its key). Its job: status, ms taken, the URL answered and the body (null: nothing answered).
    streamFetch(id, url, headers, from, to, cached) {
        const started = performance.now();
        const done = (status, answered, body) => {
            if (status === null) {
                this.mediaJobs.set(id, null);
            } else {
                const u = new TextEncoder().encode(answered);
                const out = new Uint8Array(8 + u.length + body.length);
                const view = new DataView(out.buffer);
                view.setUint16(0, status, true);
                view.setUint32(2, Math.round(performance.now() - started), true);
                view.setUint16(6, u.length, true);
                out.set(u, 8);
                out.set(body, 8 + u.length);
                this.mediaJobs.set(id, out);
            }
            this.record("media", id, "done");
        };
        const range = (b) => (from >= 0 ? b.subarray(from, to >= 0 ? to + 1 : b.length) : b);
        if (cached) {
            caches
                .open("kompoz-media-downloads")
                .then((c) => c.match(url))
                .then(async (r) => (r ? done(from >= 0 ? 206 : 200, url, range(new Uint8Array(await r.arrayBuffer()))) : done(404, url, new Uint8Array(0))))
                .catch(() => done(null));
            return;
        }
        const h = {};
        for (const line of headers.split("\n")) {
            const tab = line.indexOf("\t");
            if (tab > 0) h[line.substring(0, tab)] = line.substring(tab + 1);
        }
        if (from >= 0) h.Range = `bytes=${from}-${to >= 0 ? to : ""}`;
        fetch(url, { headers: h, cache: "no-store" })
            .then(async (r) => done(r.status, r.url || url, new Uint8Array(await r.arrayBuffer())))
            .catch(() => done(null));
    }

    // (stage 17 V9) A media file's first and last MiB (what its container says of its colours: a camera's log, Dolby
    // Vision's record; probe_media's first look): its length (8 bytes), the head's length (4), flags (4: 1 the server
    // gives ranges, 2 the length is the file's, not only what was read), the head, the tail. A server that ignores the
    // range gives its first MiB only (the rest of the body not read), one of another origin that doesn't expose
    // Content-Range no tail.
    mediaProbe(id, url, headerText) {
        const N = 1 << 20;
        const h = {};
        for (const line of headerText.split("\n")) {
            const tab = line.indexOf("\t");
            if (tab > 0) h[line.substring(0, tab)] = line.substring(tab + 1);
        }
        const part = async (range) => {
            const r = await fetch(url, { headers: { ...h, Range: range } });
            if (!r.ok || !r.body) return null;
            const ranged = r.status === 206;
            const total = ranged
                ? Number((r.headers.get("Content-Range") || "").split("/")[1])
                : Number(r.headers.get("Content-Length"));
            const reader = r.body.getReader();
            const chunks = [];
            let n = 0;
            while (n < N) {
                const { done, value } = await reader.read();
                if (done) break;
                chunks.push(value);
                n += value.length;
            }
            reader.cancel().catch(() => {});
            const bytes = new Uint8Array(Math.min(n, N));
            let at = 0;
            for (const c of chunks) {
                const take = Math.min(c.length, bytes.length - at);
                bytes.set(c.subarray(0, take), at);
                at += take;
            }
            const told = Number.isFinite(total) && total > 0;
            return { bytes, ranged, told, total: told ? total : n };
        };
        (async () => {
            const head = await part(`bytes=0-${N - 1}`);
            if (!head) return null;
            let tail = new Uint8Array(0);
            if (head.ranged && head.told && head.total > N) {
                // (not `bytes=-N`: another origin's server would be asked first whether it may be; with its end, as
                // KompozR's reads ask — a browser's element asks open ranges)
                const t = await part(`bytes=${head.total - N}-${head.total - 1}`);
                if (t && t.ranged) tail = t.bytes;
            }
            const out = new Uint8Array(16 + head.bytes.length + tail.length);
            const view = new DataView(out.buffer);
            view.setUint32(0, head.total % 4294967296, true);
            view.setUint32(4, Math.floor(head.total / 4294967296), true);
            view.setUint32(8, head.bytes.length, true);
            view.setUint32(12, (head.ranged ? 1 : 0) | (head.told ? 2 : 0), true);
            out.set(head.bytes, 16);
            out.set(tail, 16 + head.bytes.length);
            return out;
        })()
            .catch(() => null)
            .then((out) => {
                this.mediaJobs.set(id, out);
                this.record("media", id, "done");
            });
    }

    // A stored download's file played from Cache Storage.
    mediaCached(handle, key, mime) {
        const m = this.media.get(handle);
        if (!m) return;
        caches
            .open("kompoz-media-downloads")
            .then((c) => c.match(key))
            .then((r) => (r ? r.blob() : null))
            .then((b) => {
                if (m.released) return;
                if (!b) return this.record("media", handle, "error", 100 + 404, 1, "");
                const url = URL.createObjectURL(b.type ? b : new Blob([b], { type: mime }));
                m.urls.push(url);
                this.mediaAttach(m, url);
            })
            .catch(() => this.record("media", handle, "error", 0, 0, ""));
    }

    // (stage 18) A stored download's file read from Cache Storage: its first and last MiB as mediaProbe answers (the
    // length told, its ranges "given"), or (`whole`) all of it. A `done` record of `id`.
    mediaCachedRead(id, key, whole) {
        const N = 1 << 20;
        caches
            .open("kompoz-media-downloads")
            .then((c) => c.match(key))
            .then((r) => (r ? r.blob() : null))
            .then(async (b) => {
                if (!b) return null;
                if (whole) return new Uint8Array(await b.arrayBuffer());
                const head = new Uint8Array(await b.slice(0, N).arrayBuffer());
                const tail = b.size > N ? new Uint8Array(await b.slice(Math.max(N, b.size - N)).arrayBuffer()) : new Uint8Array(0);
                const out = new Uint8Array(16 + head.length + tail.length);
                const view = new DataView(out.buffer);
                view.setUint32(0, b.size % 4294967296, true);
                view.setUint32(4, Math.floor(b.size / 4294967296), true);
                view.setUint32(8, head.length, true);
                view.setUint32(12, 3, true);
                out.set(head, 16);
                out.set(tail, 16 + head.length);
                return out;
            })
            .catch(() => null)
            .then((out) => {
                this.mediaJobs.set(id, out);
                this.record("media", id, "done");
            });
    }

    storeJob(id, promise) {
        promise
            .then((ok) => this.mediaJobs.set(id, new Uint8Array([ok ? 1 : 0])))
            .catch(() => this.mediaJobs.set(id, new Uint8Array([0])))
            .then(() => this.record("media", id, "done"));
    }

    mediaFrame(handle) {
        const m = this.media.get(handle);
        if (!m || m.audioOnly || m.layer) return 0;
        const v = m.v;
        if (v.readyState < 2 || !v.videoWidth || !v.videoHeight) return 0;
        const fresh = m.dirty > 0 || m.frames !== m.seenFrames || v.currentTime !== m.lastTime;
        if (m.dirty > 0) m.dirty--;
        m.seenFrames = m.frames;
        m.lastTime = v.currentTime;
        return fresh ? ((Math.min(v.videoWidth, 0xffff) << 16) | Math.min(v.videoHeight, 0xffff)) >>> 0 : 0;
    }

    // (stage 17 V7) The element's video transfer, as WebCodecs' VideoFrame of it says (0 SDR, 2 PQ, 3 HLG), read
    // once it has a frame (and again after it was told a new source: `dirty`).
    mediaColor(handle) {
        const m = this.media.get(handle);
        if (!m || m.audioOnly) return 0;
        const v = m.v;
        if (v.readyState < 2 || typeof VideoFrame !== "function") return 0;
        if (m.transfer === undefined || m.transferFor !== v.currentSrc) {
            let transfer = 0;
            try {
                const frame = new VideoFrame(v);
                const t = frame.colorSpace?.transfer;
                transfer = t === "pq" ? 2 : t === "hlg" ? 3 : 0;
                frame.close();
            } catch (_) {
                transfer = 0;
            }
            m.transfer = transfer;
            m.transferFor = v.currentSrc;
        }
        return m.transfer;
    }

    // 0: frames shown and dropped, ms buffered ahead; 1: the seekable range (ms), empty for none.
    mediaInfo(handle, what) {
        const m = this.media.get(handle);
        if (!m) return this.glue.hold("");
        const v = m.v;
        if (what === 1) {
            const s = v.seekable;
            if (!s || !s.length) return this.glue.hold("");
            return this.glue.hold(`${s.start(0) * 1000} ${s.end(s.length - 1) * 1000}`);
        }
        const q = !m.audioOnly && v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality() : null;
        let ahead = 0;
        const t = v.currentTime;
        const b = v.buffered;
        for (let i = 0; b && i < b.length; i++) {
            if (b.start(i) <= t + 0.001 && t <= b.end(i)) ahead = b.end(i) - t;
        }
        return this.glue.hold(`${q ? q.totalVideoFrames : 0} ${q ? q.droppedVideoFrames : 0} ${ahead * 1000}`);
    }

    mediaDrop(handle) {
        const m = this.media.get(handle);
        if (!m) return;
        m.released = true;
        this.media.delete(handle);
        if (m.skipTimer) clearInterval(m.skipTimer);
        if (m.graph) m.graph.ctx.close().catch(() => {});
        for (const [target, type, f] of m.listeners) target.removeEventListener(type, f);
        m.listeners = [];
        m.v.pause();
        // (stage 19: out of the browser's picture-in-picture window, out of the page where it was put for it)
        if (document.pictureInPictureElement === m.v) document.exitPictureInPicture().catch(() => {});
        if (m.pipPlaced) m.v.remove();
        // (detaching the source is what makes the browser drop the connection and the decoder)
        m.v.removeAttribute("src");
        m.v.load();
        for (const url of m.urls) URL.revokeObjectURL(url);
        this.glue.release(handle);
    }

    // (stage 18) The element stops reading its source (KompozR's decoders show the picture and the media has no
    // sound to play): the browser drops the connection and its decoder; the element stays the session's (its handle
    // the records' key) and tells nothing more.
    mediaDetach(handle) {
        const m = this.media.get(handle);
        if (!m) return;
        m.ready = false;
        m.detached = true;
        m.v.pause();
        m.v.removeAttribute("src");
        m.v.load();
    }

    // (stage 18) The session's sound alone: its <video> replaced by an <audio> of the same source, where it was, as
    // fast and loud, playing if it did — KompozR shows the picture (a PREFER mode's), and an audio element decodes no
    // video. The handle stays the session's (its records' key). Not for a stream (its MediaSource is the element's).
    mediaAudioOnly(handle) {
        const m = this.media.get(handle);
        if (!m || m.audioOnly || m.detached || m.released || m.streamed) return;
        // (a source still on its way — fetched with the app's headers —: swapped once it is there)
        if (!m.src) {
            m.wantAudio = handle;
            return;
        }
        const old = m.v;
        const a = document.createElement("audio");
        for (const [target, type, f] of m.listeners) target.removeEventListener(type, f);
        m.listeners = [];
        if (m.graph) {
            m.graph.ctx.close().catch(() => {});
            m.graph = null;
        }
        a.controls = false;
        a.autoplay = false;
        a.preload = "auto";
        a.loop = old.loop;
        a.volume = old.volume;
        a.muted = old.muted;
        a.defaultPlaybackRate = old.defaultPlaybackRate;
        a.playbackRate = old.playbackRate;
        if ("preservesPitch" in old) a.preservesPitch = old.preservesPitch;
        if (m.cors) a.crossOrigin = "anonymous";
        const at = old.currentTime;
        const playing = m.playing;
        old.pause();
        old.removeAttribute("src");
        old.load();
        m.v = a;
        m.audioOnly = true;
        m.swapTime = at;
        this.glue.objects[handle] = a;
        this.mediaListen(m, handle);
        const resume = () => {
            m.swapSeek = at > 0;
            if (at > 0) a.currentTime = at;
            m.swapTime = undefined;
            if (m.playing) a.play().catch(() => {});
            this.mediaAudio(m);
        };
        a.addEventListener("loadedmetadata", resume, { once: true });
        a.src = m.src;
        a.load();
        if (playing) a.play().catch(() => {});
        this.glue.log(0, "kompoz: media: the element plays the sound alone (an <audio>): KompozR shows the picture");
    }

    // (stage 18) `url`'s body fetched whole with `headers` (`name\tvalue` lines): the file KompozR's decoders read
    // where the browser doesn't decode its video. A `media` record `done` with `id` once it is there.
    mediaFetchWith(id, url, headers) {
        const h = {};
        for (const line of headers ? headers.split("\n") : []) {
            const tab = line.indexOf("\t");
            if (tab > 0) h[line.substring(0, tab)] = line.substring(tab + 1);
        }
        fetch(url, headers ? { headers: h } : {})
            .then((r) => (r.ok ? r.arrayBuffer() : null))
            .catch(() => null)
            .then((b) => {
                this.mediaJobs.set(id, b ? new Uint8Array(b) : null);
                this.record("media", id, "done");
            });
    }

    // (stage 18) Whether WebCodecs' VideoDecoder decodes `codec` (`vp09.00.10.08`, `av01.0.04M.08`, `vp8`) at
    // `w` × `h`: a `done` record of `id`, its bytes [1] or none.
    codecsSupported(id, codec, w, h) {
        const done = (yes) => {
            this.mediaJobs.set(id, yes ? new Uint8Array([1]) : null);
            this.record("media", id, "done");
        };
        if (typeof VideoDecoder !== "function" || typeof EncodedVideoChunk !== "function") return done(false);
        VideoDecoder.isConfigSupported({ codec, codedWidth: w, codedHeight: h })
            .then((s) => done(!!(s && s.supported)), () => done(false));
    }

    // (stage 18) A WebCodecs decoder of `codec` for a session whose picture KompozR shows: its handle (0 if none
    // could be made). Rust feeds it the demuxer's coded frames (codecsDecode), and asks at each turn for the frame
    // due at the clock's time (codecsShow); the frame shown is the object of its own handle (`picture`, the
    // VideoBuffer::Web source the renderer copies with copyExternalImageToTexture, as an element's).
    codecsNew(codec, w, h) {
        if (typeof VideoDecoder !== "function") return 0;
        const r = {
            config: { codec, codedWidth: w, codedHeight: h, optimizeForLatency: true },
            frames: [],
            before: null,
            shown: null,
            target: null,
            flushed: false,
            failed: "",
            decoded: 0,
            dropped: 0,
            picture: 0,
            closed: false,
        };
        r.decoder = new VideoDecoder({
            output: (frame) => {
                if (r.closed) return frame.close();
                r.decoded++;
                // (after a seek: those before its target kept back, the last of them shown if none comes after)
                if (r.target !== null && frame.timestamp < r.target) {
                    if (r.before) r.before.close();
                    r.before = frame;
                    return;
                }
                let i = r.frames.length;
                while (i > 0 && r.frames[i - 1].timestamp > frame.timestamp) i--;
                r.frames.splice(i, 0, frame);
                this.schedule();
            },
            error: (e) => {
                r.failed = String((e && e.message) || e) || "error";
                this.glue.log(1, `kompoz: WebCodecs' decoder of ${codec} failed: ${r.failed}`);
                this.schedule();
            },
        });
        r.decoder.configure(r.config);
        // (a placeholder until a frame is shown: the renderer copies nothing of it)
        r.picture = this.glue.add({ kompozNoFrame: true });
        const handle = this.glue.add(r);
        return handle;
    }

    codecsDecode(handle, key, us, bytes) {
        const r = this.glue.get(handle);
        if (!r || r.closed || r.failed || r.decoder.state !== "configured") return;
        r.decoder.decode(new EncodedVideoChunk({ type: key ? "key" : "delta", timestamp: us, data: bytes }));
    }

    // The stream's end: what the decoder holds handed out.
    codecsFlush(handle) {
        const r = this.glue.get(handle);
        if (!r || r.closed || r.failed || r.decoder.state !== "configured") return;
        const decoder = r.decoder;
        decoder.flush().then(
            () => {
                if (r.decoder === decoder) r.flushed = true;
                this.schedule();
            },
            () => {},
        );
    }

    // A seek: what the decoder holds and the frames waiting forgotten; frames before `target` µs kept back (NaN:
    // a seek to the key frame, its first frame shown).
    codecsReset(handle, target) {
        const r = this.glue.get(handle);
        if (!r || r.closed) return;
        for (const f of r.frames) f.close();
        r.frames = [];
        if (r.before) r.before.close();
        r.before = null;
        r.flushed = false;
        r.target = Number.isFinite(target) ? target : null;
        if (r.failed) return;
        // (a decoder's flush under way is aborted by its reset: a new decoder's promise is the one waited for)
        r.decoder.reset();
        r.decoder.configure(r.config);
    }

    // How many frames are on their way or wait (the decoder's queue and the frames decoded, not shown yet).
    codecsQueued(handle) {
        const r = this.glue.get(handle);
        if (!r || r.closed) return 0;
        return (r.decoder.state === "configured" ? r.decoder.decodeQueueSize : 0) + r.frames.length;
    }

    // The frame due at `now` µs shown (`seeking`: the first one after the seek's target at once, whatever the time):
    // its time; -1 none now; -2 the stream's every frame shown; -3 the decoder failed.
    codecsShow(handle, now, seeking) {
        const r = this.glue.get(handle);
        if (!r || r.closed) return -1;
        if (r.failed) return -3;
        let due = null;
        if (seeking) {
            due = r.frames.shift() || null;
            // (a target between two frames: the frame on screen then, the one before it)
            if (due && r.before && r.target !== null && due.timestamp > r.target) {
                r.frames.unshift(due);
                due = r.before;
                r.before = null;
            }
            if (!due && r.flushed) {
                due = r.before;
                r.before = null;
                if (!due) return -2;
            }
            if (!due) return -1;
            if (r.before) r.before.close();
            r.before = null;
            r.target = null;
        } else {
            while (r.frames.length && r.frames[0].timestamp <= now) {
                if (due) {
                    due.close();
                    r.dropped++;
                }
                due = r.frames.shift();
            }
            if (!due) return r.flushed && !r.frames.length && r.decoder.decodeQueueSize === 0 ? -2 : -1;
        }
        const before = r.shown;
        r.shown = due;
        this.glue.objects[r.picture] = due;
        if (before) before.close();
        return due.timestamp;
    }

    // What a decoder knows: its shown frame's handle, width and height as shown, frames decoded and dropped.
    codecsInfo(handle) {
        const r = this.glue.get(handle);
        if (!r) return "";
        const f = r.shown;
        return `${r.picture} ${f ? f.displayWidth : 0} ${f ? f.displayHeight : 0} ${r.decoded} ${r.dropped}`;
    }

    codecsDrop(handle) {
        const r = this.glue.get(handle);
        if (!r) return;
        r.closed = true;
        for (const f of r.frames) f.close();
        r.frames = [];
        if (r.before) r.before.close();
        if (r.shown) r.shown.close();
        r.before = r.shown = null;
        try {
            if (r.decoder.state !== "closed") r.decoder.close();
        } catch {}
        this.glue.release(r.picture);
        this.glue.release(handle);
    }

    // ---- (stage 18) KompozR's decoding worker (decoder-worker.js, web/decoder_worker.rs) --------------------------
    //
    // A picture KompozR shows is decoded off the page's thread where the page can start a worker: the app's module,
    // compiled once, instantiated again in it — or, where the page is cross-origin isolated, the threaded decoding
    // module (kompoz-web-decoder's, shared memory), whose decoders run on several threads (Workers it starts). A session's `remote` here holds the frames it sent (a VideoFrame, or a
    // frame's planes and their description), shown as the module asks at each turn (remoteShow), the worker told what
    // was shown (`ack`) so that it decodes a few more. Each seek has a number; frames of an older one are let go of.

    // The worker (made the first time; null where the page can't have one: no Worker, no compiled module kept).
    decoderWorker() {
        if (this.dw !== undefined) return this.dw;
        this.dw = null;
        if (typeof Worker !== "function" || !this.glue.module) return null;
        try {
            const w = new Worker(new URL("decoder-worker.js", import.meta.url), { type: "module", name: "kompoz-decoder" });
            const dw = { w, remotes: new Map(), thumbs: new Map(), next: 1, broken: "" };
            w.onmessage = (e) => this.remoteMessage(dw, e.data);
            w.onerror = (e) => this.remoteBroken(dw, (e && e.message) || "the worker failed");
            // (a cross-origin isolated page's worker decodes on threads: the threaded module beside this script —
            // `cargo xtask web build --threads`' decoder-threads.wasm —, where it is; else the app's module, on one)
            const threads = self.crossOriginIsolated ? new URL("decoder-threads.wasm", import.meta.url).href : null;
            w.postMessage({ init: true, module: this.glue.module, threads, cores: navigator.hardwareConcurrency || 1 });
            this.dw = dw;
        } catch (e) {
            this.glue.log(1, `kompoz: media: no decoding worker: ${(e && e.message) || e}`);
        }
        return this.dw;
    }

    // The worker can't decode: each of its sessions failed (KompozR then decodes on the page's thread).
    remoteBroken(dw, why) {
        if (dw.broken) return;
        dw.broken = why || "broken";
        this.glue.log(1, `kompoz: media: the decoding worker: ${dw.broken}`);
        for (const r of dw.remotes.values()) {
            if (!r.path) r.path = "none";
            r.failed = r.failed || dw.broken;
        }
        for (const [id] of dw.thumbs) this.remoteThumbDone(dw, id, null);
        this.schedule();
    }

    remoteMessage(dw, m) {
        if (m.log) return this.glue.log(m.level ?? 1, m.log);
        if (m.broken) return this.remoteBroken(dw, m.broken);
        if (m.ready) return;
        if (m.thumb) return this.remoteThumbDone(dw, m.req, m.bytes);
        const r = dw.remotes.get(m.id);
        if (!r) {
            if (m.frame) m.frame.close();
            return;
        }
        if (m.opened) {
            r.path = m.path || "none";
        } else if (m.pcm) {
            if (m.gen === r.gen) r.pcm.push(m);
        } else if (m.frame || m.header) {
            if (m.gen !== r.gen) {
                if (m.frame) m.frame.close();
                return;
            }
            r.decoded++;
            const f = { ts: m.ts, frame: m.frame || null, header: m.header || null, data: m.data || null };
            let i = r.frames.length;
            while (i > 0 && r.frames[i - 1].ts > f.ts) i--;
            r.frames.splice(i, 0, f);
        } else if (m.seeked) {
            r.keys.set(m.gen, m.key);
            if (r.keys.size > 8) r.keys.delete(r.keys.keys().next().value);
        } else if (m.end) {
            if (m.gen === r.gen) r.flushed = true;
        } else if (m.failed) {
            r.failed = m.failed;
            this.glue.log(1, `kompoz: media: the worker's decoder failed: ${m.failed}`);
        }
        this.schedule();
    }

    // A source as the worker reads it: kind 0 a URL (`a`, its headers `b`, `len` bytes), 1 bytes (`a`), 2 a stored
    // download (its key `a`), 3 an adaptive stream's segments fed (remoteFeed). Resolved (a cached download's blob)
    // before it is sent.
    remoteSource(kind, a, b, len) {
        if (kind === 0) return Promise.resolve({ url: new URL(a, location.href).href, headers: b, len });
        if (kind === 1) return Promise.resolve({ blob: new Blob([a]) });
        return caches
            .open("kompoz-media-downloads")
            .then((c) => c.match(a))
            .then((r) => (r ? r.blob() : null))
            .then((blob) => (blob ? { blob } : null));
    }

    // A session's picture decoded by the worker: its handle (0: there is no worker). `force` 1 KompozR's decoders,
    // 2 WebCodecs' (0: WebCodecs where it decodes the codec).
    remoteNew(kind, a, b, len, force, threads) {
        const dw = this.decoderWorker();
        if (!dw || dw.broken) return 0;
        const id = dw.next++;
        const r = {
            dw,
            id,
            gen: 0,
            frames: [],
            shown: null,
            planes: null,
            path: "",
            failed: "",
            flushed: false,
            decoded: 0,
            dropped: 0,
            consumed: 0,
            lastAck: 0,
            keys: new Map(),
            picture: this.glue.add({ kompozNoFrame: true }),
        };
        dw.remotes.set(id, r);
        // (what is sent before the worker was told to open it — a seek — waits for that)
        const held = [];
        r.post = (m, transfer) => (r.sent ? dw.w.postMessage(m, transfer || []) : held.push([m, transfer || []]));
        const opened = (m) => {
            dw.w.postMessage(m);
            r.sent = true;
            for (const [m2, t] of held) dw.w.postMessage(m2, t);
            held.length = 0;
        };
        const forced = force === 1 ? "wasm" : force === 2 ? "webcodecs" : "";
        if (kind === 3) {
            opened({ openFed: true, id, force: forced, threads });
        } else {
            this.remoteSource(kind, a, b, len).then(
                (source) => {
                    if (r.closed) return;
                    if (!source) {
                        r.path = "none";
                        r.failed = "the stored file isn't there";
                        return this.schedule();
                    }
                    opened({ open: true, id, source, force: forced, threads });
                },
                (e) => {
                    r.path = "none";
                    r.failed = String((e && e.message) || e);
                    this.schedule();
                },
            );
        }
        r.handle = this.glue.add(r);
        return r.handle;
    }

    // (stage 18) A session's sound decoded by the worker (KompozR's sound decoders: its track `track` of a source as
    // remoteNew's), its samples taken by the module as they come (remoteSoundNext), the worker told how many were
    // taken so that it decodes more: its handle (0: there is no worker).
    remoteSoundNew(kind, a, b, len, track) {
        const dw = this.decoderWorker();
        if (!dw || dw.broken) return 0;
        const id = dw.next++;
        const r = { dw, id, gen: 0, sound: true, pcm: [], frames: [], path: "", failed: "", flushed: false, keys: new Map() };
        dw.remotes.set(id, r);
        const held = [];
        r.post = (m) => (r.sent ? dw.w.postMessage(m) : held.push(m));
        this.remoteSource(kind, a, b, len).then(
            (source) => {
                if (r.closed) return;
                if (!source) {
                    r.path = "none";
                    r.failed = "the stored file isn't there";
                    return this.schedule();
                }
                dw.w.postMessage({ soundOpen: true, id, source, track });
                r.sent = true;
                for (const m of held) dw.w.postMessage(m);
                held.length = 0;
            },
            (e) => {
                r.path = "none";
                r.failed = String((e && e.message) || e);
                this.schedule();
            },
        );
        r.handle = this.glue.add(r);
        return r.handle;
    }

    // Where a worker's sound stands: -1 opening, 0 it can't (or failed), 1 decoding, 2 every sample taken.
    remoteSoundState(handle) {
        const r = this.glue.get(handle);
        if (!r || r.failed) return 0;
        if (!r.path) return -1;
        if (r.path !== "wasm") return 0;
        return r.flushed && !r.pcm.length ? 2 : 1;
    }

    // A seek of a worker's sound (to the packet at or before `us`): what it sent before is let go of.
    remoteSoundSeek(handle, us) {
        const r = this.glue.get(handle);
        if (!r) return;
        r.gen++;
        r.pcm = [];
        r.flushed = false;
        r.post({ soundSeek: true, id: r.id, gen: r.gen, us });
    }

    // A worker's sound's next decoded packet, held for the module: its time (f64), rate and channels (u32 each), then
    // its samples (f32); none for now.
    remoteSoundNext(handle) {
        const r = this.glue.get(handle);
        const m = r && r.pcm.shift();
        if (!m) return this.glue.hold(null);
        const out = new Uint8Array(16 + m.samples.byteLength);
        const v = new DataView(out.buffer);
        v.setFloat64(0, m.ts, true);
        v.setUint32(8, m.rate, true);
        v.setUint32(12, m.channels, true);
        out.set(new Uint8Array(m.samples.buffer, m.samples.byteOffset, m.samples.byteLength), 16);
        r.post({ soundAck: true, id: r.id, gen: r.gen, frames: m.samples.length / m.channels });
        return this.glue.hold(out);
    }

    // Where it stands: -1 opening, 0 it can't (no decoder for it: KompozR decodes elsewhere), 1 KompozR's decoders
    // decode it in the worker, 2 WebCodecs does.
    remoteState(handle) {
        const r = this.glue.get(handle);
        if (!r) return 0;
        if (!r.path) return -1;
        return r.path === "wasm" ? 1 : r.path === "webcodecs" ? 2 : 0;
    }

    // A seek (exact, or to the key frame before `us`): its number.
    remoteSeek(handle, us, exact) {
        const r = this.glue.get(handle);
        if (!r) return 0;
        r.gen++;
        for (const f of r.frames) if (f.frame) f.frame.close();
        r.frames = [];
        r.flushed = false;
        r.consumed = 0;
        r.post({ seek: true, id: r.id, gen: r.gen, us, exact: !!exact });
        return r.gen;
    }

    // The key frame's time a seek of that number went to (NaN: not known yet, or none).
    remoteKey(handle, gen) {
        const r = this.glue.get(handle);
        const k = r && r.keys.get(gen);
        return typeof k === "number" ? k : NaN;
    }

    // The frame due at `now` µs (the clock running at `rate`) shown (`seeking`: the seek's first at once): its time;
    // -1 none now; -2 every frame shown; -3 the decoder failed.
    remoteShow(handle, now, rate, seeking) {
        const r = this.glue.get(handle);
        if (!r) return -1;
        if (r.failed) return -3;
        let due = null;
        if (seeking) {
            due = r.frames.shift() || null;
            if (due) r.consumed++;
            else if (r.flushed) return -2;
        } else {
            while (r.frames.length && r.frames[0].ts <= now) {
                if (due) {
                    if (due.frame) due.frame.close();
                    r.dropped++;
                }
                due = r.frames.shift();
                r.consumed++;
            }
        }
        // (the worker told what was shown, and the clock, now and then while nothing is)
        const t = performance.now();
        if (r.consumed > 0 || t - r.lastAck > 100) {
            if (r.sent) r.post({ ack: true, id: r.id, gen: r.gen, n: r.consumed, now, rate });
            r.consumed = 0;
            r.lastAck = t;
        }
        // (a picture that stands still for 2 s while its clock runs: what it waits for told, once a stall)
        if (!due && rate > 0 && !(r.flushed && !r.frames.length) && t - (r.lastDue || t) > 2000 && !r.stallTold) {
            r.stallTold = true;
            const first = r.frames.length ? r.frames[0].ts : "none";
            this.glue.log(
                1,
                `kompoz: media: the decoding worker's picture stands still: ${r.frames.length} frames waiting (the first at ${first} µs), the clock at ${now} µs, ${r.decoded} decoded`,
            );
        }
        if (due) {
            r.lastDue = t;
            r.stallTold = false;
        } else if (!r.lastDue) r.lastDue = t;
        if (!due) return r.flushed && !r.frames.length ? -2 : -1;
        const before = r.shown;
        r.shown = due;
        r.planes = due.frame ? null : due;
        this.glue.objects[r.picture] = due.frame || { kompozNoFrame: true };
        if (before && before.frame) before.frame.close();
        return due.ts;
    }

    // The frame shown: `picture w h decoded dropped kind` (kind 0 a VideoFrame, the picture's object; 1 planes).
    remoteInfo(handle) {
        const r = this.glue.get(handle);
        if (!r) return "";
        const s = r.shown;
        const f = s && s.frame;
        return `${r.picture} ${f ? f.displayWidth : 0} ${f ? f.displayHeight : 0} ${r.decoded} ${r.dropped} ${s && !f ? 1 : 0}`;
    }

    // The shown planes' description (what = 0) or bytes (1), for the module to take.
    remotePlanes(handle, what) {
        const r = this.glue.get(handle);
        const p = r && r.planes;
        if (!p) return this.glue.hold(null);
        const bytes = new Uint8Array(what === 0 ? p.header : p.data);
        if (what === 1) r.planes = null;
        return this.glue.hold(bytes);
    }

    // A segment of an adaptive stream's (with its initialization segment ahead), `end`: its last.
    remoteFeed(handle, bytes, end) {
        const r = this.glue.get(handle);
        if (!r) return;
        r.post({ feed: true, id: r.id, bytes: bytes.buffer, end: !!end }, [bytes.buffer]);
    }

    remoteDrop(handle) {
        const r = this.glue.get(handle);
        if (!r) return;
        r.closed = true;
        r.dw.remotes.delete(r.id);
        if (r.sent) r.dw.w.postMessage({ close: true, id: r.id });
        for (const f of r.frames) if (f.frame) f.frame.close();
        if (r.shown && r.shown.frame) r.shown.frame.close();
        r.frames = [];
        r.shown = null;
        r.pcm = [];
        if (r.picture) this.glue.release(r.picture);
        this.glue.release(handle);
    }

    // A thumbnail by KompozR's decoders in the worker (a source as remoteNew's): a `done` record of `id`, its bytes
    // (width, height, RGBA) or none.
    remoteThumbnail(id, kind, a, b, len, us, max) {
        const dw = this.decoderWorker();
        const done = (bytes) => {
            this.mediaJobs.set(id, bytes);
            this.record("media", id, "done");
        };
        if (!dw || dw.broken) return done(null);
        const req = dw.next++;
        dw.thumbs.set(req, done);
        this.remoteSource(kind, a, b, len).then(
            (source) => (source ? dw.w.postMessage({ thumb: true, req, source, us, max }) : this.remoteThumbDone(dw, req, null)),
            () => this.remoteThumbDone(dw, req, null),
        );
    }

    remoteThumbDone(dw, req, bytes) {
        const done = dw.thumbs.get(req);
        if (!done) return;
        dw.thumbs.delete(req);
        done(bytes ? new Uint8Array(bytes) : null);
    }

    // A thumbnail (Nucleus's grabFrame): `url` decoded in an element of its own, sought to `seconds`, the frame
    // drawn into a canvas fitted to `max`; its bytes (width, height, RGBA) kept for the module, a `thumbnail`
    // record told. `headers` fetch the file first; `blob` (a file the app holds) is played as it is.
    mediaThumbnail(id, url, seconds, max, headers, blob) {
        const v = document.createElement("video");
        v.muted = true;
        v.preload = "auto";
        v.crossOrigin = "anonymous";
        const urls = [];
        let finished = false;
        const finish = (bytes) => {
            if (finished) return;
            finished = true;
            v.removeAttribute("src");
            v.load();
            for (const u of urls) URL.revokeObjectURL(u);
            this.mediaJobs.set(id, bytes);
            this.record("media", id, "done");
        };
        v.addEventListener("error", () => finish(null));
        v.addEventListener(
            "loadeddata",
            () => {
                // (stage 18) Drawn once the sought frame is the element's: Chrome's `seeked` can come while it
                // still holds the frame before (the first), so a frame callback is waited for, or a little time.
                const draw = () => {
                    const [vw, vh] = [v.videoWidth, v.videoHeight];
                    if (!vw || !vh) return finish(null);
                    const k = Math.min(1, max / Math.max(vw, vh));
                    const [w, h] = [Math.max(1, Math.round(vw * k)), Math.max(1, Math.round(vh * k))];
                    const c = typeof OffscreenCanvas === "function" ? new OffscreenCanvas(w, h) : document.createElement("canvas");
                    c.width = w;
                    c.height = h;
                    const g = c.getContext("2d", { willReadFrequently: true });
                    try {
                        g.drawImage(v, 0, 0, w, h);
                        const pixels = g.getImageData(0, 0, w, h).data;
                        const bytes = new Uint8Array(8 + pixels.length);
                        const head = new DataView(bytes.buffer);
                        head.setUint32(0, w, true);
                        head.setUint32(4, h, true);
                        bytes.set(pixels, 8);
                        finish(bytes);
                    } catch (e) {
                        this.glue.log(1, `kompoz: a thumbnail of ${url} can't be read: ${(e && e.message) || e}`);
                        finish(null);
                    }
                };
                v.addEventListener(
                    "seeked",
                    () => {
                        let drawn = false;
                        const once = () => {
                            if (drawn) return;
                            drawn = true;
                            draw();
                        };
                        if (typeof v.requestVideoFrameCallback === "function") v.requestVideoFrameCallback(once);
                        setTimeout(once, 250);
                    },
                    { once: true },
                );
                const d = v.duration;
                v.currentTime = Number.isFinite(d) ? Math.min(seconds, Math.max(0, d - 0.001)) : seconds;
            },
            { once: true },
        );
        const play = (u) => {
            v.src = u;
            v.load();
        };
        if (blob) {
            const u = URL.createObjectURL(blob);
            urls.push(u);
            return play(u);
        }
        if (!headers) return play(url);
        const h = {};
        for (const line of headers.split("\n")) {
            const tab = line.indexOf("\t");
            if (tab > 0) h[line.substring(0, tab)] = line.substring(tab + 1);
        }
        fetch(url, { headers: h })
            .then((r) => {
                if (!r.ok) throw new Error(`HTTP ${r.status}`);
                return r.blob();
            })
            .then(
                (b) => {
                    const u = URL.createObjectURL(b);
                    urls.push(u);
                    play(u);
                },
                () => finish(null),
            );
    }

    // ---- The media session: navigator.mediaSession (kompoz-platform's web/media_session.rs) --------------------------
    //
    // What a player shows in the browser's media controls (its tab's, the OS's: media keys, the lock screen, a
    // headset) and their actions, told back as `mediasession` records (the action, its seek time or offset in
    // seconds). The handlers are kept in globalThis.__kompozMediaSession too, so that a check (the showcase's) can act
    // as the browser's controls would.

    sessionShow(title, artist, artwork, playing, position, duration) {
        const ms = navigator.mediaSession;
        if (!ms) return;
        const m = ms.metadata;
        const art = artwork ? [{ src: artwork }] : [];
        if (!m || m.title !== title || m.artist !== artist || (m.artwork[0] || {}).src !== (art[0] || {}).src) {
            ms.metadata = new MediaMetadata({ title, artist, artwork: art });
        }
        ms.playbackState = playing ? "playing" : "paused";
        if (ms.setPositionState) {
            try {
                if (duration > 0 && isFinite(duration)) {
                    this.sessionPosition = { duration, position: Math.min(Math.max(position, 0), duration), playbackRate: 1 };
                    ms.setPositionState(this.sessionPosition);
                } else {
                    this.sessionPosition = null;
                    ms.setPositionState();
                }
            } catch (e) {
                // (a position the browser refuses: left as it was)
            }
        }
    }

    // (stage 19) The app's notifications: the Notification API's (see WebNotifications, below).
    notifyPermission() {
        if (typeof Notification === "undefined") return 3;
        if (Notification.permission === "granted") return 1;
        if (Notification.permission === "denied") return 2;
        return 0;
    }

    notifier() {
        if (!this.notifications) {
            this.notifications = new WebNotifications({
                create: (title, options) => new Notification(title, options),
                clicked: (id) => {
                    window.focus();
                    this.record("notification", id);
                },
            });
        }
        return this.notifications;
    }

    notify(id, title, body, silent) {
        if (this.notifyPermission() !== 1) return;
        this.notifier().show(id, title, body, !silent);
    }

    sessionListen() {
        const handlers = {};
        for (const a of ["play", "pause", "stop", "nexttrack", "previoustrack", "seekto", "seekforward", "seekbackward"]) {
            handlers[a] = (d) => {
                const v = d && (a === "seekto" ? d.seekTime : d.seekOffset);
                this.record("mediasession", a, typeof v === "number" && isFinite(v) ? v : 0);
            };
            if (navigator.mediaSession) {
                try {
                    navigator.mediaSession.setActionHandler(a, handlers[a]);
                } catch (e) {
                    // (an action this browser doesn't know)
                }
            }
        }
        globalThis.__kompozMediaSession = handlers;
    }

    // What the browser's controls show now (a check's): the title, artist, artwork, playback state, and the position
    // state's position and duration, tab-separated.
    sessionState() {
        const ms = navigator.mediaSession;
        if (!ms) return "";
        const m = ms.metadata;
        const p = this.sessionPosition || {};
        return [
            m ? m.title : "",
            m ? m.artist : "",
            m && m.artwork.length ? m.artwork[0].src : "",
            ms.playbackState,
            p.position ?? -1,
            p.duration ?? -1,
        ].join("\t");
    }

    // An action of the browser's controls, as the browser calls its handler (a check's).
    sessionAct(action, value) {
        const h = globalThis.__kompozMediaSession && globalThis.__kompozMediaSession[action];
        if (!h) return 0;
        h({ action, seekTime: action === "seekto" ? value : undefined, seekOffset: action.startsWith("seek") && action !== "seekto" && value > 0 ? value : undefined });
        return 1;
    }

    sessionClear() {
        globalThis.__kompozMediaSession = undefined;
        const ms = navigator.mediaSession;
        if (!ms) return;
        for (const a of ["play", "pause", "stop", "nexttrack", "previoustrack", "seekto", "seekforward", "seekbackward"]) {
            try {
                ms.setActionHandler(a, null);
            } catch (e) {
                // (an action this browser doesn't know)
            }
        }
        ms.metadata = null;
        ms.playbackState = "none";
        this.sessionPosition = null;
    }

    // ---- WebViews: an <iframe> each, laid over the canvas (kompoz-platform's web/webview.rs) ----------------------
    //
    // What a page of another origin keeps to itself (the browser's same-origin policy): its scripts (a result, the JS
    // bridge, the console, its navigations), its title, its URL as it navigates. A page of the app's own origin (HTML
    // given as data, a same-origin URL) has them: the scripts the engine sets are run in it as it loads, posting to
    // functions of this window's (`kompozFrame<id>`, `kompozFrameNav<id>`).
    //
    // The history is the frame's own list (`entries`, `index`: what the navigator's back and forward go through),
    // and the tab's session history never has an entry of the frame's: every load goes into the iframe with
    // `location.replace` (an iframe's `src` or `srcdoc` set again, a link followed, a form submitted would each push
    // one, and the browser's back button would then move the page, not the app, the two lists no longer agreeing).
    // A page given as HTML is a blob of the app's origin loaded so; a form's post goes into a fresh iframe (its first
    // navigation, from its initial blank page, replaces it), the only way to post without an entry. A same-origin
    // page's own moves are taken over by its history script (`frameHistoryScript`): a link, a form, a script's
    // `location` — the Navigation API's `navigate` events, else the page's clicks and submits — come here (asked of
    // the interceptor) to be loaded so; its `pushState` and its fragments become the list's entries of the same
    // document (back to one: moved in place, `popstate` told, as a browser does); its `history.back()` is the
    // list's. A page of another origin is beyond reach: its own moves are entries of the tab's (limits.md).

    frame(id) {
        return this.webFrames && this.webFrames.get(id);
    }

    frameNew(id) {
        if (!this.webFrames) this.webFrames = new Map();
        const box = document.createElement("div");
        Object.assign(box.style, { position: "fixed", overflow: "hidden", display: "none", zIndex: "1" });
        const iframe = document.createElement("iframe");
        iframe.name = `kompoz-frame-${id}`;
        Object.assign(iframe.style, { position: "absolute", border: "0", left: "0", top: "0" });
        iframe.setAttribute("allowfullscreen", "");
        box.appendChild(iframe);
        document.body.appendChild(box);
        const f = {
            id,
            box,
            iframe,
            entries: [],
            index: -1,
            // (the load under way: its entry, and where it goes in the list — undefined: after the current one)
            pending: null,
            // (the page's own navigation waiting for the engine's word, by its number)
            asked: null,
            asks: 0,
            docs: 0,
            scripts: {},
            debug: false,
            custom: [],
            tabLength: history.length,
        };
        this.webFrames.set(id, f);
        window[`kompozFrame${id}`] = (text) => this.record("webview", id, "message", encoded(String(text)));
        window[`kompozFrameNav${id}`] = (what, a, b, c) => this.framePage(id, what, a, b, c);
        this.frameWatch(f, iframe);
        return 1;
    }

    // The engine's work told in the browser's console (`WasmJSWebSettings.enableConsoleLogging`).
    frameLog(f, what) {
        if (f.debug) console.debug(`kompoz: webview ${f.id}: ${what}`);
    }

    // An iframe's loads, and the user putting the keyboard into its page — a press there, which the browser gives
    // the iframe, not the canvas (the iframe element focused as its page takes the focus, whatever its origin) —
    // told; the engine's own focusing of it (`frameGo` 4) not.
    frameWatch(f, iframe) {
        iframe.addEventListener("load", () => this.frameLoaded(f.id, iframe));
        iframe.addEventListener("focus", () => {
            if (!f.focusing && iframe === f.iframe) this.record("webview", f.id, "pressed");
        });
    }

    // A fresh iframe in place of the frame's, as it was set up (its name, style, sandbox, …), for a form posted into
    // it: `load(iframe)` readies it before it is in the page. Its first navigation replaces its initial blank page:
    // no entry of the tab's.
    frameFresh(f, load) {
        const had = document.activeElement === f.iframe;
        const iframe = f.iframe.cloneNode(false);
        iframe.removeAttribute("src");
        iframe.removeAttribute("srcdoc");
        if (load) load(iframe);
        f.iframe.replaceWith(iframe);
        f.iframe = iframe;
        this.frameWatch(f, iframe);
        if (had) this.frameFocus(f);
        return iframe;
    }

    // (stage 17 V7) Native layers ([`NativeLayer`]: a video's): a box under the canvas (the canvas raised over it:
    // z-index 1 over the box's 0, both over the page's backgrounds),
    // placed and cut as a WebView's iframe is, an inner box as big as the layer in it; the canvas composited with its
    // alpha while there is one (`kompozLayers`, read by the GPU glue), the composable's hole showing it.
    layerNew(id) {
        if (!this.layers) this.layers = new Map();
        const box = document.createElement("div");
        Object.assign(box.style, { position: "fixed", overflow: "hidden", display: "none", zIndex: "0" });
        if (this.canvas && this.canvas.style.zIndex === "") {
            if (getComputedStyle(this.canvas).position === "static") this.canvas.style.position = "relative";
            this.canvas.style.zIndex = "1";
        }
        const inner = document.createElement("div");
        Object.assign(inner.style, { position: "absolute", left: "0", top: "0", background: "black" });
        box.appendChild(inner);
        document.body.appendChild(box);
        this.layers.set(id, { box, inner });
        if (this.canvas) this.canvas.dataset.kompozLayers = String(this.layers.size);
        return 1;
    }

    layerSet(id, x, y, w, h, vl, vt, vr, vb, visible) {
        const l = this.layers && this.layers.get(id);
        if (!l || !this.canvas) return;
        const r = this.canvas.getBoundingClientRect();
        const k = this.canvas.width > 0 ? r.width / this.canvas.width : 1;
        Object.assign(l.box.style, {
            display: visible ? "block" : "none",
            left: `${r.left + (x + vl) * k}px`,
            top: `${r.top + (y + vt) * k}px`,
            width: `${Math.max(0, vr - vl) * k}px`,
            height: `${Math.max(0, vb - vt) * k}px`,
        });
        Object.assign(l.inner.style, {
            left: `${-vl * k}px`,
            top: `${-vt * k}px`,
            width: `${w * k}px`,
            height: `${h * k}px`,
        });
    }

    layerDrop(id) {
        const l = this.layers && this.layers.get(id);
        if (!l) return;
        l.box.remove();
        this.layers.delete(id);
        if (this.canvas) this.canvas.dataset.kompozLayers = String(this.layers.size);
    }

    // A session's <video> shown in layer `id` (filling it, stretched: stage 18, the layer is the picture's shape as
    // the app lays it out, its content scale applied — the box cuts what goes past), or (0) taken out again: its
    // frames then copied into the canvas as before.
    mediaLayer(handle, id) {
        const m = this.media.get(handle);
        if (!m || m.audioOnly) return 0;
        const l = id && this.layers ? this.layers.get(id) : null;
        if (l) {
            Object.assign(m.v.style, { position: "absolute", left: "0", top: "0", width: "100%", height: "100%",
                objectFit: "fill", display: "block" });
            l.inner.appendChild(m.v);
            m.layer = id;
        } else {
            m.v.remove();
            m.layer = 0;
            m.dirty = 2;
        }
        // (moved in the page, a playing element may pause: played on)
        if (m.playing) m.v.play().catch(() => {});
        return 1;
    }

    // (stage 19) Whether a session's <video> can go into the browser's own picture-in-picture window (the Picture-in-
    // Picture API: Chromium's, Safari's; Safari's older presentation mode); Firefox has neither (only its own
    // button on a <video> shown in the page).
    mediaPipSupported(handle) {
        const m = this.media.get(handle);
        if (!m || m.audioOnly) return 0;
        const v = m.v;
        if (document.pictureInPictureEnabled && typeof v.requestPictureInPicture === "function") return 1;
        return typeof v.webkitSupportsPresentationMode === "function" && v.webkitSupportsPresentationMode("picture-in-picture")
            ? 1
            : 0;
    }

    // A session's <video> into the browser's picture-in-picture window (`on`), or out of it: an element shown nowhere
    // in the page is put in it first, out of sight (the browser asks for an element of the document), taken out
    // again as the window closes; its opening and closing told as the session's `pip` records. A click's user
    // activation is needed: a refusal is told as closed.
    mediaPip(handle, on) {
        const m = this.media.get(handle);
        if (!m || m.audioOnly) return;
        const v = m.v;
        const rec = (active) => {
            if (!m.released) this.record("media", handle, "pip", active ? 1 : 0);
        };
        if (!m.pipListening) {
            m.pipListening = true;
            const left = () => {
                if (m.pipPlaced && !m.layer) {
                    v.remove();
                    m.pipPlaced = false;
                }
                rec(false);
            };
            v.addEventListener("enterpictureinpicture", () => rec(true));
            v.addEventListener("leavepictureinpicture", left);
            v.addEventListener("webkitpresentationmodechanged", () => {
                if (v.webkitPresentationMode === "picture-in-picture") rec(true);
                else left();
            });
        }
        const standard = document.pictureInPictureEnabled && typeof v.requestPictureInPicture === "function";
        if (!on) {
            if (standard && document.pictureInPictureElement === v) document.exitPictureInPicture().catch(() => {});
            else if (!standard && v.webkitPresentationMode === "picture-in-picture") v.webkitSetPresentationMode("inline");
            return;
        }
        if (!v.isConnected) {
            Object.assign(v.style, { position: "fixed", right: "0", bottom: "0", width: "2px", height: "2px",
                opacity: "0", pointerEvents: "none" });
            document.body.appendChild(v);
            m.pipPlaced = true;
            if (m.playing) v.play().catch(() => {});
        }
        const failed = (e) => {
            this.glue.log(1, `kompoz: the video's picture-in-picture: ${(e && e.message) || e}`);
            if (m.pipPlaced && !m.layer) {
                v.remove();
                m.pipPlaced = false;
            }
            rec(false);
        };
        try {
            if (standard) v.requestPictureInPicture().catch(failed);
            else v.webkitSetPresentationMode("picture-in-picture");
        } catch (e) {
            failed(e);
        }
    }

    frameDrop(id) {
        const f = this.frame(id);
        if (!f) return;
        f.box.remove();
        for (const e of f.entries) if (e.blob) URL.revokeObjectURL(e.blob);
        delete window[`kompozFrame${id}`];
        delete window[`kompozFrameNav${id}`];
        this.webFrames.delete(id);
    }

    // The page's window and document where they are the app's origin's (else null).
    frameWindow(f) {
        try {
            const w = f.iframe.contentWindow;
            void w.document.title; // (throws for another origin)
            return w;
        } catch {
            return null;
        }
    }

    // Where an entry's document is loaded from: its URL, or its HTML's blob.
    static frameAt(entry) {
        return entry.blob || entry.url;
    }

    // A page given as HTML, as its blob holds it: with a `<base>` of the base URL given (else the app's, what
    // relative URLs resolve against, as an `about:srcdoc` page's would) unless the page has its own, which wins as
    // in a browser; put after a doctype (before it, the page would be in quirks mode).
    frameHtml(entry) {
        const html = entry.html;
        if (/<base[\s>]/i.test(html)) return html;
        const href = (entry.base || document.baseURI).replace(/&/g, "&amp;").replace(/"/g, "&quot;");
        const base = `<base href="${href}">`;
        const doctype = /^\s*(?:<!--[\s\S]*?-->\s*)*<!doctype[^>]*>/i.exec(html);
        return doctype ? html.slice(0, doctype[0].length) + base + html.slice(doctype[0].length) : base + html;
    }

    // The blobs of entries let go of that no entry kept shows.
    frameRelease(f, removed) {
        for (const e of removed) {
            if (e.blob && !f.entries.some((k) => k.blob === e.blob)) URL.revokeObjectURL(e.blob);
        }
    }

    // `entry` loaded into the iframe in place of its page (`location.replace`: no entry of the tab's), as the list's
    // entry `to` (undefined: a new one after the current).
    frameShow(f, entry, to) {
        f.pending = { entry, to };
        this.record("webview", f.id, "loading");
        if (entry.html !== undefined && !entry.blob) {
            const type = `${entry.mime || "text/html"};charset=utf-8`;
            entry.blob = URL.createObjectURL(new Blob([this.frameHtml(entry)], { type }));
        }
        const url = WebPlatform.frameAt(entry);
        this.frameLog(f, `load ${entry.shown}${to === undefined ? "" : ` (entry ${to})`}`);
        const w = this.frameWindow(f);
        const doc = w && w.document;
        try {
            f.iframe.contentWindow.location.replace(url);
        } catch (e) {
            this.glue.log(1, `kompoz: webview: a load failed: ${(e && e.message) || e}`);
            return;
        }
        // (a fragment of the page shown: moved at once, no load to wait for)
        if (w && url.includes("#") && w.document === doc) {
            let now = null;
            try {
                now = w.location.href;
            } catch {}
            if (now === new URL(url, document.baseURI).href) {
                f.pending = null;
                this.frameCommit(f, w, entry, to);
            }
        }
    }

    // `fields` (a form's body, `a=1&b=2`; or a FormData, a page's form's: its files too) posted to `url`, into a
    // fresh iframe: a post loaded into the iframe itself would push an entry of the tab's.
    framePost(f, url, fields, enctype) {
        const entry = { url, shown: url, posted: true };
        f.pending = { entry, to: undefined };
        this.record("webview", f.id, "loading");
        this.frameLog(f, `post to ${url}`);
        const iframe = this.frameFresh(f);
        const form = document.createElement("form");
        form.method = "post";
        form.action = url;
        form.target = iframe.name;
        if (enctype) form.enctype = enctype;
        form.style.display = "none";
        const add = (name, value) => {
            const input = document.createElement("input");
            input.name = name;
            if (typeof value === "string") {
                input.type = "hidden";
                input.value = value;
            } else {
                // (a file: given to a file input, as the page's own form had it)
                input.type = "file";
                try {
                    const files = new DataTransfer();
                    files.items.add(value);
                    input.files = files.files;
                } catch {}
            }
            form.appendChild(input);
        };
        if (typeof fields === "string") {
            const part = (t) => decodeURIComponent(t.replace(/\+/g, " "));
            for (const field of fields.split("&").filter((x) => x)) {
                const eq = field.indexOf("=");
                add(part(eq < 0 ? field : field.substring(0, eq)), eq < 0 ? "" : part(field.substring(eq + 1)));
            }
        } else if (fields) {
            for (const [name, value] of fields) add(name, value);
        }
        document.body.appendChild(form);
        form.submit();
        form.remove();
    }

    frameLoaded(id, iframe) {
        const f = this.frame(id);
        // (a frame replaced since: its loads aren't the page's)
        if (!f || iframe !== f.iframe) return;
        const w = this.frameWindow(f);
        let url = null;
        if (w) {
            try {
                url = w.location.href;
            } catch {}
        }
        const p = f.pending;
        // (an iframe's initial blank page — the first one's, a fresh one's before a form's answer comes —: no page)
        if (url === "about:blank" && (p ? p.entry.url !== "about:blank" : f.entries.length === 0)) return;
        if (p) {
            f.pending = null;
            // (where it ended: a redirect's, a form's answer's)
            if (url !== null && p.entry.html === undefined && url !== p.entry.url) {
                p.entry.url = url;
                p.entry.shown = url;
            }
            this.frameCommit(f, w, p.entry, p.to);
            return;
        }
        // The page moved by itself, its history script not there to see it (a page of another origin; a page before
        // its script was run in it): a new entry if the tab's history grew (the browser pushed one); else the
        // browser's back or forward through those (the entry beside the current one, of the URL loaded), or the
        // page loaded again (a reload).
        if (f.entries.length === 0) return;
        const grew = history.length > f.tabLength;
        const near = (i) => !grew && f.entries[i] && url !== null && WebPlatform.frameAt(f.entries[i]) === url;
        let to;
        if (url === null || near(f.index)) to = f.index;
        else if (near(f.index - 1)) to = f.index - 1;
        else if (near(f.index + 1)) to = f.index + 1;
        this.frameCommit(f, w, to === undefined ? { url, shown: url } : f.entries[to], to);
    }

    // `entry` shown (as the list's entry `to`; undefined: after the current one, or in its place if it is the same
    // URL's — a browser's navigation to the URL it shows replaces its entry), the page's scripts run, told.
    frameCommit(f, w, entry, to) {
        if (to === undefined) {
            const here = f.entries[f.index];
            const same = here && here.url === entry.url && entry.html === undefined && here.html === undefined;
            if (same && !entry.posted) {
                f.entries[f.index] = entry;
            } else {
                const removed = f.entries.splice(f.index + 1);
                f.entries.push(entry);
                f.index = f.entries.length - 1;
                this.frameRelease(f, removed);
            }
        } else {
            f.index = to;
        }
        f.tabLength = history.length;
        if (w) {
            // (the document's mark: an entry of the same document is gone back to in place)
            if (!w.__kompozDoc) w.__kompozDoc = ++f.docs;
            entry.doc = w.__kompozDoc;
            // (the title as the page changes it: a same-origin page's document watched)
            if (!w.__kompozTitle) {
                w.__kompozTitle = true;
                try {
                    let told = w.document.title || "";
                    new w.MutationObserver(() => {
                        const now = w.document.title || "";
                        if (now !== told) {
                            told = now;
                            this.record("webview", f.id, "title", encoded(now));
                        }
                    }).observe(w.document, { subtree: true, childList: true, characterData: true });
                } catch {}
            }
            const scripts = [["history", this.frameHistoryScript(f.id)], ["bridge", f.scripts.bridge], ["console", f.scripts.console]];
            for (const [name, script] of scripts) {
                if (!script) continue;
                try {
                    w.eval(script);
                } catch (e) {
                    this.glue.log(1, `kompoz: webview: ${name}: ${(e && e.message) || e}`);
                }
            }
            if (f.scrollBack) {
                w.scrollTo(f.scrollBack[0], f.scrollBack[1]);
                f.scrollBack = null;
            }
        } else {
            entry.doc = undefined;
        }
        this.frameLog(f, `shows ${entry.shown} (entry ${f.index} of ${f.entries.length})`);
        this.frameTell(f, w);
    }

    // The page now told: its URL, its title (a same-origin page's), the list's back and forward.
    frameTell(f, w) {
        const entry = f.entries[f.index];
        if (!entry) return;
        const title = w ? w.document.title || "" : "";
        const back = f.index > 0 ? 1 : 0;
        const forward = f.index < f.entries.length - 1 ? 1 : 0;
        this.record("webview", f.id, "loaded", encoded(entry.shown), encoded(title), w ? 1 : 0, back, forward);
    }

    // What a same-origin page's history script tells: `go` / `post` its navigation to `a` (`b` a post's FormData,
    // `c` its encoding), asked of the engine; `push` (`b` the state) or `hash` an entry of the same document now at
    // `a`; `replace` the current entry's URL and state changed; `traverse` back or forward by `a`.
    framePage(id, what, a, b, c) {
        const f = this.frame(id);
        if (!f) return;
        const w = this.frameWindow(f);
        if (what === "go" || what === "post") {
            const n = ++f.asks;
            const post = what === "post";
            f.asked = { n, url: String(a), form: b, enctype: c ? String(c) : "", post };
            this.frameLog(f, `the page goes to ${a}${post ? " (a post)" : ""}`);
            this.record("webview", id, "navigate", encoded(String(a)), n, post ? "POST" : "GET");
            return;
        }
        if (what === "traverse") {
            this.frameTraverse(f, Math.trunc(Number(a)) || 0);
            return;
        }
        const here = f.entries[f.index];
        if (!w || !here) return;
        const url = w.location.href;
        // (a page given as HTML: its entries told at its URL, with the fragment)
        const shown = here.html !== undefined ? here.shown.split("#")[0] + new URL(url).hash : url;
        const entry = { url, shown, doc: w.__kompozDoc };
        if (here.html !== undefined) Object.assign(entry, { html: here.html, base: here.base, mime: here.mime, blob: here.blob });
        if (what === "push") Object.assign(entry, { state: b, hasState: true });
        if (what === "replace") {
            Object.assign(here, { url, shown, state: b, hasState: here.hasState || b !== null });
        } else {
            const removed = f.entries.splice(f.index + 1);
            f.entries.push(entry);
            f.index = f.entries.length - 1;
            this.frameRelease(f, removed);
        }
        f.tabLength = history.length;
        this.frameLog(f, `the page's own entry: ${what} ${shown}`);
        this.frameTell(f, w);
    }

    // Back (`delta` < 0) or forward through the list: an entry of the document shown moved to in place (its state
    // given back, `popstate` and `hashchange` told, as a browser does), another loaded.
    frameTraverse(f, delta) {
        const to = f.index + delta;
        if (delta === 0 || to < 0 || to >= f.entries.length) return;
        const entry = f.entries[to];
        const w = this.frameWindow(f);
        const own = w && w.__kompozHistory;
        if (own && entry.doc !== undefined && entry.doc === w.__kompozDoc) {
            const from = w.location.href;
            const url = WebPlatform.frameAt(entry);
            this.frameLog(f, `back to an entry of the page's: ${entry.shown}`);
            if (!entry.hasState && url.includes("#")) {
                // (a fragment: scrolled to, `hashchange` told by the browser)
                w.location.replace(url);
            } else {
                own.replace(entry.state === undefined ? null : entry.state, url);
                w.dispatchEvent(new w.PopStateEvent("popstate", { state: w.history.state }));
                if (new URL(from).hash !== new URL(url).hash) {
                    w.dispatchEvent(new w.HashChangeEvent("hashchange", { oldURL: from, newURL: url }));
                }
            }
            f.index = to;
            f.tabLength = history.length;
            this.frameTell(f, w);
            return;
        }
        this.frameShow(f, entry, to);
    }

    // The script run in each same-origin page, taking its history over (see above): its moves posted to
    // `kompozFrameNav<id>` instead of pushing entries of the tab's.
    frameHistoryScript(id) {
        return `(function () {
    if (window.__kompozHistory) return;
    var go = window.parent.kompozFrameNav${id};
    var h = window.history, replace = h.replaceState;
    window.__kompozHistory = { replace: function (state, url) { replace.call(h, state, '', url); } };
    h.pushState = function (state, title, url) {
        replace.call(h, state, title, url);
        go('push', location.href, h.state);
    };
    h.replaceState = function (state, title, url) {
        replace.call(h, state, title, url);
        go('replace', location.href, h.state);
    };
    h.back = function () { go('traverse', -1); };
    h.forward = function () { go('traverse', 1); };
    h.go = function (delta) {
        delta = Math.trunc(Number(delta) || 0);
        if (delta === 0) location.reload(); else go('traverse', delta);
    };
    var form = null;
    document.addEventListener('submit', function (e) { form = e.target; }, true);
    var nav = window.navigation;
    if (nav && typeof nav.addEventListener === 'function' && typeof window.NavigateEvent === 'function') {
        nav.addEventListener('navigate', function (e) {
            if (e.navigationType !== 'push' || !e.cancelable || e.downloadRequest) return;
            var url = e.destination.url;
            e.preventDefault();
            if (e.destination.sameDocument) {
                location.replace(url);
                go('hash', location.href);
            } else if (e.formData) {
                go('post', url, e.formData, form && form.enctype);
            } else {
                go('go', url);
            }
        });
        return;
    }
    // (no Navigation API: the page's links and forms, as they are followed)
    document.addEventListener('click', function (e) {
        var a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
        if (!a || e.defaultPrevented || e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
        if ((a.target && a.target !== '_self') || a.hasAttribute('download') || /^\\s*javascript:/i.test(a.getAttribute('href'))) return;
        e.preventDefault();
        var url = a.href;
        if (url.indexOf('#') >= 0 && url.split('#')[0] === location.href.split('#')[0]) {
            location.replace(url);
            go('hash', location.href);
        } else {
            go('go', url);
        }
    });
    document.addEventListener('submit', function (e) {
        var f = e.target, s = e.submitter || null;
        var target = (s && s.getAttribute('formtarget')) || f.getAttribute('target');
        if (e.defaultPrevented || (target && target !== '_self')) return;
        var method = ((s && s.getAttribute('formmethod')) || f.getAttribute('method') || 'get').toLowerCase();
        if (method === 'dialog') return;
        e.preventDefault();
        var action = s && s.hasAttribute('formaction') ? s.formAction : f.action;
        var data;
        try { data = new FormData(f, s); } catch (x) { data = new FormData(f); }
        if (method === 'post') {
            go('post', action, data, (s && s.getAttribute('formenctype')) || f.enctype);
        } else {
            var u = new URL(action);
            u.search = new URLSearchParams(data).toString();
            go('go', u.href);
        }
    });
})();`;
    }

    // The list as a saved state keeps it (JSON: the entries' URLs, or their HTML; the current one's index), "" if
    // none: what `restore` loads again. A same-document entry's state isn't kept (any value of the page's).
    frameState(id) {
        const f = this.frame(id);
        if (!f || f.index < 0) return "";
        const entries = f.entries.map((e) => {
            if (e.html !== undefined) return { shown: e.shown, html: e.html, base: e.base || null, mime: e.mime || null };
            return e.posted ? { shown: e.shown, url: e.url, posted: true } : { shown: e.shown, url: e.url };
        });
        return JSON.stringify({ index: f.index, entries });
    }

    // The page's scroll ("x,y", px; a page of another origin's isn't told: "0,0").
    frameScroll(id) {
        const f = this.frame(id);
        const w = f && this.frameWindow(f);
        return w ? `${Math.round(w.scrollX)},${Math.round(w.scrollY)}` : "0,0";
    }

    // A saved list (`frameState`'s) in place of the frame's, its current entry loaded, scrolled to `scroll` once
    // loaded (a same-origin page).
    frameRestore(f, json, scroll) {
        let saved = null;
        try {
            saved = JSON.parse(json);
        } catch {}
        if (!saved || !Array.isArray(saved.entries) || saved.entries.length === 0) return;
        const removed = f.entries.splice(0);
        f.entries = saved.entries.map((e) =>
            e.html !== undefined && e.html !== null
                ? { html: String(e.html), base: e.base || null, mime: e.mime || null, shown: String(e.shown) }
                : { url: String(e.url), shown: String(e.shown), posted: !!e.posted },
        );
        this.frameRelease(f, removed);
        f.index = Math.min(Math.max(0, Number(saved.index) || 0), f.entries.length - 1);
        const [x, y] = scroll.split(",").map(Number);
        f.scrollBack = x || y ? [x || 0, y || 0] : null;
        this.frameShow(f, f.entries[f.index], f.index);
    }

    // Where the WebView is (px of the canvas's), the part of it shown (px from its top left; visible 0: none).
    frameSet(id, x, y, w, h, vl, vt, vr, vb, visible) {
        const f = this.frame(id);
        if (!f) return;
        const c = this.canvas;
        const r = c.getBoundingClientRect();
        const k = c.width > 0 ? r.width / c.width : 1;
        Object.assign(f.box.style, {
            display: visible ? "block" : "none",
            left: `${r.left + (x + vl) * k}px`,
            top: `${r.top + (y + vt) * k}px`,
            width: `${Math.max(0, vr - vl) * k}px`,
            height: `${Math.max(0, vb - vt) * k}px`,
        });
        Object.assign(f.iframe.style, {
            left: `${-vl * k}px`,
            top: `${-vt * k}px`,
            width: `${w * k}px`,
            height: `${h * k}px`,
        });
        f.k = k;
        this.frameClip(f);
    }

    // The box cut to the parts of it the app doesn't draw over (`f.parts`: px of the canvas's from the box's top
    // left, disjoint; null: all of it shows): a `clip-path` of their rectangles — a path, as a polygon can't have the
    // holes. It clips what the box shows and where the mouse reaches the page alike, so a click on what the app
    // draws there is the canvas's.
    frameClip(f) {
        const k = f.k || 1;
        let clip = "";
        if (f.parts && f.parts.length === 0) {
            clip = "polygon(0 0, 0 0, 0 0)";
        } else if (f.parts) {
            const d = f.parts.map(([l, t, r, b]) => `M ${l * k} ${t * k} H ${r * k} V ${b * k} H ${l * k} Z`);
            clip = `path('${d.join(" ")}')`;
        }
        f.box.style.clipPath = clip;
    }

    // kind 0: the URL `a`; 1: the HTML `a` (`b`: its base URL, history URL and MIME type, a line each, empty for
    // none); 2: `b` (a form's body) posted to `a`; 3: the page's own navigation number `a`, which the engine let go;
    // 4: the saved list `a` (`frameState`'s) restored, scrolled to `b` ("x,y").
    frameLoad(id, kind, a, b) {
        const f = this.frame(id);
        if (!f) return;
        if (kind === 0) {
            this.frameShow(f, { url: a, shown: a });
        } else if (kind === 1) {
            const [base, historyUrl, mime] = b.split("\n");
            this.frameShow(f, { html: a, base: base || null, mime: mime || null, shown: historyUrl || base || "about:blank" });
        } else if (kind === 2) {
            this.framePost(f, a, b, "");
        } else if (kind === 3) {
            const asked = f.asked;
            if (!asked || String(asked.n) !== a) return;
            f.asked = null;
            if (asked.post) this.framePost(f, asked.url, asked.form, asked.enctype);
            else this.frameShow(f, { url: asked.url, shown: asked.url });
        } else if (kind === 4) {
            this.frameRestore(f, a, b);
        }
    }

    // 0 back, 1 forward (through the frame's list), 2 reload, 3 stop, 4 focus, 5 blur.
    frameGo(id, what) {
        const f = this.frame(id);
        if (!f) return;
        const w = this.frameWindow(f);
        if (what === 0 || what === 1) {
            this.frameTraverse(f, what === 0 ? -1 : 1);
        } else if (what === 2) {
            const entry = f.entries[f.index];
            if (!entry) return;
            // (a same-origin page reloads itself; HTML, a form's answer (by its URL), another origin's page load again)
            if (w && entry.html === undefined && !entry.posted) {
                f.pending = { entry, to: f.index };
                this.record("webview", id, "loading");
                w.location.reload();
            } else {
                this.frameShow(f, entry, f.index);
            }
        } else if (what === 3) {
            // (the load under way stopped, the page shown as it is told again; another origin's page can't be
            // stopped: its load goes on)
            if (w) {
                w.stop();
                if (f.pending) {
                    f.pending = null;
                    this.frameTell(f, w);
                }
            }
        } else if (what === 4) {
            this.frameFocus(f);
        } else if (what === 5) {
            f.iframe.blur();
        }
    }

    // The keyboard given to the page by the engine (not a press of the user's: not told back).
    frameFocus(f) {
        f.focusing = true;
        try {
            f.iframe.focus();
        } finally {
            f.focusing = false;
        }
    }

    // A script run in the page (the app's origin's only), its result as JSON to `callback` (0: none).
    frameEval(id, script, callback) {
        const f = this.frame(id);
        if (!f) return;
        const w = this.frameWindow(f);
        let json = "";
        if (w) {
            try {
                const value = w.eval(script);
                json = value === undefined ? "null" : JSON.stringify(value);
                if (json === undefined) json = "null";
            } catch (e) {
                this.glue.log(1, `kompoz: webview: a script threw: ${(e && e.message) || e}`);
            }
        }
        if (callback) this.record("webview", id, "result", callback, encoded(json));
    }

    // The engine's scripts (`bridge`, `console`: run in each same-origin page as it loads, and now) and the frame's
    // settings (`settings`: `name=value` lines).
    frameOption(id, name, value) {
        const f = this.frame(id);
        if (!f) return;
        if (name === "settings") {
            const o = {};
            for (const line of value.split("\n")) {
                const eq = line.indexOf("=");
                if (eq > 0) o[line.substring(0, eq)] = decodeURIComponent(line.substring(eq + 1));
            }
            f.iframe.style.background = o.background || "transparent";
            f.iframe.style.border = o.border || "0";
            if (o.sandbox !== undefined) f.iframe.setAttribute("sandbox", o.sandbox);
            else f.iframe.removeAttribute("sandbox");
            if (o.fullscreen === "1") f.iframe.setAttribute("allowfullscreen", "");
            else f.iframe.removeAttribute("allowfullscreen");
            f.debug = o.debug === "1";
            // (the container's own style: what the last settings set taken off, the new one's put on)
            for (const property of f.custom) f.box.style.removeProperty(property);
            f.custom = [];
            if (o.style) {
                const probe = document.createElement("div").style;
                probe.cssText = o.style;
                for (let i = 0; i < probe.length; i++) {
                    const property = probe[i];
                    f.box.style.setProperty(property, probe.getPropertyValue(property), probe.getPropertyPriority(property));
                    f.custom.push(property);
                }
            }
            this.frameClip(f);
            return;
        }
        // (what shows of the box: "" all of it, "-" none, else its parts "l,t,r,b;…")
        if (name === "covered") {
            f.parts = value === "" ? null : value === "-" ? [] : value.split(";").map((p) => p.split(",").map(Number));
            this.frameClip(f);
            return;
        }
        f.scripts[name] = value;
        const w = this.frameWindow(f);
        if (w && value) {
            try {
                w.eval(value);
            } catch {}
        }
    }
    // The app's origin's cookies (what its pages and a WebView of a page of its own share).
    cookies() {
        return document.cookie || "";
    }

    imports() {
        const glue = this.glue;
        const s = (pointer, length) => glue.string(pointer, length);
        const imports = {
            web_start: (id, length) => this.start(s(id, length)),
            web_state: () => glue.hold(this.state()),
            web_events: () => {
                const lines = this.queue.join("\n");
                this.queue = [];
                return glue.hold(lines);
            },
            web_request_frame: () => this.schedule(),
            web_wake_in: (ms) => this.wakeIn(ms),
            web_ended: (code) => this.end(code),
            web_set_canvas_size: (w, h) => {
                if (w > 0 && h > 0) Object.assign(this.canvas.style, { width: `${w}px`, height: `${h}px` });
                else this.fill(true);
                this.record("page", "resize");
            },
            web_set_title: (p, l) => {
                document.title = s(p, l);
            },
            web_set_cursor: (p, l) => {
                this.canvas.style.cursor = s(p, l);
            },
            web_pip_enter: (w, h) => this.pipEnter(w, h),
            web_pip_leave: () => this.pipLeave(),
            web_pip_auto: (w, h) => this.pipAutoEnter(w, h),
            web_pip_supported: () => (this.pipSupported() ? 1 : 0),
            web_fullscreen: (on) => {
                const done = on
                    ? document.fullscreenElement || document.documentElement.requestFullscreen()
                    : document.fullscreenElement && document.exitFullscreen();
                if (done && done.catch) done.catch((e) => glue.log(1, `kompoz: full screen: ${(e && e.message) || e}`));
            },
            web_text_input: (active, x, y, w, h, p, l) => this.textInput(active, x, y, w, h, s(p, l)),
            web_text_set: (p, l, start, end) => this.textSet(s(p, l), start, end),
            web_clip_begin: () => {
                this.clip = [];
            },
            web_clip_add: (mp, ml, dp, dl) => {
                this.clip.push({ mime: s(mp, ml), bytes: glue.view(dp, dl).slice() });
            },
            web_clip_commit: (inEvent) => this.clipCommit(inEvent),
            web_transfer_items: (handle) => {
                const t = glue.get(handle);
                if (!t) return glue.hold("");
                return glue.hold(t.items.map((i) => `${i.kind}\t${i.mime}\t${encoded(i.name || "")}`).join("\n"));
            },
            web_transfer_data: (handle, index) => {
                const item = glue.get(handle)?.items[index];
                return item && item.data !== undefined ? glue.hold(item.data) : glue.hold(null);
            },
            web_drag_out: (actions) => this.dragOut(actions),
            web_drag_image: (p, l, w, h, x, y) => {
                const canvas = document.createElement("canvas");
                canvas.width = w;
                canvas.height = h;
                const ratio = window.devicePixelRatio || 1;
                Object.assign(canvas.style, {
                    position: "fixed",
                    left: "-10000px",
                    top: "0px",
                    width: `${w / ratio}px`,
                    height: `${h / ratio}px`,
                });
                canvas.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(glue.view(p, l).slice()), w, h), 0, 0);
                this.dragImage = { canvas, x: x / ratio, y: y / ratio };
            },
            web_open_uri: (p, l) => {
                // (not "noopener": window.open then answers null whether it opened or not; the opener is let go
                // here instead)
                const opened = window.open(s(p, l), "_blank");
                if (!opened) return 0;
                opened.opener = null;
                return 1;
            },
            web_vibrate: (ms) => {
                if (navigator.vibrate) navigator.vibrate(ms);
            },
            web_can_vibrate: () => (navigator.vibrate && matchMedia("(pointer: coarse)").matches ? 1 : 0),
            web_vibrate_pattern: (p, l) => {
                const numbers = l ? s(p, l).split(",").map(Number) : [];
                return navigator.vibrate && navigator.vibrate(numbers) ? 1 : 0;
            },
            web_keep_awake: (on) => this.keepAwake(on),
            web_notify: (id, tp, tl, bp, bl, silent) => this.notify(id, s(tp, tl), s(bp, bl), silent),
            web_notify_close: (id) => this.notifications && this.notifications.close(id),
            web_notify_end: (id) => this.notifications && this.notifications.end(id),
            web_notify_permission: () => this.notifyPermission(),
            web_notify_request: (request) => {
                const answer = (p) => this.record("notifypermission", request, p === "granted" ? 1 : 0);
                if (this.notifyPermission() === 3) return answer("denied");
                try {
                    // (a promise in today's browsers, a callback in Safari's older ones)
                    const p = Notification.requestPermission(answer);
                    if (p && p.then) p.then(answer, () => answer("denied"));
                } catch (e) {
                    answer("denied");
                }
            },
            web_location_set: (p, l) => {
                const h = `#${s(p, l)}`;
                this.hash = h;
                if (location.hash !== h) history.replaceState(history.state, "", h);
            },
            web_storage_get: (p, l) => {
                try {
                    const v = sessionStorage.getItem(this.storageKey(s(p, l)));
                    if (v === null) return glue.hold(null);
                    const binary = atob(v);
                    const bytes = new Uint8Array(binary.length);
                    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
                    return glue.hold(bytes);
                } catch {
                    return glue.hold(null);
                }
            },
            web_storage_set: (kp, kl, dp, dl) => {
                const key = this.storageKey(s(kp, kl));
                try {
                    if (!dl) return sessionStorage.removeItem(key);
                    const bytes = glue.view(dp, dl);
                    let binary = "";
                    for (let i = 0; i < bytes.length; i += 0x8000) {
                        binary += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
                    }
                    sessionStorage.setItem(key, btoa(binary));
                } catch (e) {
                    glue.log(1, `kompoz: can't keep the app's state: ${(e && e.message) || e}`);
                }
            },
            web_alert: (p, l) => {
                const message = s(p, l);
                if (glue.onAlert) glue.onAlert(message);
                else setTimeout(() => window.alert(message), 0);
            },
            web_file_save: (pp, pl, dp, dl) => this.saveFile(s(pp, pl), glue.view(dp, dl).slice()),
            web_file_pick: (id, kind, ap, al, multiple, np, nl) => {
                this.pickFiles(id, kind, s(ap, al), multiple, s(np, nl));
            },
            web_file_write: (kp, kl, dp, dl) => {
                this.fileWrite(s(kp, kl), glue.view(dp, dl).slice());
            },
            web_file_folder: (kp, kl, remove) => {
                this.fileFolder(s(kp, kl), remove);
            },
            web_text_measure: (tp, tl, fp, fl) => glue.hold(this.measure(s(tp, tl), s(fp, fl))),
            web_text_draw: (tp, tl, fp, fl, w, h, x, y) => glue.hold(this.draw(s(tp, tl), s(fp, fl), w, h, x, y)),
            web_image_load: (p, l, w, h, fill, exif, maxW, maxH) =>
                this.loadImage(s(p, l), w, h, fill, exif, maxW, maxH),
            web_image_decode: (p, l, w, h, fill, exif, maxW, maxH) => {
                const blob = new Blob([glue.view(p, l).slice()]);
                return this.decodeImage("an image's bytes", async () => blob, w, h, fill, exif, maxW, maxH);
            },
            web_image_result: (id) => this.imageResult(id),
            web_aria: (p, l) => this.ariaApply(s(p, l)),
            web_frame_new: (id) => this.frameNew(id),
            web_frame_drop: (id) => this.frameDrop(id),
            web_layer_new: (id) => this.layerNew(id),
            web_layer_set: (id, x, y, w, h, vl, vt, vr, vb, visible) => this.layerSet(id, x, y, w, h, vl, vt, vr, vb, visible),
            web_layer_drop: (id) => this.layerDrop(id),
            web_media_layer: (h, id) => this.mediaLayer(h, id),
            web_media_pip_supported: (h) => this.mediaPipSupported(h),
            web_media_pip: (h, on) => this.mediaPip(h, !!on),
            web_frame_set: (id, x, y, w, h, vl, vt, vr, vb, visible) => this.frameSet(id, x, y, w, h, vl, vt, vr, vb, visible),
            web_frame_load: (id, kind, ap, al, bp, bl) => this.frameLoad(id, kind, s(ap, al), s(bp, bl)),
            web_frame_go: (id, what) => this.frameGo(id, what),
            web_frame_eval: (id, p, l, callback) => this.frameEval(id, s(p, l), callback),
            web_frame_option: (id, np, nl, vp, vl) => this.frameOption(id, s(np, nl), s(vp, vl)),
            web_frame_state: (id) => glue.hold(this.frameState(id)),
            web_frame_scroll: (id) => glue.hold(this.frameScroll(id)),
            web_media_new: (audioOnly) => this.mediaNew(audioOnly),
            web_media_source: (h, up, ul, hp, hl) => this.mediaSource(h, s(up, ul), s(hp, hl)),
            web_media_bytes: (h, dp, dl, mp, ml) => this.mediaBytes(h, glue.view(dp, dl).slice(), s(mp, ml)),
            web_media_play: (h) => this.mediaPlay(h),
            web_media_pause: (h) => this.mediaPause(h),
            web_media_seek: (h, ms, fast) => this.mediaSeek(h, ms, fast),
            web_media_set: (h, what, value) => this.mediaSet(h, what, value),
            web_media_select: (h, p, l) => this.mediaSelect(h, s(p, l)),
            web_media_clear: (h, kind) => this.mediaClear(h, kind),
            web_media_time: (h) => {
                const m = this.media.get(h);
                if (!m) return 0;
                // (an element taking over from another: where that one was until it is there)
                return (m.swapTime !== undefined ? m.swapTime : m.v.currentTime) * 1000;
            },
            web_media_audio_only: (h) => this.mediaAudioOnly(h),
            web_media_retry: (h) => this.mediaRetry(h),
            web_media_preload: (h, all) => {
                const m = this.media.get(h);
                if (m && !m.released) m.v.preload = all ? "auto" : "metadata";
            },
            web_media_displayed: (h) => {
                const m = this.media.get(h);
                return m && m.mediaTime >= 0 ? m.mediaTime * 1000 : -1;
            },
            web_media_frame: (h) => this.mediaFrame(h),
            web_media_color: (h) => this.mediaColor(h),
            web_dynamic_range_high: () =>
                typeof matchMedia === "function" && matchMedia("(dynamic-range: high)").matches ? 1 : 0,
            web_color_gamut_p3: () =>
                typeof matchMedia === "function" && matchMedia("(color-gamut: p3)").matches ? 1 : 0,
            web_media_info: (h, what) => this.mediaInfo(h, what),
            web_media_fast_seek: (h) => {
                const m = this.media.get(h);
                return m && typeof m.v.fastSeek === "function" ? 1 : 0;
            },
            web_media_drop: (h) => this.mediaDrop(h),
            web_media_effects: (h, gain, bp, bl) => this.mediaEffects(h, gain, s(bp, bl)),
            web_media_level: (h) => this.mediaLevel(h),
            web_sound_open: (rate, channels) => this.soundOpen(rate, channels),
            web_sound_queue: (id, p, frames) => this.soundQueue(id, p, frames),
            web_sound_ahead: (id) => this.soundAhead(id),
            web_sound_time: (id) => this.soundTime(id),
            web_sound_run: (id, running) => this.soundRun(id, running),
            web_sound_flush: (id) => this.soundFlush(id),
            web_sound_latency: (id) => this.soundLatency(id),
            web_sound_close: (id) => this.soundClose(id),
            web_sound_target: () => this.soundTarget(),
            web_media_thumbnail: (id, up, ul, ms, max, hp, hl) =>
                this.mediaThumbnail(id, s(up, ul), ms / 1000, max, s(hp, hl), null),
            web_media_thumbnail_bytes: (id, dp, dl, mp, ml, ms, max) => {
                const mime = s(mp, ml);
                const blob = new Blob([glue.view(dp, dl).slice()], mime ? { type: mime } : {});
                this.mediaThumbnail(id, "", ms / 1000, max, "", blob);
            },
            web_media_fetch: (id, p, l) => {
                // (a subtitle file, any URL the page can fetch: a blob's, a relative one, another origin's with CORS)
                fetch(s(p, l))
                    .then((r) => (r.ok ? r.arrayBuffer() : null))
                    .catch(() => null)
                    .then((b) => {
                        this.mediaJobs.set(id, b ? new Uint8Array(b) : null);
                        this.record("media", id, "done");
                    });
            },
            web_media_probe: (id, up, ul, hp, hl) => this.mediaProbe(id, s(up, ul), s(hp, hl)),
            web_media_fetch_with: (id, up, ul, hp, hl) => this.mediaFetchWith(id, s(up, ul), s(hp, hl)),
            web_media_detach: (h) => this.mediaDetach(h),
            web_codecs_supported: (id, p, l, w, h) => this.codecsSupported(id, s(p, l), w, h),
            web_codecs_new: (p, l, w, h) => this.codecsNew(s(p, l), w, h),
            web_codecs_decode: (h, key, us, dp, dl) => this.codecsDecode(h, key, us, glue.view(dp, dl).slice()),
            web_codecs_flush: (h) => this.codecsFlush(h),
            web_codecs_reset: (h, target) => this.codecsReset(h, target),
            web_codecs_queued: (h) => this.codecsQueued(h),
            web_codecs_show: (h, now, seeking) => this.codecsShow(h, now, !!seeking),
            web_codecs_info: (h) => glue.hold(this.codecsInfo(h)),
            web_codecs_drop: (h) => this.codecsDrop(h),
            web_remote_new: (kind, ap, al, bp, bl, len, force, threads) =>
                this.remoteNew(kind, kind === 1 ? glue.view(ap, al).slice() : s(ap, al), s(bp, bl), len, force, threads),
            web_remote_state: (h) => this.remoteState(h),
            web_remote_seek: (h, us, exact) => this.remoteSeek(h, us, exact),
            web_remote_key: (h, gen) => this.remoteKey(h, gen),
            web_remote_show: (h, now, rate, seeking) => this.remoteShow(h, now, rate, !!seeking),
            web_remote_info: (h) => glue.hold(this.remoteInfo(h)),
            web_remote_planes: (h, what) => this.remotePlanes(h, what),
            web_remote_feed: (h, p, l, end) => this.remoteFeed(h, glue.view(p, l).slice(), end),
            web_remote_drop: (h) => this.remoteDrop(h),
            web_remote_sound_new: (kind, ap, al, bp, bl, len, track) =>
                this.remoteSoundNew(kind, kind === 1 ? glue.view(ap, al).slice() : s(ap, al), s(bp, bl), len, track),
            web_remote_sound_state: (h) => this.remoteSoundState(h),
            web_remote_sound_seek: (h, us) => this.remoteSoundSeek(h, us),
            web_remote_sound_next: (h) => this.remoteSoundNext(h),
            web_remote_thumbnail: (id, kind, ap, al, bp, bl, len, us, max) =>
                this.remoteThumbnail(id, kind, kind === 1 ? glue.view(ap, al).slice() : s(ap, al), s(bp, bl), len, us, max),
            // (the decoding worker's imports: its instance's, never the page's — decoder-worker.js gives them)
            web_dw_read: () => -1,
            web_dw_frame: () => {},
            web_dw_chunk: () => {},
            web_dw_reply: () => {},
            web_dw_pcm: () => {},
            web_media_can_play: (p, l) => {
                try {
                    return document.createElement("video").canPlayType(s(p, l)) !== "" ? 1 : 0;
                } catch (_) {
                    return 0;
                }
            },
            web_mse_supported: (p, l) =>
                typeof MediaSource !== "undefined" && MediaSource.isTypeSupported(s(p, l)) ? 1 : 0,
            web_mse_available: () =>
                typeof MediaSource !== "undefined" && typeof MediaSource.isTypeSupported === "function" ? 1 : 0,
            web_mse_open: (id, h) => this.mseOpen(id, h),
            web_mse_add: (h, p, l) => this.mseAdd(h, s(p, l)),
            web_mse_change: (h, b, p, l) => this.mseChange(h, b, s(p, l)),
            web_mse_append: (id, h, b, dp, dl) => {
                const bytes = glue.view(dp, dl).slice();
                this.mseUpdate(id, h, b, (sb) => sb.appendBuffer(bytes));
            },
            web_mse_remove: (id, h, b, start, end) =>
                this.mseUpdate(id, h, b, (sb) => sb.remove(start / 1000, end < 0 ? Infinity : end / 1000)),
            web_mse_buffered: (h, b) => this.mseBuffered(h, b),
            web_mse_duration: (h, ms) => this.mseDuration(h, ms),
            web_mse_live: (h, a, b) => this.mseLive(h, a, b),
            web_mse_end: (h) => this.mseEnd(h),
            web_stream_fetch: (id, up, ul, hp, hl, from, to, cached) =>
                this.streamFetch(id, s(up, ul), s(hp, hl), from, to, !!cached),
            web_media_cached: (h, kp, kl, mp, ml) => this.mediaCached(h, s(kp, kl), s(mp, ml)),
            web_media_cached_read: (id, kp, kl, whole) => this.mediaCachedRead(id, s(kp, kl), !!whole),
            web_store_put: (id, kp, kl, dp, dl) => {
                const key = s(kp, kl);
                const bytes = glue.view(dp, dl).slice();
                this.storeJob(id, caches.open("kompoz-media-downloads").then((c) => c.put(key, new Response(bytes))).then(() => true));
            },
            web_store_has: (id, kp, kl) => {
                const key = s(kp, kl);
                this.storeJob(id, caches.open("kompoz-media-downloads").then((c) => c.match(key)).then((r) => !!r));
            },
            web_store_delete: (id, pp, pl) => {
                const prefix = s(pp, pl);
                this.storeJob(
                    id,
                    caches.open("kompoz-media-downloads").then((c) =>
                        c.keys().then((keys) => Promise.all(keys.filter((k) => k.url.startsWith(prefix)).map((k) => c.delete(k))))).then(() => true),
                );
            },
            web_media_job_take: (id) => {
                const bytes = this.mediaJobs.get(id);
                this.mediaJobs.delete(id);
                return glue.hold(bytes || null);
            },
            web_session_show: (tp, tl, ap, al, wp, wl, playing, position, duration) =>
                this.sessionShow(s(tp, tl), s(ap, al), s(wp, wl), !!playing, position, duration),
            web_session_listen: () => this.sessionListen(),
            web_session_clear: () => this.sessionClear(),
            web_session_state: () => glue.hold(this.sessionState()),
            web_session_act: (p, l, value) => this.sessionAct(s(p, l), value),
            web_cookies: () => glue.hold(this.cookies()),
            web_cookie_set: (p, l) => {
                document.cookie = s(p, l);
            },
        };
        // What a call throws is logged, and the call returns 0 (none): a JavaScript exception must not unwind
        // through Rust's frames.
        for (const [name, call] of Object.entries(imports)) {
            imports[name] = (...args) => {
                try {
                    return call(...args);
                } catch (e) {
                    glue.log(2, `kompoz: web: ${name}: ${(e && e.message) || e}`);
                    return 0;
                }
            };
        }
        return imports;
    }
}

// (stage 19) The app's notifications as the page shows them: the Notification API's, by the app's id (each under the
// tag `kompoz-<id>`, so that one shown again replaces the one there). No buttons (only a service worker's
// notifications have actions) and no progress bar: the progress is the text's, each update a notification shown again
// under the tag, silently (`renotify: false`: replaced in place, without a sound or a banner of its own; Chrome on
// Windows puts it in the notification center without popping it up). Only a first showing (where the app asks:
// `loud`) is told to the user.
//
// - Updates gathered: shown at most once a NOTIFY_INTERVAL by id, the last always (an update waits for the rest of the
//   interval, the newer one waiting replacing it; a first showing waits for the turn's end, so that a job begun and
//   ended in one turn of the page's — a long job's work runs on the page's thread, sleeping not — is one loud
//   notification with where it ended). A replaced notification the browser hadn't shown yet would be lost with its
//   text: none is made before the last ran its interval.
// - `close`: what waits dropped, and every notification of the id's the page made closed (one closed before the
//   browser showed it never shows, and the one it replaced would stay: each is closed).
// - `end` (a long job's end): its last state left shown NOTIFY_ENDED_FOR after it was shown, then closed (closed at
//   once, a job of the page's thread's would never be seen).
// `create`, `clicked`, `now`, `setTimer` and `clearTimer` are given (a check gives its own: `cargo xtask web test`).
const NOTIFY_INTERVAL = 1000;
const NOTIFY_ENDED_FOR = 4000;

export class WebNotifications {
    constructor({
        create,
        clicked,
        now = () => performance.now(),
        setTimer = (f, ms) => setTimeout(f, ms),
        clearTimer = (t) => clearTimeout(t),
    }) {
        Object.assign(this, { create, clicked, now, setTimer, clearTimer });
        this.ids = new Map();
        this.warned = false;
    }

    of(id) {
        let it = this.ids.get(id);
        if (!it) {
            it = { shownAt: -Infinity, wait: 0, pending: null, made: new Set(), closing: 0, ending: false };
            this.ids.set(id, it);
        }
        return it;
    }

    // Notification `id` shown with `title` and `body`; `loud`: told to the user (a first showing), else in place of
    // the one there, silently.
    show(id, title, body, loud) {
        const it = this.of(id);
        // (shown again after its end: kept)
        this.clearTimer(it.closing);
        it.closing = 0;
        it.ending = false;
        it.pending = { title, body, loud: loud || !!(it.pending && it.pending.loud) };
        if (!it.wait) {
            const wait = Math.max(0, it.shownAt + NOTIFY_INTERVAL - this.now());
            it.wait = this.setTimer(() => this.flush(id), wait);
        }
    }

    flush(id) {
        const it = this.ids.get(id);
        if (!it) return;
        it.wait = 0;
        const p = it.pending;
        it.pending = null;
        if (p) {
            it.shownAt = this.now();
            try {
                const n = this.create(p.title, { body: p.body, tag: `kompoz-${id}`, silent: !p.loud, renotify: false });
                n.onclick = () => this.clicked(id);
                n.onclose = () => it.made.delete(n);
                it.made.add(n);
            } catch (e) {
                // (a browser that shows them only through a service worker: Chrome on Android)
                if (!this.warned) console.warn("kompoz: notifications:", e);
                this.warned = true;
            }
        }
        if (it.ending) this.closeLater(id, it);
    }

    closeLater(id, it) {
        this.clearTimer(it.closing);
        it.closing = this.setTimer(() => this.close(id), Math.max(0, it.shownAt + NOTIFY_ENDED_FOR - this.now()));
    }

    // Notification `id` taken away.
    close(id) {
        const it = this.ids.get(id);
        if (!it) return;
        this.ids.delete(id);
        this.clearTimer(it.wait);
        this.clearTimer(it.closing);
        for (const n of it.made) n.close();
        it.made.clear();
    }

    // A long job's notification `id` ended: its last state shown a moment, then taken away.
    end(id) {
        const it = this.ids.get(id);
        if (!it) return;
        it.ending = true;
        if (!it.wait) this.closeLater(id, it);
    }
}

// The web platform's imports (a part of the glue's): its object kept on the glue (`glue.platform`).
export function platformImports(glue) {
    const platform = new WebPlatform(glue);
    glue.platform = platform;
    return platform.imports();
}

// The app run: its `main` (which starts it in the canvas and returns; the page runs it on from there).
export function runApp(glue) {
    const status = glue.platform.call("main", 0, 0);
    if (status !== 0 && !glue.platform.ended) {
        glue.log(2, `kompoz: the app didn't start (${status})`);
        glue.platform.end(status || 1);
    }
}
