// KompozR's WebView on the web (kompoz-webview's JavaScript: its web/ module is the Rust side): an <iframe> each, laid
// over the canvas. A part of the page's glue, loaded as the library is linked (`cargo xtask web`: the crate's
// `package.metadata.kompoz.web`; the page's libraries.js lists it). Its methods are the web platform's object's
// (platform.js's: `this` is it — its records, its canvas, its glue), its imports the module's `web_frame_*` and the
// app's origin's cookies (`web_cookies`, `web_cookie_set`). What the iframes tell comes back as `webview` records (the
// frame's id, what, the rest), which the library's record handler takes.

import { encoded, libraryPart } from "./platform.js";

class WebViewFrames {
    // ---- WebViews: an <iframe> each, laid over the canvas (this library's web/mod.rs) ----------------------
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
        const url = WebViewFrames.frameAt(entry);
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
        const near = (i) => !grew && f.entries[i] && url !== null && WebViewFrames.frameAt(f.entries[i]) === url;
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
            const url = WebViewFrames.frameAt(entry);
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

    webViewImports(glue, s) {
        return {
            web_frame_new: (id) => this.frameNew(id),
            web_frame_drop: (id) => this.frameDrop(id),
            web_frame_set: (id, x, y, w, h, vl, vt, vr, vb, visible) => this.frameSet(id, x, y, w, h, vl, vt, vr, vb, visible),
            web_frame_load: (id, kind, ap, al, bp, bl) => this.frameLoad(id, kind, s(ap, al), s(bp, bl)),
            web_frame_go: (id, what) => this.frameGo(id, what),
            web_frame_eval: (id, p, l, callback) => this.frameEval(id, s(p, l), callback),
            web_frame_option: (id, np, nl, vp, vl) => this.frameOption(id, s(np, nl), s(vp, vl)),
            web_frame_state: (id) => glue.hold(this.frameState(id)),
            web_frame_scroll: (id) => glue.hold(this.frameScroll(id)),
            web_cookies: () => glue.hold(this.cookies()),
            web_cookie_set: (p, l) => {
                document.cookie = s(p, l);
            },
        };
    }
}

// The library's part of the page's glue (its imports; the platform's part made first).
export function imports(glue) {
    return libraryPart(glue, WebViewFrames, (platform, s) => platform.webViewImports(glue, s));
}
