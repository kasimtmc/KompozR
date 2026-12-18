// (stage 19) `cargo xtask web notifications-check` (and `web test`'s first step): the page's notifications
// (platform.js's WebNotifications) driven with a clock, timers and a Notification of the check's own, in a headless
// browser: what the Notification API would be given, and when. What a system then shows of it isn't checked here.
import { WebNotifications } from "./platform.js";

const failures = [];
let now = 0;
let next = 1;
const timers = new Map();
const made = [];
const clicks = [];
const web = new WebNotifications({
    create: (title, options) => {
        const n = { title, ...options, closed: false, close() { this.closed = true; } };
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
expect("the job's last update", made.map((n) => [n.body, n.closed]), [["0%", false], ["100%", false]]);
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
expect("shown again after its end", made.map((n) => [n.body, n.closed]), [["bitti", false], ["yeniden", false]]);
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

const text = failures.length ? `notifications check: failed:\n${failures.join("\n")}` : "notifications check: passed";
await fetch("/log", { method: "POST", body: text });
await fetch("/done", { method: "POST", body: JSON.stringify({ code: failures.length ? 1 : 0 }) });
