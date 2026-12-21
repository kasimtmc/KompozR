// KompozR's JavaScript glue (crates/core/kompoz-web; its Rust side is src/glue.rs): the loader that joins the parts'
// imports into the wasm module's one import module, `kompoz`, and the glue they share:
//
// - the page's objects in a table, Rust holding their handles (u32; 0 is none): add, get, release, clone;
// - strings and bytes from Rust as a pointer and a length into the memory, read through a view made anew each time
//   (the memory's buffer is replaced when it grows);
// - strings and bytes to Rust as the glue's result: an import holds them (hold) and returns their length, Rust
//   copies them out (result_take) — no export is called back, so Rust never runs inside Rust;
// - what the page made before the module started, by name (page objects: the GPUDevice, asked for
//   asynchronously), and the page's query string, languages and time zone (kompoz_web::start).
//
// A part (the WebGPU device's webgpu.js, the web platform's) is a function of the glue returning its imports by
// name, each catching what the page throws (a JavaScript exception must not unwind through Rust's frames) and
// saying so in what it returns.
//
//   import { instantiate } from "./kompoz.js";
//   import { gpuImports, requestGpu } from "./webgpu.js";
//   const { glue, instance } = await instantiate(fetch("app.wasm"), { parts: [gpuImports], before: [requestGpu] });
//   instance.exports.main(0, 0);

export class Glue {
    constructor() {
        this.objects = [undefined]; // (handle 0: none)
        this.free = [];
        this.result = null;
        this.page = new Map();
        this.instance = null;
        // The compiled module (a worker may instantiate it again).
        this.module = null;
        // The memory where the module imports it (a shared one: the web platform's threaded decoding module); else
        // the instance's own.
        this.memory = null;
        this.decoder = new TextDecoder();
        this.encoder = new TextEncoder();
        // Where messages go besides the console (the test runner listens): (level, text) => {}.
        this.onLog = null;
        // Promises of work Rust started that settles later (a buffer's mapping): a page waiting for all of it
        // (the test runner's) waits for these; each removes itself once settled.
        this.pending = new Set();
        // Called when such work has settled and Rust has something to pick up (the web platform's loop schedules
        // a turn: kompoz-gpu's device::webgpu::finish_reads).
        this.onSettled = null;
    }

    add(object) {
        if (object === undefined || object === null) return 0;
        const handle = this.free.length ? this.free.pop() : this.objects.length;
        this.objects[handle] = object;
        return handle;
    }

    get(handle) {
        return this.objects[handle];
    }

    release(handle) {
        if (handle === 0 || this.objects[handle] === undefined) return;
        this.objects[handle] = undefined;
        this.free.push(handle);
    }

    // The memory as bytes, viewed now.
    bytes() {
        return new Uint8Array((this.memory || this.instance.exports.memory).buffer);
    }

    // `length` bytes at `pointer`, viewed now (valid until the memory grows: copy them to keep them).
    view(pointer, length) {
        return this.bytes().subarray(pointer, pointer + length);
    }

    string(pointer, length) {
        const view = this.view(pointer, length);
        // (TextDecoder refuses a shared memory's view: a copy of it)
        return this.decoder.decode(view.buffer instanceof ArrayBuffer ? view : view.slice());
    }

    // Holds `value` (a string, UTF-8, or bytes) as the result; its length (none: -1).
    hold(value) {
        if (value === undefined || value === null) {
            this.result = null;
            return -1;
        }
        this.result = typeof value === "string" ? this.encoder.encode(value) : value;
        return this.result.length;
    }

    // Work Rust started that settles later, kept until it does.
    track(promise) {
        const tracked = promise.finally(() => {
            this.pending.delete(tracked);
            if (this.onSettled) this.onSettled();
        });
        this.pending.add(tracked);
        return tracked;
    }

    log(level, text) {
        (level === 2 ? console.error : level === 1 ? console.warn : console.log)(text);
        if (this.onLog) this.onLog(level, text);
    }
}

// The imports every part shares (kompoz_web's glue.rs).
export function coreImports(glue) {
    return {
        handle_release: (handle) => glue.release(handle),
        handle_clone: (handle) => glue.add(glue.get(handle)),
        result_take: (pointer) => {
            if (glue.result) glue.bytes().set(glue.result, pointer);
            glue.result = null;
        },
        result_drop: () => {
            glue.result = null;
        },
        log_message: (level, pointer, length) => glue.log(level, glue.string(pointer, length)),
        clock_monotonic: () => performance.now(),
        clock_unix: () => Date.now(),
        page_query: () => {
            const lines = [];
            for (const [name, value] of new URLSearchParams(location.search)) lines.push(`${name}=${value}`);
            return glue.hold(lines.join("\n"));
        },
        // (the browser's own language — the one its own menus and prompts are in: its default locale — then the
        // ones the user asks websites for)
        page_languages: () => {
            let own = "";
            try {
                own = Intl.DateTimeFormat().resolvedOptions().locale || "";
            } catch {}
            const preferred = (navigator.languages || [navigator.language]).filter(Boolean);
            return glue.hold([own, ...preferred].join("\n"));
        },
        page_time_zone: () => {
            try {
                return glue.hold(Intl.DateTimeFormat().resolvedOptions().timeZone || "");
            } catch {
                return glue.hold("");
            }
        },
        page_find: (pointer, length) => glue.add(glue.page.get(glue.string(pointer, length))),
        // (the app's own bytes — a resource it embeds — as a URL the page loads: a <video>'s, an <iframe>'s)
        page_blob_url: (pointer, length, mimePointer, mimeLength) => {
            try {
                const type = glue.string(mimePointer, mimeLength);
                const blob = new Blob([glue.view(pointer, length).slice()], type ? { type } : {});
                return glue.hold(URL.createObjectURL(blob));
            } catch {
                return glue.hold(null);
            }
        },
        // The addresses the module's exported globals of a prefix hold (glue.rs's exported_addresses: a registry of
        // statics by name, as kompoz-preview's on the web), 4 bytes each, little-endian; read, not called.
        exports_with_prefix: (pointer, length) => {
            const prefix = glue.string(pointer, length);
            const addresses = [];
            for (const [name, value] of Object.entries(glue.instance.exports)) {
                if (name.startsWith(prefix) && value instanceof WebAssembly.Global) addresses.push(Number(value.value));
            }
            const bytes = new Uint8Array(addresses.length * 4);
            const view = new DataView(bytes.buffer);
            addresses.forEach((address, i) => view.setUint32(i * 4, address >>> 0, true));
            return glue.hold(bytes);
        },
    };
}

// Instantiates the module (`source`: a fetch's response, or its bytes) with the core's imports and the parts'
// (functions of the glue), after the asynchronous steps the parts need first (`before`: functions of the glue
// returning promises, as webgpu.js's requestGpu, which puts the GPUDevice among the page objects).
export async function instantiate(source, { parts = [], before = [], page = {} } = {}) {
    const glue = new Glue();
    for (const [name, object] of Object.entries(page)) glue.page.set(name, object);
    for (const step of before) await step(glue);
    const kompoz = coreImports(glue);
    for (const part of parts) Object.assign(kompoz, part(glue));
    const imports = { kompoz };
    const response = await source;
    // (the compiled module kept: the web platform's decoding worker instantiates it again — stage 18)
    const module =
        response instanceof Response ? await WebAssembly.compileStreaming(response) : await WebAssembly.compile(response);
    const instance = await WebAssembly.instantiate(module, imports);
    glue.module = module;
    glue.instance = instance;
    return { glue, instance };
}
