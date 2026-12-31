// KompozR's sound outputs on the web (kompoz-audio's JavaScript: its device/web/ module is the Rust side): a part of
// the page's glue, loaded as the library is linked (`cargo xtask web`: the crate's `package.metadata.kompoz.web`; the
// page's libraries.js lists it). Its methods are the web platform's object's (platform.js's: `this` is it), its
// imports the module's `web_sound_*`: the AudioContexts an AudioTrack's output, and the media engine's own sound,
// schedule their samples on.

import { libraryPart } from "./platform.js";

class WebAudioOutputs {
    // ---- The sound outputs (stage 18: kompoz-media's; stage 20: this library's) ----
    //
    // An AudioContext per output (an AudioTrack's, the media engine's own sound), at its rate where the browser allows
    // it, the module's samples (interleaved floats) scheduled on it as buffers one after another, up to a few hundred
    // milliseconds ahead, as the module services the output. Pausing suspends the context (its time stands still,
    // what is scheduled stays); a flush stops what is scheduled.
    //
    // A hidden page runs no animation frames and its timers are slowed: while one of these sounds plays there, the
    // turns come from a worker's timer (a worker's aren't slowed; its messages reach the page as they come), and the
    // sound is scheduled further ahead (soundTarget), so a late turn doesn't leave a gap.

    soundOpen(rate, channels, interactive, sink) {
        const Ctx = window.AudioContext || window.webkitAudioContext;
        if (!Ctx) return 0;
        const latencyHint = interactive ? "interactive" : "playback";
        let ctx;
        try {
            ctx = new Ctx({ sampleRate: rate, latencyHint });
        } catch (e) {
            try {
                ctx = new Ctx();
            } catch (e2) {
                this.glue.log(1, `kompoz: no AudioContext (${e2 && e2.message}): no sound`);
                return 0;
            }
        }
        // (stage 21) a chosen output device (its deviceId), where the browser lets a context choose (setSinkId)
        if (sink && typeof ctx.setSinkId === "function") {
            ctx.setSinkId(sink).catch((e) =>
                this.glue.log(1, `kompoz: audio: the output device couldn't be chosen (${e && e.message}): the default`),
            );
        }
        const id = (this.nextSound = (this.nextSound || 0) + 1);
        const s = {
            ctx,
            rate,
            channels,
            next: 0,
            sources: new Set(),
            running: false,
        };
        (this.sounds || (this.sounds = new Map())).set(id, s);
        // (stage 18) A context the browser stops while it plays (suspended, interrupted, closed: not KompozR's pause)
        // told, with what it holds: what tells a sound the browser stopped from a page that stopped.
        ctx.addEventListener("statechange", () => {
            if (!s.running || ctx.state === "running" || !this.sounds.has(id)) return;
            this.glue.log(
                1,
                `kompoz: audio: the sound output ${id}: the browser's context ${ctx.state} as it plays (its time ` +
                    `${ctx.currentTime.toFixed(3)} s, ${Math.max(0, s.next - ctx.currentTime).toFixed(3)} s ` +
                    `scheduled ahead, ${s.sources.size} buffers, the page ${document.visibilityState})`,
            );
        });
        return id;
    }

    // How far ahead the sound is to be scheduled (seconds): further while the page is hidden.
    soundTarget() {
        return document.visibilityState === "visible" ? 0.3 : 1.5;
    }

    // The turns of a hidden page playing a sound output: a worker's timer, or (where the page may make no worker) a
    // timer of its own, slowed as the browser slows it.
    soundTicker() {
        const want =
            document.visibilityState !== "visible" &&
            !!this.sounds &&
            [...this.sounds.values()].some((s) => s.running);
        if (want === !!this.soundTick) return;
        if (!want) {
            this.soundTick.stop();
            this.soundTick = null;
            return;
        }
        const turn = () => this.call("kompoz_web_turn", 0, performance.now());
        try {
            const code = "setInterval(() => postMessage(0), 100);";
            const url = URL.createObjectURL(new Blob([code], { type: "text/javascript" }));
            const worker = new Worker(url);
            URL.revokeObjectURL(url);
            worker.onmessage = turn;
            this.soundTick = { stop: () => worker.terminate() };
        } catch (e) {
            const timer = setInterval(turn, 100);
            this.soundTick = { stop: () => clearInterval(timer) };
        }
    }

