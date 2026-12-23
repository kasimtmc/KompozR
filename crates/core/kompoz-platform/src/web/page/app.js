// A KompozR app's page (kompoz-platform's web/page; `cargo xtask web` serves it with the app's module, app.wasm):
// the module instantiated with the web glue (kompoz.js), the WebGPU device's part (webgpu.js), the web platform's
// (platform.js) and the parts of the KompozR libraries the app links (libraries.js, which `cargo xtask web` writes:
// each library's module, its `imports` after the platform's), the GPUDevice asked for first, then the app's `main`,
// which starts it in the canvas.
//
// With `KOMPOZ_WEB_REPORT=1` in the query (`cargo xtask web test`'s runs) what the app logs, the files it writes
// (a script's screenshots) and its end are sent to the server that served the page: /log, /file, /done. And
// `KOMPOZ_WEB_DRIVE=<frame>:<action>:<arguments>;…` acts on the page as a user would, before the animation frame of
// that number (the app's script's frame, while a script runs): `click:x,y` (a mouse's press and release on the
// canvas, CSS pixels), `key:code,key` (a key pressed and let go where the keyboard's focus is), `type:text` (text
// typed into the focused field's text area, as a phone's keyboard does: its input event), `aria:<file>` (the ARIA
// mirror as a screen reader reads it — each element's role, name, place on the canvas and states, indented by
// depth — written to the file, as the app's files are), `ariaclick:<role>:<name>` (the mirrored element of that role
// whose name begins so activated, as a screen reader does: its click); (stage 20) `touchdown:<role>:<name>:<dx>` and
// `touchup:…` (a finger's press or release on the mirrored element of that role and name, `dx` CSS pixels in from its
// left, halfway down: a long press is the two some frames apart; in Chrome a touch screen's real touch, through the
// server's DevTools connection, elsewhere the script's pointer event), `toolbar:<file>` (the text toolbar as shown: its
// items' texts, written to the file), `toolbarclick:<text>` (its item of that text tapped), `watch` and
// `watched:<file>` (from `watch` on, how often the text area's keyboard attributes and `aria-multiline` were written and it lost the
// focus, written to the file).
//
// (stage 20) What a user does through the browser's own input, asked of the server (`POST /drive`: xtask's drive.rs,
// Chrome's DevTools protocol or Firefox's WebDriver BiDi; one after another, in order, with the files below):
// `ime:compose <text>`, `ime:compose <start> <end> <text>`, `ime:commit <text>`, `ime:cancel` (an input method's
// composition in the focused text area: its composing text with its caret at its end, or at `start`..`end`, UTF-16
// in it; committed as a text; called off), `realkey:<key>` (`ctrl+a`, `ctrl+c`, `ctrl+v`…: a key the browser takes
// as the user's, its shortcuts with it), `realclick:x,y` (a mouse's click on the canvas, CSS pixels),
// `realtoolbarclick:<text>` (the text toolbar's item of that text clicked: a user's gesture, the clipboard read
// within it), `permitclipboard` (the clipboard read and written without asking, as a user allowed it),
// `outsidecopy:<text>` (the text copied by another part of the page, outside the app: a button's click writes it to
// the clipboard, the text area keeping the focus), `field:<file>` (the focused field as the app told the platform
// — its text, selection and the span an input method composes, the underline it draws — written to the file),
// `clipboard:<file>` (the clipboard's text, read, written to the file); and the tab's session: `reload` (the page
// reloaded, `KOMPOZ_WEB_DRIVE_RELOADED`'s actions run after it), `newtab` (the page opened in a new tab, a
// top-level one, `KOMPOZ_WEB_DRIVE_NEWTAB`'s actions run there), `end` (the run ended well, the app left running).
// The files are written once what was asked before them is done and the app had three frames to take it.

import { instantiate } from "./kompoz.js";
import { gpuImports, requestGpu } from "./webgpu.js";
import { platformImports, runApp } from "./platform.js";
import { libraries } from "./libraries.js";

