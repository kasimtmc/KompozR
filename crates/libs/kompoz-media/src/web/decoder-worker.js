// (stage 18) KompozR's decoding worker (kompoz-media's web/decoder_worker.rs is its Rust side; media.js starts it
// and shows what it sends): a second instance of the app's own module — sent compiled by the page —, whose
// `kompoz_dw_*` exports read a media file by ranges, demux it and decode it off the page's thread. The module's other
// imports (the page's, the GPU's) are stand-ins here: nothing the worker calls uses them.
//
// - Reading: a URL by synchronous `Range` requests (with the session's headers), a blob by FileReaderSync slices.
// - Decoding: KompozR's decoders in the module (their planes sent, transferred), or WebCodecs' VideoDecoder here fed
//   the module's coded frames (its VideoFrames transferred; an HDR or a deep frame's planes copied out with its
//   colours, which the renderer then shows as KompozR's own).
// - Showing is the page's: a few frames sent ahead ([AHEAD]), more as the page says it showed them (`ack`, with its
//   clock: a frame far behind it has the frames up to the next key frame passed over). A seek's frames carry its
//   number (`gen`); those before an exact seek's target are decoded and not sent, but for the last of them, sent
//   first where the target lies between two frames (the frame on screen then).
//
// - Threads (where the page is cross-origin isolated: `threads`, the threaded module's URL, in `init`): the module
//   is then kompoz-web-decoder's, built with shared memory, and its decoders' threads (kompoz-thread's) are Workers
//   of this same script over that memory, each in `kompoz_thread_main` waiting for a job. They are started ahead of
//   the decoders that use them (a Worker starts only once this one is back in its event loop: a decoder waiting for
//   threads made in the same call would wait forever), as many as the machine's cores (at most 8) and one more,
//   more as decoders take them. Where it can't load, the app's module, on this one thread.
//
// - Sound (KompozR's sound decoders, the page playing what they decode): a sound track read by ranges as a picture is,
//   its packets decoded here and their samples sent to the page (transferred Float32Arrays, with their time, rate
//   and channels), a second or two ahead of what the page took ([SOUND_AHEAD_S]: `soundAck` tells how many frames it
//   took). A seek's samples carry its number.
//
// Messages from the page: init {module, threads, cores}; open {id, source, force, threads}; feed {id, bytes, end}; seek {id, gen, us,
// exact}; ack {id, gen, n, now, rate}; close {id}; thumb {req, source, us, max}; soundOpen {id, source, track};
// soundSeek {id, gen, us}; soundAck {id, gen, frames}. To the page: ready / broken; opened {id, path}; frame {id, gen,
// ts, frame | header + data}; seeked {id, gen, key}; end {id, gen}; failed {id, message}; thumb {req, bytes}; log
// {text}; pcm {id, gen, ts, rate, channels, samples}.

import { Glue, coreImports } from "./kompoz.js";

const AHEAD = 6;
// How far a sound is decoded ahead of what the page took, seconds.
const SOUND_AHEAD_S = 2;
let glue = null;
let x = null;
const sources = new Map();
let nextSource = 1;
const streams = new Map();
// What an export replied (web_dw_reply).
let replied = null;

const post = (message, transfer) => self.postMessage(message, transfer || []);
const log = (text) => post({ log: text });

// A source's bytes at `at` (`length` of them), read now: [flag (0 a range, 1 the whole file), bytes], or null.
function readSync(src, at, length) {
    try {
        if (src.blob) {
            const part = src.blob.slice(at, at + length);
            return [0, new Uint8Array(new FileReaderSync().readAsArrayBuffer(part))];
        }
        const r = new XMLHttpRequest();
        r.open("GET", src.url, false);
        r.responseType = "arraybuffer";
        for (const [name, value] of src.headers) r.setRequestHeader(name, value);
        r.setRequestHeader("Range", `bytes=${at}-${at + length - 1}`);
        r.send();
        src.requests = (src.requests || 0) + 1;
        if (r.status === 206) return [0, new Uint8Array(r.response)];
        if (r.status === 200) return [1, new Uint8Array(r.response)];
        log(`kompoz: media: ${src.url}: HTTP ${r.status} for bytes ${at}-${at + length - 1}`);
        return null;
    } catch (e) {
        log(`kompoz: media: reading ${src.url || "a blob"}: ${(e && e.message) || e}`);
        return null;
    }
}