    // `frames` frames of interleaved floats at `pointer`, played after what is scheduled.
    soundQueue(id, pointer, frames) {
        const s = this.sounds && this.sounds.get(id);
        if (!s || frames <= 0) return;
        const view = this.glue.view(pointer, frames * s.channels * 4);
        const samples = new Float32Array(view.buffer, view.byteOffset, frames * s.channels);
        const buffer = s.ctx.createBuffer(s.channels, frames, s.rate);
        for (let c = 0; c < s.channels; c++) {
            const out = buffer.getChannelData(c);
            for (let i = 0, j = c; i < frames; i++, j += s.channels) out[i] = samples[j];
        }
        const source = s.ctx.createBufferSource();
        source.buffer = buffer;
        source.connect(s.ctx.destination);
        // (after what is scheduled; after a gap (an underrun, the start), a little ahead of now)
        const at = Math.max(s.next, s.ctx.currentTime + 0.01);
        source.start(at);
        s.next = at + frames / s.rate;
        s.sources.add(source);
        source.onended = () => s.sources.delete(source);
    }

    // The seconds scheduled and not yet played; -1 while the context doesn't run (not yet allowed to by the page's
    // user, or suspended).
    soundAhead(id) {
        const s = this.sounds && this.sounds.get(id);
        if (!s) return -1;
        if (s.ctx.state !== "running") return -1;
        return Math.max(0, s.next - s.ctx.currentTime);
    }

    // The context's time (seconds); -1 while it doesn't run. A playing sound's context still suspended — made before
    // the page's user allowed sound, or by a browser whose output didn't start — is asked to resume again (one ask
    // at a time: a browser with no output may never answer), so the sound is heard once it may be.
    soundTime(id) {
        const s = this.sounds && this.sounds.get(id);
        if (!s) return -1;
        if (s.ctx.state === "running") return s.ctx.currentTime;
        if (s.running && s.ctx.state === "suspended" && !s.resuming) {
            s.resuming = true;
            s.ctx
                .resume()
                .catch(() => {})
                .finally(() => (s.resuming = false));
        }
        return -1;
    }

    soundRun(id, running) {
        const s = this.sounds && this.sounds.get(id);
        if (!s) return;
        s.running = !!running;
        if (running) s.ctx.resume().catch(() => {});
        else s.ctx.suspend().catch(() => {});
        this.soundTicker();
    }

    soundFlush(id) {
        const s = this.sounds && this.sounds.get(id);
        if (!s) return;
        for (const source of s.sources) {
            try {
                source.stop();
            } catch (e) {}
        }
        s.sources.clear();
        s.next = 0;
    }

    // The context's own latency and the output's (seconds).
    soundLatency(id) {
        const s = this.sounds && this.sounds.get(id);
        return s ? (s.ctx.baseLatency || 0) + (s.ctx.outputLatency || 0) : 0;
    }

    soundClose(id) {
        const s = this.sounds && this.sounds.get(id);
        if (!s) return;
        this.soundFlush(id);
        s.ctx.close().catch(() => {});
        this.sounds.delete(id);
        this.soundTicker();
    }

    // ---- The output devices (stage 21) ----
    //
    // The page's audio outputs (enumerateDevices' "audiooutput" ones), read again as they change (devicechange): kept
    // here, as the reads are promises, and given to the module as text (per device its deviceId, label and whether it
    // is the default, each ended by a NUL), a generation counting the changes. Their labels are the browser's to give:
    // empty until the page may (a microphone's permission, or a device chosen in selectAudioOutput's picker).