const status = document.getElementById("status");
const report = new URLSearchParams(location.search).get("KOMPOZ_WEB_REPORT") === "1";

let sending = Promise.resolve();
// Sent one after another (the server prints them as they come).
function send(path, body) {
    sending = sending.then(() => fetch(path, { method: "POST", body }).catch(() => {}));
    return sending;
}

function show(text) {
    if (status) {
        status.textContent = text;
        status.style.display = text ? "flex" : "none";
    }
}

async function start() {
    const { glue } = await instantiate(fetch("app.wasm"), {
        parts: [gpuImports, platformImports, ...libraries.map((library) => library.imports)],
        before: [requestGpu],
    });
    if (report) {
        glue.onFrame = drive(glue, driveSpec());
        glue.onLog = (level, text) => send("/log", text);
        glue.onFile = (path, bytes) => send(`/file?path=${encodeURIComponent(path)}`, bytes);
        glue.onAlert = (message) => send("/log", `alert: ${message}`);
        glue.onEnded = (code) => {
            // (what the page says, said to the server too: a run in a browser without WebGPU checks it)
            const text = stopped(glue, code);
            show(text);
            if (text) send("/log", `page: ${text}`);
            send("/done", JSON.stringify({ code }));
        };
    } else {
        glue.onEnded = (code) => show(stopped(glue, code));
    }
    show("");
    runApp(glue);
}

// What the page says when the app ends (nothing when it ended well): why, where the browser has no WebGPU, which
// KompozR draws with (Safari before 26, WebKit on Linux, a browser with it turned off) — the app can't start there.
function stopped(glue, code) {
    if (code === 0) return "";
    const why = glue.page.get("gpu.unavailable");
    if (why) return `This browser can't show this app: it has no WebGPU, which the app draws with (${why}).`;
    return `The app stopped (${code}): see the console.`;
}

// The actions this load of the page runs: `KOMPOZ_WEB_DRIVE`'s, `KOMPOZ_WEB_DRIVE_RELOADED`'s once `reload` reloaded
// it (the tab's sessionStorage says so), `KOMPOZ_WEB_DRIVE_NEWTAB`'s in the tab `newtab` opened.
function driveSpec() {
    const query = new URLSearchParams(location.search);
    let reloaded = false;
    try {
        reloaded = sessionStorage.getItem(RELOADED) === "1";
    } catch {}
    const which = query.get("KOMPOZ_WEB_TAB") === "new" ? "_NEWTAB" : reloaded ? "_RELOADED" : "";
    return query.get(`KOMPOZ_WEB_DRIVE${which}`) || "";
}

const RELOADED = "kompoz-web-test:reloaded";

// Done after what was asked before it, once the app had three frames to take it (its turns are frames').
function after(what) {
    const frames = (n) => new Promise((resolve) => (n ? requestAnimationFrame(() => frames(n - 1).then(resolve)) : resolve()));
    sending = sending.then(() => frames(3)).then(what).catch((e) => fetch("/log", { method: "POST", body: `drive: ${e}` }));
    return sending;
}

// Asked of the server: done through the browser's own input (xtask's drive.rs), in order.
function driveBrowser(line) {
    sending = sending.then(() =>
        fetch("/drive", { method: "POST", body: line })
            .then(async (r) => {
                if (r.status !== 204) await fetch("/log", { method: "POST", body: `drive: ${line}: ${r.status} ${await r.text()}` });
            })
            .catch((e) => fetch("/log", { method: "POST", body: `drive: ${line}: ${e}` })),
    );
}