// A URL's length where its probe didn't tell it: a range's Content-Range (or a whole answer's length).
function lengthOf(source) {
    try {
        const r = new XMLHttpRequest();
        r.open("GET", source.url, false);
        r.responseType = "arraybuffer";
        for (const line of (source.headers || "").split("\n")) {
            const tab = line.indexOf("\t");
            if (tab > 0) r.setRequestHeader(line.substring(0, tab), line.substring(tab + 1));
        }
        r.setRequestHeader("Range", "bytes=0-0");
        r.send();
        const total = Number((r.getResponseHeader("Content-Range") || "").split("/")[1]);
        if (r.status === 206 && Number.isFinite(total)) return total;
        return r.status === 200 ? r.response.byteLength : 0;
    } catch {
        return 0;
    }
}

// A source read (its id): a URL already read by another stream (a media's picture and sound) is the same source,
// whose bytes the module reads once for both (web/ranges.rs shares its blocks).
function addSource(source) {
    const key = source.url ? `${source.url}\n${source.headers || ""}` : null;
    if (key) {
        for (const [id, src] of sources) {
            if (src.key === key) {
                src.refs++;
                return id;
            }
        }
    }
    const id = nextSource++;
    const headers = [];
    for (const line of (source.headers || "").split("\n")) {
        const tab = line.indexOf("\t");
        if (tab > 0) headers.push([line.substring(0, tab), line.substring(tab + 1)]);
    }
    sources.set(id, { url: source.url, headers, blob: source.blob || null, key, refs: 1 });
    return id;
}

// A stream is done with a source (let go of once none reads it).
function releaseSource(id) {
    const src = sources.get(id);
    if (src && --src.refs <= 0) sources.delete(id);
}

const sourceLength = (source) => (source.blob ? source.blob.size : source.len || 0);

function imports(module, memory) {
    const real = coreImports(glue);
    Object.assign(real, {
        web_dw_read: (source, at, length) => {
            const src = sources.get(source);
            const got = src ? readSync(src, at, length) : null;
            if (!got) return glue.hold(null);
            const out = new Uint8Array(1 + got[1].length);
            out[0] = got[0];
            out.set(got[1], 1);
            return glue.hold(out);
        },
        web_dw_frame: (id, pts, hp, hl, dp, dl) => {
            const st = streams.get(id);
            if (!st) return;
            if (st.bench) {
                st.bench.frames++;
                return;
            }
            const header = glue.view(hp, hl).slice();
            const data = glue.view(dp, dl).slice();
            output(st, pts, { header: header.buffer, data: data.buffer });
        },
        web_dw_chunk: (id, key, pts, dp, dl) => {
            const st = streams.get(id);
            if (!st || !st.decoder || st.decoder.state !== "configured") return;
            st.decoder.decode(new EncodedVideoChunk({ type: key ? "key" : "delta", timestamp: pts, data: glue.view(dp, dl).slice() }));
        },
        web_dw_reply: (p, l) => {
            replied = glue.view(p, l).slice();
        },
        web_dw_pcm: (id, pts, rate, channels, p, l) => {
            const st = streams.get(id);
            if (!st || !st.sound) return;
            const samples = new Float32Array(glue.view(p, 4 * l).slice().buffer);
            st.outstanding += l / channels;
            post({ pcm: true, id, gen: st.gen, ts: pts, rate, channels, samples }, [samples.buffer]);
        },
    });
    const all = {};
    for (const i of WebAssembly.Module.imports(module)) {
        all[i.module] = all[i.module] || {};
        if (i.kind === "memory") all[i.module][i.name] = memory;
        else if (i.kind === "function") all[i.module][i.name] = real[i.name] || (() => 0);
    }
    return all;
}

// ---- Threads (the threaded module) ----

// A thread's stack (as large as kompoz-vpx's threads ask for).
const STACK = 8 << 20;
// The most threads made.
const MOST_THREADS = 48;
// The threads: their Workers, how many are starting, how many a decoder uses (the cores, at most 8).
let pool = null;