    soundDevicesRead() {
        const media = navigator.mediaDevices;
        if (!media || typeof media.enumerateDevices !== "function") return;
        if (!this.soundDevicesWatched && typeof media.addEventListener === "function") {
            this.soundDevicesWatched = true;
            media.addEventListener("devicechange", () => this.soundDevicesRead());
        }
        media
            .enumerateDevices()
            .then((all) => {
                const outputs = all.filter((d) => d.kind === "audiooutput" && d.deviceId !== "communications");
                const text = outputs
                    .map((d) => `${d.deviceId}\0${d.label}\0${d.deviceId === "default" || d.deviceId === "" ? 1 : 0}\0`)
                    .join("");
                if (text !== this.soundDevicesText) {
                    this.soundDevicesText = text;
                    this.soundDevicesGeneration = (this.soundDevicesGeneration || 0) + 1;
                }
            })
            .catch((e) => this.glue.log(1, `kompoz: audio: the output devices couldn't be read (${e && e.message})`));
    }

    // The outputs as last read (the first ask reads them: none until then).
    soundDevices() {
        if (this.soundDevicesText === undefined) {
            this.soundDevicesText = "";
            this.soundDevicesRead();
        }
        return this.glue.hold(this.soundDevicesText);
    }

    soundDevicesGenerationNow() {
        if (this.soundDevicesText === undefined) this.soundDevices();
        return this.soundDevicesGeneration || 0;
    }

    // What the browser has: 1 the list, 2 a context's device chosen (setSinkId), 4 the list's changes, 8 its
    // output picker (selectAudioOutput).
    soundFeatures() {
        const media = navigator.mediaDevices;
        const Ctx = window.AudioContext || window.webkitAudioContext;
        let f = 0;
        if (media && typeof media.enumerateDevices === "function") f |= 1 | 4;
        if (Ctx && typeof Ctx.prototype.setSinkId === "function") f |= 2;
        if (media && typeof media.selectAudioOutput === "function") f |= 8;
        return f;
    }

    // The browser's output picker shown (it needs the page's user's gesture): the device chosen is listed, with its
    // label, as the list is read again. 0 where the browser has none.
    soundSelectOutput() {
        const media = navigator.mediaDevices;
        if (!media || typeof media.selectAudioOutput !== "function") return 0;
        media
            .selectAudioOutput()
            .then(() => this.soundDevicesRead())
            .catch((e) => this.glue.log(0, `kompoz: audio: no output device chosen (${e && e.message})`));
        return 1;
    }

    // The library's imports.
    webAudioImports() {
        return {
            web_sound_open: (rate, channels, interactive, sink, length) =>
                this.soundOpen(rate, channels, interactive, length > 0 ? this.glue.string(sink, length) : ""),
            web_sound_queue: (id, p, frames) => this.soundQueue(id, p, frames),
            web_sound_ahead: (id) => this.soundAhead(id),
            web_sound_time: (id) => this.soundTime(id),
            web_sound_run: (id, running) => this.soundRun(id, running),
            web_sound_flush: (id) => this.soundFlush(id),
            web_sound_latency: (id) => this.soundLatency(id),
            web_sound_close: (id) => this.soundClose(id),
            web_sound_target: () => this.soundTarget(),
            web_sound_devices: () => this.soundDevices(),
            web_sound_devices_generation: () => this.soundDevicesGenerationNow(),
            web_sound_features: () => this.soundFeatures(),
            web_sound_select_output: () => this.soundSelectOutput(),
        };
    }
}

// The library's part of the page's glue (its imports; the platform's part made first).
export function imports(glue) {
    return libraryPart(glue, WebAudioOutputs, (platform) => {
        // (a playing output's ticker as the page hides or shows again: see soundTicker)
        document.addEventListener("visibilitychange", () => {
            if (platform.sounds) platform.soundTicker();
        });
        return platform.webAudioImports();
    });
}
