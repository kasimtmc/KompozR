// (stage 19) `cargo xtask web notifications-check` (and `web test`'s first step): the page's notifications
// (kompoz-notifications' notifications.js's WebNotifications) driven with a clock, timers and a Notification of the
// check's own, in a headless browser: what the Notification API would be given, and when. What a system then shows of it isn't checked here.
// The fakes do what Chrome was seen doing (headless, its notifications going to a notification server of a private
// D-Bus): a notification shown under the tag of one still shown replaces it, the replaced one told `close`; closing
// one already replaced does nothing. And the page's turns while it is hidden: Chrome runs no animation frames then
// and fires the page's own timers on whole seconds only (ten of 100 ms one after another took 9.2 s), a worker's as
// they are due (1.0 s): the app's coroutines (a progressing notification's steps) must go on, woken on time.
import { platformImports } from "./platform.js";
import { WebNotifications } from "./notifications.js";

const failures = [];
let now = 0;
let next = 1;
const timers = new Map();
const made = [];
const clicks = [];
const web = new WebNotifications({
    create: (title, options) => {
        const n = {
            title,
            ...options,
            closed: false,
            close() {
                if (this.closed) return;
                this.closed = true;
                if (this.onclose) this.onclose();
            },
        };
        // (one still shown under its tag replaced: told `close`, as Chrome tells it)
        for (const old of made) if (!old.closed && old.tag === n.tag) old.close();
        made.push(n);
        return n;
    },
    clicked: (id) => clicks.push(id),
    now: () => now,
    setTimer: (f, ms) => {
        const t = next++;
        timers.set(t, { at: now + ms, f });
        return t;
    },
    clearTimer: (t) => timers.delete(t),
});

// The clock moved on by `ms`, the timers due run in their order.
function advance(ms) {
    const until = now + ms;
    for (;;) {
        let first = null;
        for (const [t, v] of timers) if (v.at <= until && (!first || v.at < first[1].at)) first = [t, v];
        if (!first) break;
        timers.delete(first[0]);
        now = first[1].at;
        first[1].f();
    }
    now = until;
}

function expect(what, got, wanted) {
    const g = JSON.stringify(got);
    const w = JSON.stringify(wanted);
    if (g !== w) failures.push(`${what}: ${g}, not ${w}`);
}

// The showcase's progressing notification: a step every 400 ms, 0% to 100%, then taken away.
for (let i = 0; i <= 10; i++) {
    web.show(2, "Eşitleniyor", `Fotoğraflar\n${i * 10}%`, i === 0);
    advance(400);
}
web.close(2);
expect("the progress: shown", made.map((n) => n.body.split("\n")[1]), ["0%", "20%", "40%", "70%", "90%"]);
expect("the progress: tags", made.length && made.every((n) => n.tag === "kompoz-2" && n.renotify === false), true);
expect("the progress: silent", made.map((n) => n.silent), [false, true, true, true, true]);
expect("the progress: closed", made.map((n) => n.closed), [true, true, true, true, true]);
advance(5000);
expect("the progress: nothing after its close", made.length, 5);

// Its last step always lands (none taken away): 100% a second after 90%.
made.length = 0;
for (let i = 0; i <= 10; i++) {
    web.show(4, "Eşitleniyor", `${i * 10}%`, i === 0);
    advance(400);
}
advance(1000);
expect("the last step", made.map((n) => n.body).slice(-1), ["100%"]);
web.close(4);

// A long job begun and ended in one turn (the page's thread's): one loud notification with where it ended, left
// shown 4 s.
made.length = 0;
web.show(3, "Dosyalar kopyalanıyor", "Hazırlanıyor", true);
web.show(3, "Dosyalar kopyalanıyor", "Hazırlanıyor\n0%", false);
web.show(3, "Dosyalar kopyalanıyor", "Dosya 120 / 120\n100%", false);
web.end(3);
advance(0);
expect("the job: shown", made.map((n) => [n.body, n.silent]), [["Dosya 120 / 120\n100%", false]]);
advance(3999);
expect("the job: still shown", made[0].closed, false);
advance(1);
expect("the job: closed after 4 s", made[0].closed, true);

// A job's end whose last update waits for its interval: shown, then closed 4 s later.
made.length = 0;
web.show(6, "İş", "0%", true);
advance(100);
web.show(6, "İş", "100%", false);
web.end(6);
advance(900);
// (the first replaced by the second: closed by the browser)
expect("the job's last update", made.map((n) => [n.body, n.closed]), [["0%", true], ["100%", false]]);
advance(4000);
expect("the job's end", made.map((n) => n.closed), [true, true]);

