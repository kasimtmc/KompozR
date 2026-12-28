// KompozR's notifications on the web (kompoz-notifications' JavaScript: its web/ module is the Rust side): the
// Notification API, a part of the page's glue loaded as the library is linked (`cargo xtask web`: the crate's
// `package.metadata.kompoz.web`; the page's libraries.js lists it). Its methods are the web platform's object's
// (platform.js's: its records — `notification`, a notification clicked; `notifypermission`, the permission's answer),
// its imports the module's `web_notify*`.

import { libraryPart } from "./platform.js";

class WebNotificationsPart {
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

    // (stage 20) The app's icon on the web: the page's (its `<link rel="icon">`), where it has one.
    pageIcon() {
        const link = typeof document !== "undefined" && document.querySelector('link[rel~="icon"]');
        return (link && link.href) || "";
    }

    // `icon`: the notification's own picture (a data: URL), else the page's icon.
    notify(id, title, body, silent, icon) {
        if (this.notifyPermission() !== 1) return;
        this.notifier().show(id, title, body, !silent, icon || this.pageIcon());
    }

    // The library's imports (`s`: a string of the module's memory).
    webNotificationsImports(s) {
        return {
            web_notify: (id, tp, tl, bp, bl, silent, ip, il) => this.notify(id, s(tp, tl), s(bp, bl), silent, s(ip, il)),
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
        };
    }
}

// (stage 19) The app's notifications as the page shows them: the Notification API's, by the app's id (each under the
// tag `kompoz-<id>`, so that one shown again replaces the one there). No buttons (only a service worker's
// notifications have actions) and no progress bar: the progress is the text's, each update a notification shown again
// under the tag, silently (`renotify: false`: replaced in place, without a sound or a banner of its own; Chrome on
// Windows puts it in the notification center without popping it up). Only a first showing (where the app asks:
// `loud`) is told to the user. (stage 20) Its `icon`: the notification's own picture, else the page's icon (none:
// the browser's own).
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

    // Notification `id` shown with `title`, `body` and `icon` (a URL; empty: none); `loud`: told to the user (a first
    // showing), else in place of the one there, silently.
    show(id, title, body, loud, icon = "") {
        const it = this.of(id);
        // (shown again after its end: kept)
        this.clearTimer(it.closing);
        it.closing = 0;
        it.ending = false;
        it.pending = { title, body, icon, loud: loud || !!(it.pending && it.pending.loud) };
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
                const options = { body: p.body, tag: `kompoz-${id}`, silent: !p.loud, renotify: false };
                if (p.icon) options.icon = p.icon;
                const n = this.create(p.title, options);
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

// The library's part of the page's glue (its imports; the platform's part made first).
export function imports(glue) {
    return libraryPart(glue, WebNotificationsPart, (platform, s) => platform.webNotificationsImports(s));
}
