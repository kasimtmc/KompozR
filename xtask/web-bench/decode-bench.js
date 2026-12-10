// (stage 18) `cargo xtask web media-check`'s decoding benchmark, on a cross-origin isolated page served with the
// app's files: the clip (`?clip=<url>`) decoded flat out by KompozR's decoding worker twice — the app's module on the
// worker's one thread (what a page that isn't isolated gets), then the threaded module (decoder-threads.wasm, its
// decoders on several threads) — the frames a second each, the threads it took, and the page's thread meanwhile (a
// timer of 10 ms: how late its turns came). Its lines go to the server's /log, its verdict to /done.

const query = new URLSearchParams(location.search);
const clip = query.get("clip");
const frames = Number(query.get("frames") || 90);
const out = document.getElementById("out");

let sending = Promise.resolve();
function send(path, body) {
    sending = sending.then(() => fetch(path, { method: "POST", body }).catch(() => {}));
    return sending;
}
function say(text) {
    out.textContent += `${text}\n`;
    console.log(text);
    return send("/log", text);
}

// The page's thread watched: each 10 ms timer's turn, how late it came.
function watch() {
    const gaps = [];
    let last = performance.now();
    let on = true;
    const turn = () => {
        if (!on) return;
        const now = performance.now();
        gaps.push(now - last);
        last = now;
        setTimeout(turn, 10);
    };
    setTimeout(turn, 10);
    return () => {
        on = false;
        gaps.sort((a, b) => a - b);
        return { p95: gaps[Math.floor(gaps.length * 0.95)] || 0, longest: gaps[gaps.length - 1] || 0, turns: gaps.length };
    };
}

function bench(module, threads) {
    return new Promise((resolve, reject) => {
        const w = new Worker(new URL("decoder-worker.js", location.href), { type: "module", name: "kompoz-decoder" });
        let stop = null;
        w.onmessage = (e) => {
            const m = e.data;
            if (m.log) say(m.log);
            if (m.broken) reject(new Error(m.broken));
            if (m.ready) stop = watch();
            if (m.bench) {
                const page = stop ? stop() : { p95: 0, longest: 0, turns: 0 };
                w.terminate();
                if (m.error) reject(new Error(m.error));
                else resolve({ ...m, page });
            }
        };
        w.onerror = (e) => reject(new Error((e && e.message) || "the worker failed"));
        w.postMessage({ init: true, module, threads, cores: navigator.hardwareConcurrency || 1 });
        w.postMessage({ bench: true, req: 1, source: { url: clip }, frames });
    });
}

const line = (what, r) =>
    `kompoz: decode bench: ${what}: ${r.frames} frames, ${r.fps.toFixed(1)} fps on ${r.threads} thread${r.threads === 1 ? "" : "s"}; ` +
    `the page's thread: ${r.page.turns} turns, 95% within ${r.page.p95.toFixed(0)} ms, the longest ${r.page.longest.toFixed(0)} ms`;

async function run() {
    const cores = navigator.hardwareConcurrency || 1;
    await say(`kompoz: decode bench: ${clip}, cross-origin isolated: ${self.crossOriginIsolated}, ${cores} cores`);
    if (!self.crossOriginIsolated) throw new Error("the page isn't cross-origin isolated");
    const module = await WebAssembly.compileStreaming(fetch("app.wasm"));
    const single = await bench(module, null);
    await say(line("the app's module, one thread", single));
    const threaded = await bench(module, new URL("decoder-threads.wasm", location.href).href);
    await say(line("the threaded module", threaded));
    const speed = threaded.fps / single.fps;
    await say(`kompoz: decode bench: ${speed.toFixed(2)} times as fast on ${threaded.threads} threads`);
    if (threaded.threads < 2) throw new Error("the threaded module decoded on one thread");
    if (cores >= 4 && speed < 1.5) throw new Error(`threads gained only ${speed.toFixed(2)} times`);
    if (threaded.page.p95 > 50) throw new Error(`the page's thread: 95% of its turns within ${threaded.page.p95.toFixed(0)} ms`);
    await say("kompoz: media check: passed");
}

run().then(
    () => send("/done", JSON.stringify({ code: 0 })),
    async (e) => {
        await say(`kompoz: decode bench: failed: ${(e && e.message) || e}`);
        send("/done", JSON.stringify({ code: 1 }));
    },
);