// Shown again after its end: kept.
made.length = 0;
web.show(7, "İş", "bitti", true);
advance(0);
web.end(7);
advance(2000);
web.show(7, "İş", "yeniden", false);
advance(10000);
expect("shown again after its end", made.map((n) => [n.body, n.closed]), [["bitti", true], ["yeniden", false]]);
web.close(7);

// Taken away before the browser showed it: nothing shown; every one the page made closed (the one replaced too).
made.length = 0;
web.show(5, "A", "a", true);
web.close(5);
advance(2000);
expect("closed before shown", made.length, 0);
web.show(5, "A", "a", true);
advance(1500);
web.show(5, "A", "b", false);
advance(0);
web.close(5);
expect("every one closed", made.map((n) => n.closed), [true, true]);

// A click told by its id.
made.length = 0;
web.show(9, "T", "t", true);
advance(0);
made[0].onclick();
expect("a click", clicks, [9]);
web.close(9);

// (stage 20) Its icon (its own picture, else the page's icon) handed to the Notification API; none without one.
made.length = 0;
web.show(10, "Ali", "Merhaba", true, "data:image/png;base64,iVBORw0KGgo=");
advance(0);
web.show(11, "Bitti", "", true, "");
advance(0);
expect("an icon", made.map((n) => n.icon), ["data:image/png;base64,iVBORw0KGgo=", undefined]);
web.close(10);
web.close(11);

// The page hidden (its tab in the background): the app's turns go on, each as its next timer is due. The module is
// the check's: at each turn without a frame it asks to be woken in 100 ms, as the app does while a coroutine's
// delay of 100 ms waits (ten of them: a second); the page's own timers fire on whole seconds, a worker's when due.
{
    const realSetTimeout = globalThis.setTimeout;
    const realClearTimeout = globalThis.clearTimeout;
    const realWorker = globalThis.Worker;
    const realBlob = globalThis.Blob;
    const blobs = new Map();
    const pageTimer = (f, ms) => {
        // (hidden: on the next whole second, as Chrome aligns a hidden page's timers)
        const due = Math.ceil((now + Math.max(0, ms || 0)) / 1000) * 1000;
        const t = next++;
        timers.set(t, { at: Math.max(due, now), f });
        return t;
    };
    const clearPageTimer = (t) => timers.delete(t);
    globalThis.setTimeout = pageTimer;
    globalThis.clearTimeout = clearPageTimer;
    globalThis.Blob = class extends realBlob {
        constructor(parts, options) {
            super(parts, options);
            this.code = parts.join("");
        }
    };
    const createObjectURL = URL.createObjectURL;
    URL.createObjectURL = (blob) => {
        const url = createObjectURL.call(URL, blob);
        blobs.set(url, blob.code);
        return url;
    };
    // (a worker running its code with timers of the clock's, not slowed; its messages come as they are posted)
    globalThis.Worker = class {
        constructor(url) {
            const code = blobs.get(url);
            const worker = this;
            const run = new Function(
                "setTimeout",
                "clearTimeout",
                "postMessage",
                `let onmessage; ${code}; return onmessage;`,
            );
            this.receive = run(
                (f, ms) => {
                    const t = next++;
                    timers.set(t, { at: now + Math.max(0, ms || 0), f });
                    return t;
                },
                clearPageTimer,
                (data) => worker.onmessage && worker.onmessage({ data }),
            );
        }
        postMessage(data) {
            this.receive({ data });
        }
        terminate() {}
    };
    Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "hidden" });
    const turns = [];
    let imports;
    const glue = {
        page: new Map(),
        log: () => {},
        instance: {
            exports: {
                kompoz_web_turn: (frame) => {
                    turns.push([frame, now]);
                    if (!frame && turns.length < 10) imports.web_wake_in(100);
                },
            },
        },
    };
    imports = platformImports(glue);
    const start = now;
    imports.web_wake_in(100);
    advance(1500);
    const hidden = turns.filter(([frame]) => !frame);
    expect("hidden: ten turns, 100 ms apart", hidden.map(([, at]) => at - start), [100, 200, 300, 400, 500, 600, 700, 800, 900, 1000]);
    expect("hidden: no frame", turns.length, hidden.length);
    glue.platform.end(0);
    delete document.visibilityState;
    URL.createObjectURL = createObjectURL;
    Object.assign(globalThis, { setTimeout: realSetTimeout, clearTimeout: realClearTimeout, Worker: realWorker, Blob: realBlob });
}

const text = failures.length ? `notifications check: failed:\n${failures.join("\n")}` : "notifications check: passed";
await fetch("/log", { method: "POST", body: text });
await fetch("/done", { method: "POST", body: JSON.stringify({ code: failures.length ? 1 : 0 }) });