// The memory a module imports (its limits, in pages, and whether it is shared), from its bytes' import section; else
// why not (a string): no memory imported, or an import it can't read.
function importedMemory(bytes) {
    let i = 8;
    const leb = () => {
        let r = 0;
        let s = 0;
        for (;;) {
            const b = bytes[i++];
            r += (b & 0x7f) * 2 ** s;
            s += 7;
            if (b < 0x80) return r;
        }
    };
    const skipName = () => {
        const n = leb();
        i += n;
    };
    // (a value type: one byte, or a reference type's — `ref` / `ref null` and its heap type)
    const skipType = () => {
        const t = bytes[i++];
        if (t === 0x63 || t === 0x64) leb();
    };
    // (limits: their flags — a maximum, shared, 64-bit, a page size of its own —, the minimum, the maximum, the page
    // size)
    const limits = () => {
        const flags = bytes[i++];
        const initial = leb();
        const maximum = flags & 1 ? leb() : 65536;
        if (flags & 8) leb();
        return { flags, initial, maximum };
    };
    while (i < bytes.length) {
        const id = bytes[i++];
        const size = leb();
        const end = i + size;
        if (id === 2) {
            const n = leb();
            for (let k = 0; k < n; k++) {
                skipName();
                skipName();
                const kind = bytes[i++];
                if (kind === 0) leb();
                else if (kind === 1) {
                    skipType();
                    limits();
                } else if (kind === 2) {
                    const m = limits();
                    return { initial: m.initial, maximum: m.maximum, shared: (m.flags & 2) !== 0, flags: m.flags };
                } else if (kind === 3) {
                    skipType();
                    i++;
                } else if (kind === 4) {
                    i++;
                    leb();
                } else return `an import of kind ${kind} (number ${k + 1} of ${n}) not read`;
            }
            return `no memory among its ${n} imports`;
        }
        i = end;
    }
    return "no imports";
}

// The threaded module, compiled, and its shared memory; null where it can't be had.
async function threadedModule(url) {
    try {
        const response = await fetch(url);
        if (!response.ok) {
            log(`kompoz: media: no threaded decoding module: ${url}: HTTP ${response.status}`);
            return null;
        }
        const bytes = await response.arrayBuffer();
        const limits = importedMemory(new Uint8Array(bytes));
        if (typeof limits === "string" || !limits.shared) {
            const why = typeof limits === "string" ? limits : `its memory not shared (flags ${limits.flags})`;
            log(`kompoz: media: no threaded decoding module: ${url} (${bytes.byteLength} bytes): ${why}`);
            return null;
        }
        const module = await WebAssembly.compile(bytes);
        return { module, memory: new WebAssembly.Memory(limits) };
    } catch (e) {
        log(`kompoz: media: no threaded decoding module: ${(e && e.message) || e}`);
        return null;
    }
}

// `n` more threads, made and waited for (each in kompoz_thread_main: free).
function addThreads(n) {
    const started = [];
    for (let k = 0; k < n && pool.workers.length < MOST_THREADS; k++) {
        const slot = x.kompoz_thread_slot(STACK, x.__tls_size.value, x.__tls_align.value);
        if (!slot) break;
        const w = new Worker(new URL(import.meta.url), { type: "module", name: "kompoz-decoder-thread" });
        pool.workers.push(w);
        pool.starting++;
        started.push(
            new Promise((resolve) => {
                w.onmessage = (e) => {
                    if (e.data.threadReady || e.data.threadBroken) {
                        if (e.data.threadBroken) log(`kompoz: media: a decoding thread: ${e.data.threadBroken}`);
                        pool.starting--;
                        resolve();
                    } else if (e.data.log) post(e.data);
                };
                w.onerror = (e) => {
                    log(`kompoz: media: a decoding thread: ${(e && e.message) || "failed"}`);
                    pool.starting--;
                    resolve();
                };
            }),
        );
        w.postMessage({ thread: true, module: pool.module, memory: pool.memory, slot });
    }
    return Promise.all(started).then(async () => {
        // (each counted free once its thread is in kompoz_thread_main: a moment after it said it is ready)
        for (let k = 0; k < 50 && x.kompoz_thread_free() < pool.workers.length - x.kompoz_thread_busy(); k++) {
            await new Promise((r) => setTimeout(r, 2));
        }
    });
}

// Threads enough for one more decoder made (a decoder made after this gets as many as it asks for, the cores).
function topUp() {
    if (!pool) return Promise.resolve();
    if (pool.topping) return pool.topping;
    const want = pool.threads + 1 - x.kompoz_thread_free();
    if (want <= 0) return Promise.resolve();
    pool.topping = addThreads(want).then(() => (pool.topping = null));
    return pool.topping;
}

