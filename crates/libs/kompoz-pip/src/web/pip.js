// KompozR's picture-in-picture on the web (kompoz-pip's JavaScript: its web/ module is the Rust side): a part of the
// page's glue, loaded as the library is linked (`cargo xtask web`: the crate's `package.metadata.kompoz.web`; the
// page's libraries.js lists it). Document Picture-in-Picture (Chromium's): the canvas, its typing surfaces and its
// ARIA mirror moved into the browser's picture-in-picture window and back. Its imports are the module's
// `web_pip_enter`, `web_pip_leave`, `web_pip_auto` and `web_pip_supported`; the platform's `pipWindow` (null: none)
// is what the page's frames, focus and state read.

import { libraryPart } from "./platform.js";

class WebPip {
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

    // The library's imports.
    webPipImports() {
        return {
            web_pip_enter: (w, h) => this.pipEnter(w, h),
            web_pip_leave: () => this.pipLeave(),
            web_pip_auto: (w, h) => this.pipAutoEnter(w, h),
            web_pip_supported: () => (this.pipSupported() ? 1 : 0),
        };
    }
}

// The library's part of the page's glue (its imports; the platform's part made first).
export function imports(glue) {
    return libraryPart(glue, WebPip, (platform) => platform.webPipImports());
}
