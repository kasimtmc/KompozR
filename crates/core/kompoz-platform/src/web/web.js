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
// - (stage 20) The text toolbar a touch selection shows (toolbar.rs): the page's own element over the selection,
//   its items tapped calling the module at once (copy and cut inside a copy or cut event the tap begins), a paste
//   once the browser read the clipboard.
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
// A record's field encoded (`%`, tabs and line ends escaped: the module decodes it), for the libraries' parts too.
export function encoded(s) {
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
        // (stage 20) The focused field as the app last told it: its text, selection and composing span (UTF-16).
        this.fieldState = null;
        // (stage 20) The text toolbar's element, once shown.
        this.toolbar = null;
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
        // (the user's languages changed: the framework's texts follow, as an Android app's follow the system's)
        window.addEventListener("languagechange", () => this.record("page", "language"));
        window.addEventListener("focus", () => this.record("page", "focus"));
        window.addEventListener("blur", () => this.record("page", "focus"));
        document.addEventListener("visibilitychange", () => {
            const visible = document.visibilityState === "visible";
            this.record("page", visible ? "shown" : "hidden");
            if (visible && this.wantAwake) this.keepAwake(true);
            // (The state kept as the page hides: a phone may end a hidden tab without a pagehide.)
            if (!visible) this.call("kompoz_web_turn", 0, performance.now());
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
            // (A finger's or a pen's press keeps the focus on the text area while a field has it, as a mouse's does
            // (its mousedown's, below): its press called off (the pointer events' way to the browser's mouse events
            // of a touch). The end of a long press is the browser's context menu, and Chrome on Android first moves
            // the focus where it would put a mouse's press there — the text area's focus taken, the keyboard closed
            // and opened again as the app gave it back — unless the press's pointerdown was called off. The pointer
            // events still come (the app's scrolling and flinging: the canvas' touch-action is none), the tap's click
            // too; a press with no field typed into is left as it was: it takes the focus to the canvas.)
            if (phase === "down" && e.pointerType !== "mouse" && this.fieldActive) e.preventDefault();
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
        // (Only what changed is written. The module tells the text area again as the field's caret or selection
        // moves; a phone's browser restarts its keyboard as an attribute of the focused field is written, even to the
        // value it had — Chrome on Android hid the keyboard and showed it again at each move of a selection's handle.)
        const style = {
            left: `${r.left + x}px`,
            top: `${r.top + y}px`,
            width: `${Math.max(1, w)}px`,
            height: `${Math.max(1, h)}px`,
        };
        for (const k in style) if (ta.style[k] !== style[k]) ta.style[k] = style[k];
        const attributes = {
            inputmode: mode || "text",
            enterkeyhint: enter || "enter",
            autocapitalize: capitalize || "off",
            autocorrect: correct || "on",
            spellcheck: correct === "on" ? "true" : "false",
        };
        for (const k in attributes) if (ta.getAttribute(k) !== attributes[k]) ta.setAttribute(k, attributes[k]);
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
            // (Only what changed is written: the text area's attributes as its keyboard's, textInput's.)
            const put = (name, value) => {
                if (value === null) {
                    if (surface.hasAttribute(name)) surface.removeAttribute(name);
                } else if (surface.getAttribute(name) !== value) surface.setAttribute(name, value);
            };
            for (const name of ["aria-label", "aria-description", "aria-invalid", "aria-disabled"]) {
                put(name, a.has(name) ? a.get(name) : null);
                want.delete(name);
            }
            if (surface.tagName === "TEXTAREA") put("aria-multiline", m.linked.multiLine ? "true" : "false");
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

    // ---- (stage 20) The text toolbar (toolbar.rs) ----

    // Shown over the selection at `x, y, w, h` (CSS pixels in the canvas) with the items of `items`' bits (copy 1,
    // paste 2, cut 4, select all 8), their texts `labels` (in that order, between tabs): above it, else below, kept
    // on the screen; in the platform's look and order (Apple's edit menu: cut, copy, paste; Android's floating
    // toolbar: Compose's order). Its buttons don't take the focus (the field's keyboard stays up).
    toolbarShow(x, y, w, h, items, labels) {
        const doc = this.canvas.ownerDocument;
        let bar = this.toolbar;
        if (!bar) {
            bar = this.toolbar = doc.createElement("div");
            bar.id = "kompoz-toolbar";
            bar.setAttribute("role", "toolbar");
            // (a press on it neither moves the focus nor reaches the canvas)
            for (const type of ["pointerdown", "mousedown"]) bar.addEventListener(type, (e) => e.preventDefault());
            bar.addEventListener("contextmenu", (e) => e.preventDefault());
        }
        if (bar.ownerDocument !== doc || !bar.isConnected) doc.body.appendChild(bar);
        const dark = matchMedia("(prefers-color-scheme: dark)").matches;
        const key = `${items}\t${labels}\t${dark}`;
        if (bar._kzKey !== key) {
            bar._kzKey = key;
            bar.textContent = "";
            const fg = dark ? "#e8e8e8" : "#1d1b20";
            Object.assign(bar.style, {
                position: "fixed",
                zIndex: "2147483647",
                display: "flex",
                flexDirection: "row",
                alignItems: "stretch",
                margin: "0",
                padding: APPLE ? "0" : "0 4px",
                borderRadius: APPLE ? "10px" : "8px",
                background: dark ? (APPLE ? "#3a3a3c" : "#2b2930") : "#ffffff",
                boxShadow: "0 2px 8px rgba(0, 0, 0, 0.3), 0 0 1px rgba(0, 0, 0, 0.2)",
                overflow: "hidden",
                userSelect: "none",
                webkitUserSelect: "none",
                touchAction: "manipulation",
                whiteSpace: "nowrap",
                font: APPLE ? "15px -apple-system, system-ui, sans-serif" : "500 14px Roboto, system-ui, sans-serif",
                color: fg,
            });
            const names = labels.split("\t");
            const order = APPLE ? [4, 1, 2, 8] : [1, 2, 4, 8];
            let first = true;
            for (const bit of order) {
                if (!(items & bit)) continue;
                const b = doc.createElement("button");
                b.type = "button";
                b.tabIndex = -1;
                b.textContent = names[Math.log2(bit)] || "";
                b.dataset.kzItem = String(bit);
                Object.assign(b.style, {
                    font: "inherit",
                    color: "inherit",
                    background: "transparent",
                    border: "0",
                    borderLeft: APPLE && !first ? `1px solid ${dark ? "rgba(255,255,255,0.18)" : "rgba(0,0,0,0.14)"}` : "0",
                    margin: "0",
                    padding: APPLE ? "0 14px" : "0 12px",
                    minHeight: APPLE ? "38px" : "48px",
                    cursor: "pointer",
                    outline: "none",
                    webkitTapHighlightColor: "transparent",
                });
                b.addEventListener("click", (e) => {
                    e.preventDefault();
                    this.toolbarClick(bit);
                });
                bar.appendChild(b);
                first = false;
            }
        }
        bar.style.display = "flex";
        const view = doc.defaultView || window;
        const r = this.canvas.getBoundingClientRect();
        const [bw, bh] = [bar.offsetWidth, bar.offsetHeight];
        const [vw, vh] = [doc.documentElement.clientWidth || view.innerWidth, doc.documentElement.clientHeight || view.innerHeight];
        const gap = 8;
        const clamp = (v, lo, hi) => Math.max(lo, Math.min(v, hi));
        const left = clamp(r.left + x + w / 2 - bw / 2, gap, Math.max(gap, vw - bw - gap));
        let top = r.top + y - bh - gap;
        if (top < gap) top = r.top + y + h + gap;
        top = clamp(top, gap, Math.max(gap, vh - bh - gap));
        bar.style.left = `${left}px`;
        bar.style.top = `${top}px`;
    }

    toolbarHide() {
        if (this.toolbar) this.toolbar.style.display = "none";
    }

    // An item tapped: the toolbar hidden (as Android's ends its action mode; the app shows it again where it wants
    // it), the item's action the app's.
    // - Copy and cut inside a copy or cut event of the page's own (`execCommand`, which the tap allows): the app's
    //   copy goes into it as Ctrl+C's does, the browser writing it to the clipboard at once — in any page, where the
    //   Clipboard API is a secure context's only (a phone opening a dev server's http address has none). The event
    //   called off: the text area's own text isn't copied, nor cut. (`beforecopy` called off too: Chrome and Safari
    //   run the command without a selection of the page's only so.) Where no event came, through the Clipboard API.
    // - Paste once the browser read the clipboard (asked now, within the tap: Chrome's permission prompt, Safari's
    //   and Firefox's paste button), its data as a paste's; refused or not there, the app's own clipboard.
    toolbarClick(bit) {
        this.toolbarHide();
        if (bit === 2) {
            this.toolbarPaste();
            return;
        }
        if (bit === 1 || bit === 4) {
            const doc = this.canvas.ownerDocument;
            const type = bit === 4 ? "cut" : "copy";
            let handled = false;
            const before = (e) => e.preventDefault();
            const during = (e) => {
                e.stopImmediatePropagation();
                e.preventDefault();
                if (handled) return;
                handled = true;
                this.clipEvent = e;
                this.clipSet = false;
                this.call("kompoz_web_toolbar", bit, 1);
                this.clipEvent = null;
            };
            doc.addEventListener(`before${type}`, before, true);
            doc.addEventListener(type, during, true);
            try {
                doc.execCommand(type);
            } catch {}
            doc.removeEventListener(`before${type}`, before, true);
            doc.removeEventListener(type, during, true);
            if (handled) return;
        }
        this.call("kompoz_web_toolbar", bit, 0);
    }

    toolbarPaste() {
        const done = (handle) => {
            if (handle) this.queue.push(`paste\t${handle}`);
            this.record("toolbar", 2);
        };
        const cb = navigator.clipboard;
        let reading = null;
        try {
            if (cb && typeof cb.read === "function") {
                reading = cb.read().then(async (list) => {
                    const items = [];
                    for (const item of list) {
                        for (const mime of item.types) {
                            const blob = await item.getType(mime);
                            if (mime.startsWith("text/")) items.push({ kind: "string", mime, name: "", data: await blob.text() });
                            else if (mime.startsWith("image/")) {
                                const name = `image.${mime.substring(6).split(/[+;]/)[0] || "bin"}`;
                                items.push({ kind: "file", mime, name, data: new Uint8Array(await blob.arrayBuffer()) });
                            }
                        }
                    }
                    return items;
                });
            } else if (cb && typeof cb.readText === "function") {
                reading = cb.readText().then((text) => [{ kind: "string", mime: "text/plain", name: "", data: text }]);
            }
        } catch (e) {
            reading = Promise.reject(e);
        }
        if (!reading) {
            done(0);
            return;
        }
        reading
            .then((items) => done(items.length ? this.glue.add({ items }) : 0))
            .catch((e) => {
                this.glue.log(1, `kompoz: the clipboard wasn't read: ${(e && e.message) || e}`);
                done(0);
            });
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
            web_set_language: (p, l) => {
                const tag = s(p, l);
                if (tag && document.documentElement.lang !== tag) document.documentElement.lang = tag;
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
            // (stage 20) the field as the app last told it (its composing span `from`..`to`, -1 none): read by what
            // checks it (`cargo xtask web test`), as a developer's console may
            web_field_state: (p, l, start, end, from, to) => {
                this.fieldState = { text: s(p, l), selection: [start, end], composition: from < 0 ? null : [from, to] };
            },
            web_toolbar_show: (x, y, w, h, items, p, l) => this.toolbarShow(x, y, w, h, items, s(p, l)),
            web_toolbar_hide: () => this.toolbarHide(),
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
            web_keep_awake: (on) => this.keepAwake(on),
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
            web_layer_new: (id) => this.layerNew(id),
            web_layer_set: (id, x, y, w, h, vl, vt, vr, vb, visible) => this.layerSet(id, x, y, w, h, vl, vt, vr, vb, visible),
            web_layer_drop: (id) => this.layerDrop(id),
            web_dynamic_range_high: () =>
                typeof matchMedia === "function" && matchMedia("(dynamic-range: high)").matches ? 1 : 0,
            web_color_gamut_p3: () =>
                typeof matchMedia === "function" && matchMedia("(color-gamut: p3)").matches ? 1 : 0,
        };
        return guarded(glue, imports);
    }
}

// What a call throws is logged, and the call returns 0 (none): a JavaScript exception must not unwind through Rust's
// frames. (The platform's imports, and a KompozR library's part's: `imports` guarded in place.)
export function guarded(glue, imports) {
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

// A KompozR library's part (its JavaScript module's `imports`, as the page loads it: stage 20): the methods of its
// class `part` (their `this` the platform: its records, its schedule, its glue) put on the platform's object, and
// its imports, made by `imports(platform, s)` (`s`: a string of the module's memory), guarded. The platform's part
// comes first among the parts (`glue.platform`).
export function libraryPart(glue, part, imports) {
    const platform = glue.platform;
    if (!platform) throw new Error("kompoz: a library's part before the platform's");
    for (const name of Object.getOwnPropertyNames(part.prototype)) {
        if (name !== "constructor") platform[name] = part.prototype[name];
    }
    const s = (pointer, length) => glue.string(pointer, length);
    return guarded(glue, imports(platform, s));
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