// A thread's Worker: its instance over the shared memory, its stack and thread-locals set, then its jobs, for good.
function runThread(m) {
    glue = new Glue();
    glue.memory = m.memory;
    glue.log = (level, text) => post({ log: text, level });
    WebAssembly.instantiate(m.module, imports(m.module, m.memory)).then(
        (instance) => {
            glue.instance = instance;
            x = instance.exports;
            const place = new Uint32Array(m.memory.buffer, m.slot, 2);
            x.__stack_pointer.value = place[0];
            x.__wasm_init_tls(place[1]);
            post({ threadReady: true });
            x.kompoz_thread_main(m.slot);
        },
        (e) => post({ threadBroken: String((e && e.message) || e) }),
    );
}

// An export's reply as text.
function replyText() {
    const r = replied;
    replied = null;
    return r ? new TextDecoder().decode(r) : "";
}

// ---- A stream ----

// A frame decoded (`payload`: a VideoFrame, or a header and planes' bytes): sent unless before an exact seek's
// target (the last of those kept in case the target lies after the stream's last frame or between two).
function output(st, ts, payload) {
    if (st.target !== null && ts < st.target) {
        drop(st.before);
        st.before = { ts, payload };
        return;
    }
    if (st.before && st.target !== null && ts > st.target) send(st, st.before);
    else drop(st.before);
    st.before = null;
    st.target = null;
    send(st, { ts, payload });
}

function drop(held) {
    if (held && held.payload.frame) held.payload.frame.close();
}

function send(st, { ts, payload }) {
    st.outstanding++;
    if (payload.frame) post({ frame: payload.frame, id: st.id, gen: st.gen, ts }, [payload.frame]);
    else post({ header: payload.header, data: payload.data, id: st.id, gen: st.gen, ts }, [payload.header, payload.data]);
}

// The stream's every frame given: what is held back sent, its end told.
function finish(st, gen) {
    if (st.gen !== gen || st.closed) return;
    if (st.before) send(st, st.before);
    st.before = null;
    st.target = null;
    post({ end: true, id: st.id, gen });
}

// The H.273 code points of WebCodecs' colour names.
const PRIMARIES = { bt709: 1, bt470m: 4, bt470bg: 5, smpte170m: 6, smpte240m: 7, film: 8, bt2020: 9, smpte428: 10, smpte431: 11, smpte432: 12, jedec: 22 };
const TRANSFERS = { bt709: 1, gamma22curve: 4, gamma28curve: 5, smpte170m: 6, smpte240m: 7, linear: 8, log: 9, logrt: 10, "iec61966-2-4": 11, "bt1361-ecg": 12, "iec61966-2-1": 13, "bt2020-10bit": 14, "bt2020-12bit": 15, pq: 16, smpte428: 17, hlg: 18 };
const MATRICES = { rgb: 0, bt709: 1, fcc: 4, bt470bg: 5, smpte170m: 6, smpte240m: 7, ycgco: 8, "bt2020-ncl": 9, "bt2020-cl": 10, smpte2085: 11 };
// VideoPixelFormat::ALL's indices of WebCodecs' formats (an alpha plane left out).
const FORMATS = { NV12: 0, I420: 4, I420A: 4, I420P10: 5, I420AP10: 5, I420P12: 6, I422: 7, I422A: 7, I422P10: 8, I422AP10: 8, I422P12: 9, I444: 10, I444A: 10, I444P10: 11, I444AP10: 11, I444P12: 12, BGRA: 19, BGRX: 19, RGBA: 20, RGBX: 20 };
const PLANES = [2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 1, 1, 1, 1, 1, 1, 1];

// Whether a frame of WebCodecs' is copied out as planes: HDR (PQ, HLG), wide (BT.2020's primaries) or deep (10 or 12
// bits) — what copying it as an element's frame would show as SDR —, in a format the renderer takes.
function asPlanes(frame, st) {
    const cs = frame.colorSpace || {};
    const deep = /P1[02]$/.test(frame.format || "");
    const wide = st.wide || cs.transfer === "pq" || cs.transfer === "hlg" || cs.primaries === "bt2020";
    if (!st.toldFormat) {
        st.toldFormat = true;
        log(`kompoz: media: WebCodecs' frames: ${frame.format}, ${cs.primaries}/${cs.transfer}/${cs.matrix}`);
    }
    return (deep || wide) && FORMATS[frame.format] !== undefined && typeof frame.copyTo === "function";
}