// The driver of `KOMPOZ_WEB_DRIVE`'s actions: a function of the frame's number.
function drive(glue, spec) {
    const actions = spec
        .split(";")
        .map((a) => a.trim())
        .filter(Boolean)
        .map((a) => {
            const [frame, kind, ...rest] = a.split(":");
            return { frame: Number(frame), kind, args: rest.join(":") };
        });
    return (frame) => {
        for (const a of actions.filter((a) => a.frame === frame)) {
            const canvas = glue.page.get("kompoz.canvas");
            const area = glue.platform.textArea;
            if (a.kind === "click") {
                const [x, y] = a.args.split(",").map(Number);
                const r = canvas.getBoundingClientRect();
                const at = { clientX: r.left + x, clientY: r.top + y, bubbles: true, pointerId: 1, pointerType: "mouse", isPrimary: true };
                canvas.dispatchEvent(new PointerEvent("pointerdown", { ...at, button: 0, buttons: 1, pressure: 0.5 }));
                canvas.dispatchEvent(new PointerEvent("pointerup", { ...at, button: 0, buttons: 0 }));
            } else if (a.kind === "key") {
                const [code, key] = a.args.split(",");
                const target = document.activeElement || canvas;
                for (const type of ["keydown", "keyup"]) target.dispatchEvent(new KeyboardEvent(type, { code, key, bubbles: true, cancelable: true }));
            } else if (a.kind === "aria") {
                send(`/file?path=${encodeURIComponent(a.args)}`, ariaDump(glue));
            } else if (a.kind === "ariaclick") {
                const [role, ...rest] = a.args.split(":");
                const name = rest.join(":");
                // (The nodes' elements, then the buttons of their custom actions.)
                const m = glue.platform.aria;
                const nodes = m ? [...m.nodes.values(), ...m.root.querySelectorAll("[data-kz-action]")] : [];
                const el = nodes.find((n) => n.getAttribute("role") === role && nameOf(n).startsWith(name));
                if (el) el.click();
                else send("/log", `ariaclick: no ${role} "${name}" in the mirror`);
            } else if (a.kind === "type") {
                const start = area.selectionStart;
                area.setRangeText(a.args, start, area.selectionEnd, "end");
                area.dispatchEvent(new InputEvent("input", { data: a.args, inputType: "insertText", bubbles: true }));
            } else if (a.kind === "touchdown" || a.kind === "touchup") {
                const [role, name, dx] = a.args.split(":");
                const m = glue.platform.aria;
                // (a field typed into is its text area's: its element the one that owns it)
                const owned = (n) => n.getAttribute("aria-owns") && document.getElementById(n.getAttribute("aria-owns"));
                const named = (n) =>
                    (n.getAttribute("role") === role && nameOf(n).startsWith(name)) ||
                    (role === "textbox" && owned(n) && (owned(n).getAttribute("aria-label") || "").startsWith(name));
                const el = m && [...m.nodes.values()].find(named);
                if (!el) {
                    send("/log", `${a.kind}: no ${role} "${name}" in the mirror`);
                    continue;
                }
                const r = el.getBoundingClientRect();
                const at = { clientX: r.left + Number(dx), clientY: r.top + r.height / 2, bubbles: true, pointerId: 9, pointerType: "touch", isPrimary: true };
                const down = a.kind === "touchdown";
                // (In Chrome a touch screen's own touch, the browser's gestures with it — a long press, the context
                // menu at its end, what they do to the focus —, sent by the server (xtask's devtools.rs); elsewhere
                // the script's pointer event. One after another, in order.)
                const body = down ? `start ${at.clientX} ${at.clientY}` : "end";
                const own = () => canvas.dispatchEvent(new PointerEvent(down ? "pointerdown" : "pointerup", { ...at, button: 0, buttons: down ? 1 : 0, pressure: down ? 0.5 : 0 }));
                sending = sending.then(() =>
                    fetch("/touch", { method: "POST", body })
                        .then((r) => r.status === 204)
                        .catch(() => false)
                        .then((real) => {
                            if (!real) own();
                            if (down) send("/log", `${a.kind}: ${real ? "the browser's touch" : "the script's pointer event"}`);
                        }),
                );
            } else if (a.kind === "toolbar") {
                const bar = document.getElementById("kompoz-toolbar");
                const shown = bar && bar.style.display !== "none";
                const items = shown ? [...bar.querySelectorAll("button")].map((b) => b.textContent) : [];
                send(`/file?path=${encodeURIComponent(a.args)}`, `toolbar ${shown ? "shown" : "hidden"}: ${items.join(" | ")}\n`);
            } else if (a.kind === "toolbarclick") {
                const bar = document.getElementById("kompoz-toolbar");
                const b = bar && [...bar.querySelectorAll("button")].find((b) => b.textContent === a.args);
                if (!b) {
                    send("/log", `toolbarclick: no "${a.args}" in the toolbar`);
                    continue;
                }
                // (A script's tap isn't the user's: the browser would ask before the clipboard is read — a prompt
                // nobody answers here —, so it refuses as without the permission; the copy the app makes is its own.)
                const refused = () => Promise.reject(new Error("the script's tap may not read the clipboard"));
                Object.defineProperty(navigator, "clipboard", { value: { read: refused, readText: refused }, configurable: true });
                try {
                    b.click();
                } finally {
                    delete navigator.clipboard;
                }
            } else if (a.kind === "ime") {
                driveBrowser(a.args);
            } else if (a.kind === "realkey") {
                driveBrowser(`key ${a.args}`);
            } else if (a.kind === "realclick") {
                const [x, y] = a.args.split(",").map(Number);
                const r = canvas.getBoundingClientRect();
                driveBrowser(`click ${r.left + x} ${r.top + y}`);
            } else if (a.kind === "realtoolbarclick") {
                // (where the item is once what was asked before is done: the toolbar shown by then)
                sending = sending.then(() => {
                    const bar = document.getElementById("kompoz-toolbar");
                    const b = bar && bar.style.display !== "none" && [...bar.querySelectorAll("button")].find((b) => b.textContent === a.args);
                    if (!b) return fetch("/log", { method: "POST", body: `realtoolbarclick: no "${a.args}" in the toolbar` });
                    const r = b.getBoundingClientRect();
                    driveBrowser(`click ${r.left + r.width / 2} ${r.top + r.height / 2}`);
                });
            } else if (a.kind === "permitclipboard") {
                driveBrowser(`permit-clipboard ${location.origin}`);
            } else if (a.kind === "outsidecopy") {
                // (another part of the page's: a button beside the canvas, which keeps the focus where it is — its
                // press called off — and copies on its click, a user's gesture)
                const b = document.createElement("button");
                b.textContent = "copy";
                b.style.cssText = "position:fixed;left:900px;top:20px;width:60px;height:30px;z-index:10";
                b.addEventListener("mousedown", (e) => e.preventDefault());
                b.addEventListener("pointerdown", (e) => e.preventDefault());
                b.addEventListener("click", () => {
                    b.copied = navigator.clipboard.writeText(a.args).catch((e) => fetch("/log", { method: "POST", body: `outsidecopy: ${e}` }));
                });
                document.body.appendChild(b);
                driveBrowser("click 930 35");
                sending = sending.then(() => b.copied).then(() => b.remove());
            } else if (a.kind === "field") {
                after(() => {
                    const f = glue.platform.fieldState;
                    const text = f
                        ? `text="${f.text}" selection=${f.selection.join(",")} composition=${f.composition ? f.composition.join(",") : "none"}\n`
                        : "(no field)\n";
                    return fetch(`/file?path=${encodeURIComponent(a.args)}`, { method: "POST", body: text });
                });
            } else if (a.kind === "clipboard") {
                after(() =>
                    navigator.clipboard
                        .readText()
                        .then((t) => `clipboard: "${t}"\n`, (e) => `clipboard not read: ${e}\n`)
                        .then((text) => fetch(`/file?path=${encodeURIComponent(a.args)}`, { method: "POST", body: text })),
                );
            } else if (a.kind === "reload") {
                after(() => {
                    sessionStorage.setItem(RELOADED, "1");
                    location.reload();
                });
            } else if (a.kind === "newtab") {
                const url = new URL(location.href);
                url.searchParams.set("KOMPOZ_WEB_TAB", "new");
                driveBrowser(`newtab ${url.href}`);
            } else if (a.kind === "end") {
                after(() => fetch("/done", { method: "POST", body: JSON.stringify({ code: 0 }) }));
            } else if (a.kind === "watch") {
                // (what the text area is put through from now on: its keyboard's attributes written, the focus lost)
                const watched = (glue.watched = { writes: 0, blurs: 0 });
                const observer = new MutationObserver((records) => (watched.writes += records.length));
                for (const surface of glue.platform.surfaces) {
                    observer.observe(surface, { attributes: true, attributeFilter: ["inputmode", "enterkeyhint", "autocapitalize", "autocorrect", "spellcheck", "aria-multiline"] });
                    surface.addEventListener("blur", () => watched.blurs++);
                }
                watched.observer = observer;
            } else if (a.kind === "watched") {
                const w = glue.watched || { writes: -1, blurs: -1 };
                if (w.observer) w.writes += w.observer.takeRecords().length;
                send(`/file?path=${encodeURIComponent(a.args)}`, `attribute writes: ${w.writes}\nblurs: ${w.blurs}\n`);
            }
        }
    };
}

