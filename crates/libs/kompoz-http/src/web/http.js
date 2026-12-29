// KompozR's HTTP client on the web (kompoz-http's JavaScript: its web/ module is the Rust side): each call a
// `fetch` with an AbortController of its own. A part of the page's glue, loaded as the library is linked (`cargo
// xtask web`: the crate's `package.metadata.kompoz.web`). Its imports are the module's `web_http_*`.
//
// What a call does comes back as `http` records (the call's id, what, the rest): head (its status, reason, URL and
// headers held until the module takes them), data (a part of the body held, read as the module asked for it), end,
// error (why: `insecure` and the URL, `aborted`, else the browser's message).
//
// Cookies are the browser's (it hides `Set-Cookie` from scripts and drops a script's `Cookie` header): a call's
// `credentials` says whether they go with it.

import { libraryPart } from "./platform.js";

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
        return platform.webHttpImports(glue, s);
    });
}
