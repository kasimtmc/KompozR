// KompozR's media session on the web (kompoz-media-session's JavaScript: its web/ module is the Rust side): the
// browser's navigator.mediaSession, a part of the page's glue loaded as the library is linked (`cargo xtask web`).
// Its methods are the web platform's object's (platform.js's), its imports the module's `web_session_*`.

import { libraryPart } from "./platform.js";

class WebMediaSession {
    // ---- The media session: navigator.mediaSession (this library's web/session.rs) --------------------------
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

    // The library's imports (`s`: a string of the module's memory).
    webMediaSessionImports(glue, s) {
        return {
            web_session_show: (tp, tl, ap, al, wp, wl, playing, position, duration) =>
                this.sessionShow(s(tp, tl), s(ap, al), s(wp, wl), !!playing, position, duration),
            web_session_listen: () => this.sessionListen(),
            web_session_clear: () => this.sessionClear(),
            web_session_state: () => glue.hold(this.sessionState()),
            web_session_act: (p, l, value) => this.sessionAct(s(p, l), value),
        };
    }
}

// The library's part of the page's glue (its imports; the platform's part made first).
export function imports(glue) {
    return libraryPart(glue, WebMediaSession, (platform, s) => {
        return platform.webMediaSessionImports(glue, s);
    });
}