// A mirrored element's name: its `aria-label`, else its own text.
function nameOf(el) {
    if (!el._kz) return el.getAttribute("aria-label") ?? el.textContent;
    return el.getAttribute("aria-label") ?? (el._kz.text ? el._kz.text.textContent : "");
}

// The ARIA mirror as a screen reader reads it: a line an element (its role, name, place and size on the canvas,
// its ARIA states, `focused` where the keyboard's focus is), its children indented under it; a linked field's text
// area (or password input) under its element; then what the live regions say.
function ariaDump(glue) {
    const m = glue.platform.aria;
    if (!m) return "(no mirror)\n";
    const canvas = glue.page.get("kompoz.canvas").getBoundingClientRect();
    const lines = [];
    const walk = (parent, depth) => {
        const indent = "  ".repeat(depth);
        for (const el of parent.children) {
            if (el._kzActions) {
                for (const b of el.children) lines.push(`${indent}button "${b.textContent}" (custom action)`);
                continue;
            }
            if (!el._kz) continue;
            const r = el.getBoundingClientRect();
            const states = [...el.attributes]
                .filter((a) => a.name.startsWith("aria-") && a.name !== "aria-label" && a.name !== "aria-owns")
                .map((a) => `${a.name}=${a.value}`);
            if (document.activeElement === el) states.push("focused");
            const place = `@${Math.round(r.left - canvas.left)},${Math.round(r.top - canvas.top)} ${Math.round(r.width)}x${Math.round(r.height)}`;
            lines.push(`${indent}${el.getAttribute("role") || "-"} "${nameOf(el)}" ${place}${states.length ? ` ${states.join(" ")}` : ""}`);
            const owned = el.getAttribute("aria-owns") && document.getElementById(el.getAttribute("aria-owns"));
            if (owned) {
                const value = owned.type === "password" ? "•".repeat(owned.value.length) : owned.value;
                const focused = document.activeElement === owned ? " focused" : "";
                const kind = owned.type === "password" ? "password input" : "text area";
                lines.push(`${indent}  textbox "${owned.getAttribute("aria-label") || ""}" value="${value}" (${kind})${focused}`);
            }
            walk(el, depth + 1);
        }
    };
    walk(m.root, 0);
    lines.push(`polite: ${m.polite.textContent}`, `assertive: ${m.assertive.textContent}`);
    return `${lines.join("\n")}\n`;
}

start().catch((e) => {
    const text = `The app couldn't start: ${(e && e.message) || e}`;
    show(text);
    console.error(e);
    if (report) send("/log", text).then(() => send("/done", JSON.stringify({ code: 2 })));
});