// web/decoder_worker.rs's FrameHeader of a WebCodecs frame's planes (`layout`: copyTo's).
function planesHeader(frame, layout, hdr) {
    const format = FORMATS[frame.format];
    const planes = PLANES[format];
    const b = new ArrayBuffer(100 + 8 * planes);
    const v = new DataView(b);
    const cs = frame.colorSpace || {};
    const code = (table, name) => (name && table[name] !== undefined ? table[name] : 2);
    v.setUint8(0, 1);
    v.setUint8(1, format);
    v.setUint8(2, planes);
    v.setUint8(3, (cs.fullRange ? 2 : 0) | (hdr ? 32 : 0));
    v.setUint8(4, code(PRIMARIES, cs.primaries));
    v.setUint8(5, code(TRANSFERS, cs.transfer));
    v.setUint8(6, code(MATRICES, cs.matrix));
    v.setUint8(7, 0);
    // (copyTo copies the visible rectangle alone: the planes are its size)
    const r = frame.visibleRect || { x: 0, y: 0, width: frame.codedWidth, height: frame.codedHeight };
    const ints = [r.width, r.height, 0, 0, r.width, r.height, frame.displayWidth, frame.displayHeight];
    ints.forEach((n, i) => v.setInt32(8 + 4 * i, n, true));
    if (hdr) {
        const f = [...hdr.red, ...hdr.green, ...hdr.blue, ...hdr.white, hdr.max, hdr.min, hdr.maxCll, hdr.maxFall];
        f.forEach((n, i) => v.setFloat32(40 + 4 * i, n || 0, true));
    }
    for (let i = 0; i < planes; i++) {
        v.setUint32(100 + 8 * i, layout[i].offset, true);
        v.setUint32(104 + 8 * i, layout[i].stride, true);
    }
    return b;
}

// HDR10's metadata where the browser gives a frame's (VideoFrame.metadata(), where it has it: none in most).
function hdrOf(frame) {
    try {
        const m = typeof frame.metadata === "function" ? frame.metadata() : null;
        const h = m && (m.hdrMetadata || m.hdr);
        if (!h) return null;
        const d = h.smpteSt2086 || h.mastering || {};
        const c = h.contentLightLevel || h.cta861_3 || {};
        const xy = (p) => (p ? [p.x || 0, p.y || 0] : [0, 0]);
        return {
            red: xy(d.primaryRChromaticity || d.red),
            green: xy(d.primaryGChromaticity || d.green),
            blue: xy(d.primaryBChromaticity || d.blue),
            white: xy(d.whitePointChromaticity || d.white),
            max: d.luminanceMax || 0,
            min: d.luminanceMin || 0,
            maxCll: c.maxContentLightLevel || c.maxCll || 0,
            maxFall: c.maxFrameAverageLightLevel || c.maxFall || 0,
        };
    } catch {
        return null;
    }
}

function makeDecoder(st) {
    st.decoder = new VideoDecoder({
        output: (frame) => {
            if (st.closed) return frame.close();
            const gen = st.gen;
            // (in order: a copy of planes is waited for before the next frame is sent)
            st.chain = st.chain.then(async () => {
                if (st.closed || st.gen !== gen) return frame.close();
                if (asPlanes(frame, st)) {
                    try {
                        const data = new ArrayBuffer(frame.allocationSize());
                        const layout = await frame.copyTo(data);
                        const header = planesHeader(frame, layout, hdrOf(frame));
                        const ts = frame.timestamp;
                        frame.close();
                        if (st.closed || st.gen !== gen) return;
                        return output(st, ts, { header, data });
                    } catch (e) {
                        log(`kompoz: media: a ${frame.format} frame's planes couldn't be copied: ${(e && e.message) || e}`);
                    }
                }
                output(st, frame.timestamp, { frame });
            });
        },
        error: (e) => {
            if (st.closed) return;
            st.failed = true;
            post({ failed: String((e && e.message) || e) || "error", id: st.id });
        },
    });
    st.decoder.configure(st.config);
    if (typeof st.decoder.addEventListener === "function") st.decoder.addEventListener("dequeue", () => pump(st));
}

