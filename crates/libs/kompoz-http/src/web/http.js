// KompozR's HTTP client on the web (kompoz-http's JavaScript: its web/ module is the Rust side): each call a
// `fetch` with an AbortController of its own. A part of the page's glue, loaded as the library is linked (`cargo
// xtask web`: the crate's `package.metadata.kompoz.web`). Its imports are the module's `web_http_*`.
//
// What a call does comes back as `http` records (the call's id, what, the rest): head (its status, reason, URL and
// headers held until the module takes them), data (a part of the body held, read as the module asked for it), end,
// error (why: `insecure` and the URL, `aborted`, else the browser's message).
//
// Its WebSockets are the browser's `WebSocket`: `ws` records (the socket's id, what, the rest): open (the subprotocol
// chosen), message (`text` or `binary`; its bytes held, in order, until the module takes them), close (the code, the
// reason, whether it was clean), failed (the constructor's error). Their imports are the module's `web_ws_*`.
// Cookies are the browser's (it hides `Set-Cookie` from scripts and drops a script's `Cookie` header): a call's
// `credentials` says whether they go with it.

import { encoded, libraryPart } from "./platform.js";

class WebHttp {
    httpStart(id, method, url, headerText, body, follow, credentials) {
        const controller = new AbortController();
        const call = { controller, reader: null, held: null, reading: false };
        this.httpCalls.set(id, call);
        const headers = new Headers();
        for (const line of headerText.split("\n")) {
            const tab = line.indexOf("\t");
            if (tab > 0) {
                try {
                    headers.append(line.substring(0, tab), line.substring(tab + 1));
                } catch {
                    // (a header the browser keeps for itself: User-Agent in some, Content-Length)
                }
            }
        }
        const failed = (e) => {
            if (!this.httpCalls.has(id)) return;
            this.httpCalls.delete(id);
            const aborted = e && e.name === "AbortError";
            this.record("http", id, "error", aborted ? "aborted" : `${e}`);
        };
        fetch(url, {
            method,
            headers,
            body: body === null ? undefined : body,
            redirect: follow ? "follow" : "manual",
            // (the browser's cookies and credentials: HttpCookies' RequestCredentials, Fetch's own default unless set)
            credentials,
            signal: controller.signal,
            cache: "no-store",
        })
            .then((r) => {
                if (!this.httpCalls.has(id)) return;
                if (r.type === "opaqueredirect") {
                    this.httpCalls.delete(id);
                    this.record("http", id, "error", "a redirect the browser didn't follow: it shows the page none of it");
                    return;
                }
                const lines = [`${r.status}`, r.statusText || "", r.url || url];
                r.headers.forEach((value, name) => lines.push(`${name}\t${value}`));
                call.reader = r.body ? r.body.getReader() : null;
                call.held = new TextEncoder().encode(lines.join("\n"));
                this.record("http", id, "head");
            })
            .catch(failed);
    }

    // The next part of a call's body, read as the module asks (a `data` record each, `end` after the last).
    httpRead(id) {
        const call = this.httpCalls.get(id);
        if (!call || call.reading) return;
        if (!call.reader) {
            this.httpCalls.delete(id);
            this.record("http", id, "end");
            return;
        }
        call.reading = true;
        call.reader
            .read()
            .then(({ done, value }) => {
                call.reading = false;
                if (!this.httpCalls.has(id)) return;
                if (done) {
                    this.httpCalls.delete(id);
                    this.record("http", id, "end");
                } else {
                    call.held = value;
                    this.record("http", id, "data");
                }
            })
            .catch((e) => {
                call.reading = false;
                if (!this.httpCalls.has(id)) return;
                this.httpCalls.delete(id);
                this.record("http", id, "error", e && e.name === "AbortError" ? "aborted" : `${e}`);
            });
    }