// Which decoder decodes `st`: WebCodecs where the browser has one for its codec (unless the page forces KompozR's),
// else KompozR's; told to the page.
// The name of H.273 code `n` in one of WebCodecs' tables (undefined: none).
function nameOf(table, n) {
    for (const k in table) if (table[k] === n) return k;
    return undefined;
}

async function choose(st, said) {
    // (the codec string, and the container's colours: `codec<TAB>primaries,transfer,matrix`)
    const [codec, colour] = said.split("\t");
    if (colour) {
        const [p, t, m] = colour.split(",").map(Number);
        // (HDR or wide: its frames copied as planes, the container's colours theirs where they tell none)
        st.wide = t === 16 || t === 18 || p === 9;
        const cs = { primaries: nameOf(PRIMARIES, p), transfer: nameOf(TRANSFERS, t), matrix: nameOf(MATRICES, m) };
        for (const k of Object.keys(cs)) if (cs[k] === undefined) delete cs[k];
        st.colorSpace = cs;
    }
    let webcodecs = false;
    if (st.force !== "wasm" && codec && typeof VideoDecoder === "function") {
        st.config = { codec, optimizeForLatency: true };
        if (st.colorSpace && Object.keys(st.colorSpace).length) st.config.colorSpace = st.colorSpace;
        try {
            const s = await VideoDecoder.isConfigSupported(st.config);
            webcodecs = !!(s && s.supported);
        } catch {}
    }
    // (KompozR's decoder made next: threads enough for it)
    if (!webcodecs) await topUp();
    if (st.closed) return;
    if (!x.kompoz_dw_use(st.id, webcodecs ? 1 : 0)) {
        if (!webcodecs) {
            post({ opened: true, id: st.id, path: "" });
            return;
        }
    }
    if (webcodecs) makeDecoder(st);
    st.path = webcodecs ? "webcodecs" : "wasm";
    st.ready = true;
    post({ opened: true, id: st.id, path: st.path });
    pump(st);
}

// Decodes ahead of what the page shows, a few milliseconds at a time (messages — a seek, an ack — handled between).
function pump(st) {
    if (st.scheduled || st.closed) return;
    st.scheduled = true;
    setTimeout(() => {
        st.scheduled = false;
        if (!st.ready || st.closed || st.ended || st.failed) return;
        const start = performance.now();
        while (performance.now() - start < 12) {
            const queued = st.decoder ? st.decoder.decodeQueueSize : 0;
            if (st.outstanding + queued >= AHEAD || queued > 2) return;
            const r = x.kompoz_dw_step(st.id, st.outstanding);
            if (r === 0 || r === 3) return;
            if (r === 2) {
                st.ended = true;
                const gen = st.gen;
                if (st.decoder && st.decoder.state === "configured") {
                    const decoder = st.decoder;
                    decoder.flush().then(
                        () => (st.chain = st.chain.then(() => finish(st, gen))),
                        () => {},
                    );
                } else {
                    st.chain = st.chain.then(() => finish(st, gen));
                }
                return;
            }
        }
        pump(st);
    }, 0);
}

// A sound decoded ahead of what the page took, a few milliseconds at a time.
function pumpSound(st) {
    if (st.scheduled || st.closed) return;
    st.scheduled = true;
    setTimeout(() => {
        st.scheduled = false;
        if (st.closed || st.ended) return;
        const start = performance.now();
        while (performance.now() - start < 8) {
            if (st.outstanding >= st.most) return;
            const r = x.kompoz_dw_sound_step(st.id);
            if (r === 0) break;
            if (r === 3) return;
            if (r === 2) {
                st.ended = true;
                post({ end: true, id: st.id, gen: st.gen });
                return;
            }
        }
        pumpSound(st);
    }, 0);
}

function newStream(id, force) {
    const st = {
        id,
        force,
        gen: 0,
        target: null,
        before: null,
        outstanding: 0,
        ready: false,
        ended: false,
        failed: false,
        closed: false,
        scheduled: false,
        decoder: null,
        config: null,
        chain: Promise.resolve(),
        path: "",
        fed: false,
    };
    streams.set(id, st);
    return st;
}

const handlers = {
    async init(m) {
        glue = new Glue();
        glue.log = (level, text) => post({ log: text, level });
        const cores = Math.min(m.cores || 1, 8);
        const threaded = m.threads && cores > 1 && typeof SharedArrayBuffer === "function" ? await threadedModule(m.threads) : null;
        // (a cross-origin isolated page's worker on one thread all the same: why told)
        if (m.threads && !threaded && (cores <= 1 || typeof SharedArrayBuffer !== "function")) {
            log(`kompoz: media: the decoding worker decodes on one thread (${cores <= 1 ? `${m.cores || 1} core` : "no SharedArrayBuffer"})`);
        }
        const start = async (module, memory) => {
            glue.memory = memory || null;
            const instance = await WebAssembly.instantiate(module, imports(module, memory));
            glue.instance = instance;
            x = instance.exports;
            x.kompoz_dw_init();
        };
        try {
            if (threaded) {
                try {
                    await start(threaded.module, threaded.memory);
                    pool = { ...threaded, workers: [], starting: 0, threads: cores, topping: null };
                    x.kompoz_thread_cores(cores);
                    await topUp();
                    log(`kompoz: media: the decoding worker decodes on up to ${cores} threads (the threaded module: ${x.kompoz_thread_free()} threads started)`);
                } catch (e) {
                    log(`kompoz: media: the threaded decoding module failed (${(e && e.message) || e}): the app's module, on one thread`);
                    pool = null;
                    x = null;
                    await start(m.module, null);
                }
            } else {
                await start(m.module, null);
            }
        } catch (e) {
            waiting = null;
            post({ broken: String((e && e.message) || e) });
            return;
        }
        post({ ready: true });
        const held = waiting;
        waiting = null;
        for (const m of held) handle(m);
    },
    open(m) {
        const st = newStream(m.id, m.force);
        if (m.source.url && !m.source.len) m.source.len = lengthOf(m.source);
        const source = addSource(m.source);
        st.source = source;
        if (!x.kompoz_dw_open(m.id, source, sourceLength(m.source), m.threads || 0)) {
            post({ opened: true, id: m.id, path: "" });
            return;
        }
        choose(st, replyText());
    },
    soundOpen(m) {
        const st = newStream(m.id, "wasm");
        st.sound = true;
        // (frames sent ahead at most: SOUND_AHEAD_S at 48 kHz, whatever the rate)
        st.most = SOUND_AHEAD_S * 48000;
        if (m.source.url && !m.source.len) m.source.len = lengthOf(m.source);
        const source = addSource(m.source);
        st.source = source;
        const ok = x.kompoz_dw_sound_open(m.id, source, sourceLength(m.source), m.track);
        st.ready = !!ok;
        post({ opened: true, id: m.id, path: ok ? "wasm" : "" });
        if (ok) pumpSound(st);
    },
    soundSeek(m) {
        const st = streams.get(m.id);
        if (!st || !st.sound) return;
        st.gen = m.gen;
        st.outstanding = 0;
        st.ended = false;
        if (st.ready) {
            x.kompoz_dw_sound_seek(m.id, m.us);
            pumpSound(st);
        }
    },
    soundAck(m) {
        const st = streams.get(m.id);
        if (!st || !st.sound) return;
        if (m.gen === st.gen) st.outstanding = Math.max(0, st.outstanding - m.frames);
        if (st.ready) pumpSound(st);
    },
    openFed(m) {
        const st = newStream(m.id, m.force);
        st.fed = true;
        x.kompoz_dw_open_fed(m.id, m.threads || 0);
    },
    feed(m) {
        const st = streams.get(m.id);
        if (!st || st.closed) return;
        // (a fed stream's decoder is made by its first segment's feed: threads enough for it first, the segments
        // fed in their order)
        if (pool && (st.feeding || !st.ready)) {
            st.feeding = (st.feeding || Promise.resolve())
                .then(() => topUp())
                .then(() => {
                    if (!st.closed) handlers.fed(st, m);
                })
                .catch((err) => log(`kompoz: media: the decoding worker: ${(err && err.message) || err}`));
            return;
        }
        handlers.fed(st, m);
    },
    fed(st, m) {
        const bytes = new Uint8Array(m.bytes);
        const n = x.kompoz_dw_feed(m.id, glue.hold(bytes), m.end ? 1 : 0);
        const codec = replyText();
        if (n < 0) log("kompoz: media: a segment of the stream's couldn't be read");
        if (!st.ready && !st.choosing && n > 0) {
            st.choosing = true;
            choose(st, codec);
        } else {
            pump(st);
        }
    },
    seek(m) {
        const st = streams.get(m.id);
        if (!st) return;
        st.gen = m.gen;
        drop(st.before);
        st.before = null;
        st.target = m.exact ? m.us : null;
        st.outstanding = 0;
        st.ended = false;
        st.failed = false;
        st.chain = Promise.resolve();
        if (st.decoder) {
            st.decoder.reset();
            st.decoder.configure(st.config);
        }
        const key = x.kompoz_dw_seek(m.id, m.us);
        post({ seeked: true, id: m.id, gen: m.gen, key });
        pump(st);
    },
    ack(m) {
        const st = streams.get(m.id);
        if (!st) return;
        if (m.gen === st.gen) st.outstanding = Math.max(0, st.outstanding - m.n);
        x.kompoz_dw_clock(m.id, m.now, m.rate);
        pump(st);
    },
    close(m) {
        const st = streams.get(m.id);
        if (!st) return;
        st.closed = true;
        streams.delete(m.id);
        drop(st.before);
        try {
            if (st.decoder && st.decoder.state !== "closed") st.decoder.close();
        } catch {}
        x.kompoz_dw_close(m.id);
        if (st.source) releaseSource(st.source);
    },
    // (xtask's decoding benchmark: decode-bench.js) The first `frames` frames of a file decoded by KompozR's decoder
    // as fast as it can (none sent): the frames a second after the first, and the threads it took.
    async bench(m) {
        const id = 0x40000000 + m.req;
        const st = newStream(id, "wasm");
        st.bench = { frames: 0 };
        if (m.source.url && !m.source.len) m.source.len = lengthOf(m.source);
        const source = addSource(m.source);
        const done = (result) => {
            streams.delete(id);
            releaseSource(source);
            x.kompoz_dw_close(id);
            post({ bench: true, req: m.req, ...result });
        };
        if (!x.kompoz_dw_open(id, source, sourceLength(m.source), 0)) return done({ error: "not opened" });
        replyText();
        await topUp();
        if (!x.kompoz_dw_use(id, 0)) return done({ error: "no decoder" });
        let first = null;
        let busy = 0;
        const start = performance.now();
        while (st.bench.frames < m.frames && performance.now() - start < 120_000) {
            const r = x.kompoz_dw_step(id, 0);
            if (pool) busy = Math.max(busy, x.kompoz_thread_busy());
            if (r === 2 || r === 3) break;
            if (first === null && st.bench.frames > 0) first = [performance.now(), st.bench.frames];
        }
        if (!first || st.bench.frames <= first[1]) return done({ error: `${st.bench.frames} frames decoded` });
        const seconds = (performance.now() - first[0]) / 1000;
        done({ frames: st.bench.frames, fps: (st.bench.frames - first[1]) / seconds, threads: pool ? busy + 1 : 1 });
    },
    thumb(m) {
        if (m.source.url && !m.source.len) m.source.len = lengthOf(m.source);
        const source = addSource(m.source);
        const ok = x.kompoz_dw_thumbnail(source, sourceLength(m.source), m.us, m.max, m.sync ? 1 : 0);
        releaseSource(source);
        const bytes = ok ? replied : null;
        replied = null;
        post({ thumb: true, req: m.req, bytes }, bytes ? [bytes.buffer] : []);
    },
};

// (what comes before the module is instantiated: handled once it is)
let waiting = [];

self.onmessage = (e) => {
    if (e.data.thread) return runThread(e.data);
    if (e.data.init) return handlers.init(e.data);
    if (!x) {
        if (waiting) waiting.push(e.data);
        return;
    }
    handle(e.data);
};

function handle(m) {
    try {
        for (const kind of ["open", "openFed", "feed", "seek", "ack", "close", "thumb", "soundOpen", "soundSeek", "soundAck"]) {
            if (m[kind]) return handlers[kind](m);
        }
        if (m.bench)
            handlers.bench(m).catch((err) => post({ bench: true, req: m.req, error: String((err && err.message) || err) }));
    } catch (err) {
        log(`kompoz: media: the decoding worker: ${(err && err.message) || err}`);
        if (m.id !== undefined) post({ failed: String((err && err.message) || err), id: m.id });
    }
}