    // A WebSocket opened as socket `id` (its subprotocols a line each): its events as `ws` records.
    wsOpen(id, url, protocolText) {
        let ws;
        try {
            ws = new WebSocket(url, protocolText ? protocolText.split("\n") : []);
        } catch (e) {
            this.record("ws", id, "failed", encoded(`${e}`));
            return;
        }
        ws.binaryType = "arraybuffer";
        const socket = { ws, held: [], closed: false };
        this.wsSockets.set(id, socket);
        ws.onopen = () => {
            if (this.wsSockets.get(id) === socket) this.record("ws", id, "open", encoded(ws.protocol || ""));
        };
        ws.onmessage = (e) => {
            if (this.wsSockets.get(id) !== socket) return;
            const text = typeof e.data === "string";
            socket.held.push(text ? new TextEncoder().encode(e.data) : new Uint8Array(e.data));
            this.record("ws", id, "message", text ? "text" : "binary");
        };
        ws.onclose = (e) => {
            if (this.wsSockets.get(id) !== socket) return;
            socket.closed = true;
            if (socket.held.length === 0) this.wsSockets.delete(id);
            this.record("ws", id, "close", `${e.code}`, encoded(e.reason || ""), e.wasClean ? "1" : "0");
        };
        // (a close event follows an error, with its code)
        ws.onerror = () => {};
    }

    // Socket `id` closed with `code` and `reason` (a code the browser refuses — it takes 1000 and 3000–4999 — sent
    // as 1000).
    wsClose(id, code, reason) {
        const socket = this.wsSockets.get(id);
        if (!socket || socket.closed) return;
        try {
            socket.ws.close(code, reason);
        } catch {
            socket.ws.close(1000, reason);
        }
    }

    // The WebSockets' imports.
    webSocketImports(glue, s) {
        return {
            web_ws_open: (id, up, ul, pp, pl) => this.wsOpen(id, s(up, ul), s(pp, pl)),
            web_ws_send: (id, binary, dp, dl) => {
                const socket = this.wsSockets.get(id);
                if (socket && socket.ws.readyState === WebSocket.OPEN) {
                    socket.ws.send(binary ? glue.view(dp, dl).slice() : s(dp, dl));
                }
            },
            web_ws_close: (id, code, rp, rl) => this.wsClose(id, code, s(rp, rl)),
            // The socket's next message, handed over once.
            web_ws_take: (id) => {
                const socket = this.wsSockets.get(id);
                const held = socket && socket.held.length > 0 ? socket.held.shift() : null;
                if (socket && socket.closed && socket.held.length === 0) this.wsSockets.delete(id);
                return glue.hold(held);
            },
            web_ws_abort: (id) => {
                const socket = this.wsSockets.get(id);
                this.wsSockets.delete(id);
                if (socket && !socket.closed) socket.ws.close();
            },
        };
    }

    // The library's imports (`s`: a string of the module's memory).
    webHttpImports(glue, s) {
        return {
            web_http_start: (id, mp, ml, up, ul, hp, hl, bp, bl, hasBody, follow, credentials) =>
                this.httpStart(
                    id,
                    s(mp, ml),
                    s(up, ul),
                    s(hp, hl),
                    hasBody ? glue.view(bp, bl).slice() : null,
                    !!follow,
                    ["same-origin", "omit", "include"][credentials] || "same-origin",
                ),
            // `length` random bytes written at `pointer` (Auth's digest's client nonce): 1, or 0 without the Web
            // Crypto API. (getRandomValues refuses a shared memory's view, so a copy of its own is filled.)
            web_http_random: (pointer, length) => {
                if (!globalThis.crypto || !globalThis.crypto.getRandomValues) return 0;
                const bytes = new Uint8Array(length);
                globalThis.crypto.getRandomValues(bytes);
                glue.view(pointer, length).set(bytes);
                return 1;
            },
            web_http_read: (id) => this.httpRead(id),
            // What the call's last record left held (its head, its part), handed over once.
            web_http_take: (id) => {
                const call = this.httpCalls.get(id);
                const held = call ? call.held : null;
                if (call) call.held = null;
                return glue.hold(held);
            },
            web_http_cancel: (id) => {
                const call = this.httpCalls.get(id);
                this.httpCalls.delete(id);
                if (call) {
                    if (call.reader) call.reader.cancel().catch(() => {});
                    call.controller.abort();
                }
            },
        };
    }
}

// The library's part of the page's glue (its imports; the platform's part made first).
export function imports(glue) {
    return libraryPart(glue, WebHttp, (platform, s) => {
        platform.httpCalls = new Map();
        platform.wsSockets = new Map();
        return { ...platform.webHttpImports(glue, s), ...platform.webSocketImports(glue, s) };
    });
}
