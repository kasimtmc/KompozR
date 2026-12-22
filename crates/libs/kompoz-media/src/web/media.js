// KompozR's media on the web (kompoz-media's JavaScript: its web/ module is the Rust side): a part of the page's
// glue, loaded as the library is linked (`cargo xtask web`: the crate's `package.metadata.kompoz.web`; the page's
// libraries.js lists it). Its methods are the web platform's object's (platform.js's: `this` is it — its records, its
// schedule, its canvas's layers), its imports the module's `web_media_*`, `web_sound_*`, `web_codecs_*`, `web_remote_*`,
// `web_mse_*`, `web_stream_fetch`, `web_store_*` and the decoding worker's stand-ins (`web_dw_*`).

// How much faster than asked a media plays through a silence when skipping silences (see mediaSilence).
const MEDIA_SILENCE_RATE = 4;

import { encoded, libraryPart } from "./platform.js";

class WebMedia {
    // ---- Media: a <video> each, never in the page (this library's web/player.rs) ------------------------
    //
    // A session's element is a handle of the glue's table: the WebGPU device copies its frames from it (webgpu.js's
    // gpu_copy_external). What it does comes back as `media` records (the handle, what, the rest): ready, buffering,
    // seeked (a seek of the app's done), looped (the element's own loop wrapped), ended, resize, paused (by the
    // browser: an autoplay policy, the system), error (a MediaError's code, whether the server answered, the
    // message), tracks, cues, metadata; and done (the work of an id — a thumbnail, a fetch — done: its bytes kept
    // until the module takes them).

    mediaNew(audioOnly) {
        const v = document.createElement(audioOnly ? "audio" : "video");
        v.controls = false;
        v.autoplay = false;
        v.loop = false;
        v.preload = "auto";
        v.setAttribute("playsinline", "");
        v.setAttribute("webkit-playsinline", "");
        const handle = this.glue.add(v);
        const m = {
            v,
            audioOnly: !!audioOnly,
            listeners: [],
            urls: [],
            src: "",
            cors: false,
            retried: false,
            ready: false,
            buffering: false,
            playing: false,
            ownSeeks: 0,
            released: false,
            // (the audio effects and silences: what was asked, the WebAudio graph once one is made, the rate asked)
            fx: null,
            skip: false,
            graph: null,
            rate: 1,
            fast: false,
            skipTimer: 0,
            crossOrigin: false,
            // (frames: settling ones after an event, those requestVideoFrameCallback told, the time last looked at)
            dirty: 0,
            frames: 0,
            seenFrames: 0,
            lastTime: -1,
            mediaTime: -1,
            reported: new WeakSet(),
        };
        this.media.set(handle, m);
        this.mediaListen(m, handle);
        return handle;
    }

    // The element's events as the session's records (again for a new element of the session's: mediaAudioOnly).
    mediaListen(m, handle) {
        const v = m.v;
        const audioOnly = m.audioOnly;
        const rec = (what, ...fields) => {
            if (!m.released) this.record("media", handle, what, ...fields);
        };
        const on = (target, type, f) => {
            target.addEventListener(type, f);
            m.listeners.push([target, type, f]);
        };
        // (a decoder may hand the frame a moment after the event: looked at a few turns after it)
        const settle = () => {
            m.dirty = 3;
            this.schedule();
        };
        const buffering = (on) => {
            if (!m.ready || m.buffering === on) return;
            m.buffering = on;
            rec("buffering", on ? 1 : 0);
        };
        const ready = () => {
            if (m.ready) return;
            m.ready = true;
            const d = v.duration;
            const sound = v.mozHasAudio !== undefined ? v.mozHasAudio : v.audioTracks ? v.audioTracks.length > 0 : null;
            rec("ready", Number.isFinite(d) && d > 0 ? Math.round(d * 1000) : 0, this.mediaWidth(m), this.mediaHeight(m),
                sound === null ? "" : sound ? 1 : 0, "");
            this.mediaTracks(m, rec);
            this.mediaAudio(m);
            settle();
        };
        on(v, "loadeddata", ready);
        on(v, "canplay", () => {
            ready();
            buffering(false);
        });
        on(v, "waiting", () => buffering(true));
        on(v, "playing", () => buffering(false));
        on(v, "seeked", () => {
            settle();
            if (!m.ready) return;
            // (stage 18: the place an element of the session's took over from: no seek of the app's, nor a loop)
            if (m.swapSeek) {
                m.swapSeek = false;
                return;
            }
            // (a burst of seeks ends with one: it answers them all)
            if (m.ownSeeks > 0) {
                m.ownSeeks = 0;
                rec("seeked", Math.round(v.currentTime * 1000));
            } else if (v.loop) {
                rec("looped");
            }
        });
        on(v, "ended", () => {
            if (m.ready) rec("ended");
        });
        on(v, "resize", () => {
            settle();
            if (m.ready && this.mediaWidth(m) > 0) rec("resize", this.mediaWidth(m), this.mediaHeight(m));
        });
        on(v, "pause", () => {
            // (a pause of the app's set `playing` first; the media's end is told as its end)
            if (m.ready && m.playing && !v.ended) {
                m.playing = false;
                rec("paused");
            }
        });
        on(v, "error", () => this.mediaError(m, rec));
        for (const list of [v.textTracks, v.audioTracks, v.videoTracks]) {
            if (!list) continue;
            for (const type of ["addtrack", "removetrack", "change"]) on(list, type, () => this.mediaTracks(m, rec));
        }
        if (!audioOnly && typeof v.requestVideoFrameCallback === "function") {
            const each = (now, meta) => {
                if (m.released) return;
                m.frames++;
                m.mediaTime = meta && typeof meta.mediaTime === "number" ? meta.mediaTime : -1;
                v.requestVideoFrameCallback(each);
            };
            v.requestVideoFrameCallback(each);
        }
    }

    mediaWidth(m) {
        return m.audioOnly ? 0 : m.v.videoWidth || 0;
    }

    mediaHeight(m) {
        return m.audioOnly ? 0 : m.v.videoHeight || 0;
    }

    // Plays `src`: with CORS where it is another origin's (so that its picture can be drawn).
    mediaAttach(m, src) {
        let cors = false;
        try {
            const url = new URL(src, location.href);
            cors = (url.protocol === "http:" || url.protocol === "https:") && url.origin !== location.origin;
        } catch {}
        m.src = src;
        m.cors = cors;
        m.crossOrigin = cors;
        if (cors) m.v.crossOrigin = "anonymous";
        else m.v.removeAttribute("crossorigin");
        m.v.src = src;
        m.v.load();
        if (m.wantAudio) {
            const handle = m.wantAudio;
            m.wantAudio = 0;
            this.mediaAudioOnly(handle);
        }
    }

    mediaSource(handle, uri, headers) {
        const m = this.media.get(handle);
        if (!m) return;
        if (!headers) return this.mediaAttach(m, uri);
        // An element sends no headers of the app's: the file fetched whole with them, then played from a blob.
        const h = {};
        for (const line of headers.split("\n")) {
            const tab = line.indexOf("\t");
            if (tab > 0) h[line.substring(0, tab)] = line.substring(tab + 1);
        }
        fetch(uri, { headers: h, cache: "no-store" })
            .then(async (r) => {
                if (m.released) return;
                if (!r.ok) {
                    this.record("media", handle, "error", 100 + r.status, 1, "");
                    return;
                }
                const url = URL.createObjectURL(await r.blob());
                if (m.released) return URL.revokeObjectURL(url);
                m.urls.push(url);
                this.mediaAttach(m, url);
            })
            .catch((e) => {
                if (!m.released) this.record("media", handle, "error", 0, 0, encoded(String((e && e.message) || e)));
            });
    }

    mediaBytes(handle, bytes, mime) {
        const m = this.media.get(handle);
        if (!m) return;
        const url = URL.createObjectURL(new Blob([bytes], mime ? { type: mime } : {}));
        m.urls.push(url);
        this.mediaAttach(m, url);
    }

    mediaError(m, rec) {
        const v = m.v;
        const code = v.error ? v.error.code : 0;
        const message = (v.error && v.error.message) || "";
        // A media of another origin asked for with CORS that the server doesn't allow: once more without (it plays;
        // the browser forbids the page its picture).
        // (A server that doesn't answer at all is told as the network's failure, not tried again.)
        if (m.cors && !m.retried && (code === 2 || code === 4)) {
            m.retried = true;
            fetch(m.src, { method: "HEAD", mode: "no-cors", cache: "no-store" }).then(
                () => {
                    if (m.released) return;
                    m.cors = false;
                    this.glue.log(1, `kompoz: ${m.src} can't be read with CORS: played without, its picture can't be drawn`);
                    v.removeAttribute("crossorigin");
                    v.src = m.src;
                    v.load();
                },
                () => rec("error", code === 4 ? 4 : 2, 0, encoded(message)),
            );
            return;
        }
        if (code !== 4) return rec("error", code, 1, encoded(message));
        // (The spec folds every failure before the metadata into code 4: a refused connection, an HTTP error, an
        // unknown container. A probe of the URL tells them apart: answered, the source; not, the network. A source of
        // the page's own — a Media Source's, a blob's, a data URL — has no server: it was there, the media is what
        // failed; a HEAD request of it fails whatever it holds.)
        if (m.streamed || !this.mediaServed(m.src)) return rec("error", 4, 1, encoded(message));
        fetch(m.src, { method: "HEAD", mode: "no-cors", cache: "no-store" }).then(
            () => rec("error", 4, 1, encoded(message)),
            () => rec("error", 4, 0, encoded(message)),
        );
    }

    // (stage 18) The element's source again (it failed a codec the browser takes now), from where it was; playing
    // if it was asked to.
    mediaRetry(handle) {
        const m = this.media.get(handle);
        if (!m || !m.src) return;
        const v = m.v;
        const at = v.currentTime || 0;
        if (at > 0) v.addEventListener("loadedmetadata", () => (v.currentTime = at), { once: true });
        v.src = m.src;
        v.load();
        if (m.playing) v.play().catch(() => {});
    }

    // Whether `src` is a server's (http or https, a relative URL the page's server's).
    mediaServed(src) {
        try {
            const protocol = new URL(src, location.href).protocol;
            return protocol === "http:" || protocol === "https:";
        } catch {
            return false;
        }
    }

    // The element's tracks (a line each: `<v|a|t>:<index>`, label, language, width, height, bitrate, selected),
    // its text tracks' cues watched: the shown one's as cues, the metadata ones' as timed metadata.
    mediaTracks(m, rec) {
        if (m.streamed) return;
        const v = m.v;
        const clean = (s) => String(s || "").replace(/[\t\n\r]/g, " ");
        const lines = [];
        const text = v.textTracks;
        for (let i = 0; text && i < text.length; i++) {
            const t = text[i];
            if (!t._kzWatched) {
                t._kzWatched = true;
                t.addEventListener("cuechange", () => this.mediaCues(m, t, rec));
            }
            if (t.kind === "metadata") {
                // (always read: its cues are timed metadata, not subtitles)
                if (t.mode === "disabled") t.mode = "hidden";
                continue;
            }
            lines.push(`t:${i}\t${clean(t.label)}\t${clean(t.language)}\t0\t0\t0\t${t.mode !== "disabled" ? 1 : 0}`);
        }
        const audio = v.audioTracks;
        for (let i = 0; audio && i < audio.length; i++) {
            const t = audio[i];
            lines.push(`a:${i}\t${clean(t.label)}\t${clean(t.language)}\t0\t0\t0\t${t.enabled ? 1 : 0}`);
        }
        const video = v.videoTracks;
        for (let i = 0; video && i < video.length; i++) {
            const t = video[i];
            const [w, h] = t.selected ? [v.videoWidth, v.videoHeight] : [0, 0];
            lines.push(`v:${i}\t${clean(t.label)}\t${clean(t.language)}\t${w}\t${h}\t0\t${t.selected ? 1 : 0}`);
        }
        const tracks = lines.join("\n");
        if (m.ready && tracks !== m.tracks) {
            m.tracks = tracks;
            rec("tracks", encoded(tracks));
        }
    }

    mediaCues(m, track, rec) {
        const cues = track.activeCues ? Array.from(track.activeCues) : [];
        if (track.kind === "metadata") {
            for (const cue of cues) {
                if (m.reported.has(cue)) continue;
                m.reported.add(cue);
                // (WebKit's DataCue: an ID3 frame's key and data; a VTTCue's text)
                const value = cue.value && typeof cue.value === "object" ? cue.value : null;
                const data = value ? (typeof value.data === "string" ? value.data : value.info || "") : cue.text || "";
                const start = Math.round(cue.startTime * 1000);
                const end = Number.isFinite(cue.endTime) ? Math.round(cue.endTime * 1000) : start;
                rec("metadata", encoded(cue.type || track.inBandMetadataTrackDispatchType || track.label || ""),
                    encoded((value && value.key) || ""), encoded(cue.id || ""), encoded(String(data)), start, end - start);
            }
            return;
        }
        if (track.mode === "disabled") return;
        rec("cues", encoded(cues.map((c) => c.text || "").join("\u0001")));
    }

    mediaSelect(handle, id) {
        const m = this.media.get(handle);
        if (!m) return;
        const [kind, index] = [id.split(":")[0], Number(id.split(":")[1])];
        const v = m.v;
        if (kind === "t" && v.textTracks) {
            // (shown by the app: "hidden", its cues read, nothing drawn by the browser)
            for (let i = 0; i < v.textTracks.length; i++) {
                const t = v.textTracks[i];
                if (t.kind !== "metadata") t.mode = i === index ? "hidden" : "disabled";
            }
        } else if (kind === "a" && v.audioTracks) {
            for (let i = 0; i < v.audioTracks.length; i++) v.audioTracks[i].enabled = i === index;
        } else if (kind === "v" && v.videoTracks && v.videoTracks[index]) {
            v.videoTracks[index].selected = true;
        }
        this.mediaTracks(m, (...f) => this.record("media", handle, ...f));
    }

    mediaClear(handle, kind) {
        const m = this.media.get(handle);
        if (!m) return;
        const v = m.v;
        const rec = (...f) => this.record("media", handle, ...f);
        if (kind === 2 && v.textTracks) {
            for (let i = 0; i < v.textTracks.length; i++) {
                if (v.textTracks[i].kind !== "metadata") v.textTracks[i].mode = "disabled";
            }
            rec("cues", "");
        } else if (kind === 1 && v.audioTracks) {
            // (the default: the first, as the element starts)
            for (let i = 0; i < v.audioTracks.length; i++) v.audioTracks[i].enabled = i === 0;
        } else if (kind === 0 && v.videoTracks && v.videoTracks.length) {
            v.videoTracks[0].selected = true;
        }
        this.mediaTracks(m, rec);
    }

    mediaPlay(handle) {
        const m = this.media.get(handle);
        if (!m) return;
        m.playing = true;
        const p = m.v.play();
        // (an autoplay policy refusing it fires no event: its promise says so)
        if (p && p.catch) {
            p.catch((e) => {
                if (!m.released && m.playing && e && e.name === "NotAllowedError") {
                    m.playing = false;
                    this.record("media", handle, "paused");
                }
            });
        }
    }

    mediaPause(handle) {
        const m = this.media.get(handle);
        if (!m) return;
        m.playing = false;
        m.v.pause();
    }

    mediaSeek(handle, ms, fast) {
        const m = this.media.get(handle);
        if (!m) return;
        m.ownSeeks++;
        m.mediaTime = -1; // (the frame shown is told again once one of the new place is)
        if (fast && typeof m.v.fastSeek === "function") m.v.fastSeek(ms / 1000);
        else m.v.currentTime = ms / 1000;
    }

    mediaSet(handle, what, value) {
        const m = this.media.get(handle);
        if (!m) return;
        const v = m.v;
        if (what === 0) v.volume = Math.min(1, Math.max(0, value));
        else if (what === 1) {
            m.rate = value;
            v.defaultPlaybackRate = value;
            v.playbackRate = m.fast ? value * MEDIA_SILENCE_RATE : value;
        } else if (what === 2) v.loop = !!value;
        // (the stream player's own move, not the app's seek: a live stream started at its edge, a gap at the start
        // stepped over; no `seeked` told for it)
        else if (what === 5) v.currentTime = value / 1000;
        else if (what === 4) {
            m.skip = !!value;
            this.mediaAudio(m);
        }
        else if (what === 3) {
            v.preservesPitch = !!value;
            if ("mozPreservesPitch" in v) v.mozPreservesPitch = !!value;
            if ("webkitPreservesPitch" in v) v.webkitPreservesPitch = !!value;
        }
    }

    // ---- KompozR's own sound (stage 18) ----
    //
    // The sound KompozR's own engine decodes (a media whose sound the browser doesn't play): an AudioContext per
    // stream, at the stream's rate where the browser allows it, the module's samples (interleaved floats) scheduled on
    // it as buffers one after another, a few hundred milliseconds ahead, at each turn of the platform's loop. Pausing
    // suspends the context (its time stands still, what is scheduled stays); a seek stops what is scheduled.
    //
    // A hidden page runs no animation frames and its timers are slowed: while one of these sounds plays there, the
    // turns come from a worker's timer (a worker's aren't slowed; its messages reach the page as they come), and the
    // sound is scheduled further ahead (soundTarget), so a late turn doesn't leave a gap.

    soundOpen(rate, channels) {
        const Ctx = window.AudioContext || window.webkitAudioContext;
        if (!Ctx) return 0;
        let ctx;
        try {
            ctx = new Ctx({ sampleRate: rate });
        } catch (e) {
            try {
                ctx = new Ctx();
            } catch (e2) {
                this.glue.log(1, `kompoz: no AudioContext (${e2 && e2.message}): no sound`);
                return 0;
            }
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
                `kompoz: media: KompozR's sound ${id}: the browser's context ${ctx.state} as it plays (its time ` +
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

    // The turns of a hidden page playing KompozR's sound: a worker's timer, or (where the page may make no worker) a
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

    // ---- The audio effects and silences (Nucleus's WebAudioGraph) ----
    //
    // The element's sound through a WebAudio graph: its source, the equalizer's peaking filters, the loudness gain,
    // an analyser (the output level) before the speakers; and an analyser of the source itself (the silences). Made
    // once the media is ready, when an effect or the skipping is first asked for: routing an element through WebAudio
    // silences a media of another origin that the server doesn't allow with CORS (the page may not read it), so such
    // a media gets no graph — no effects, no level, no skipping — and keeps its sound.

    // The loudness (dB) and the bands ("hz,dB" each, ';' between) asked for.
    mediaEffects(handle, gainDb, bands) {
        const m = this.media.get(handle);
        if (!m) return;
        m.fx = { gainDb, bands };
        this.mediaAudio(m);
    }

    // Makes the graph if it is wanted and may be, then sets its effects and the skipping.
    mediaAudio(m) {
        const flat = !m.fx || (m.fx.gainDb === 0 && !m.fx.bands);
        if (!m.graph && ((flat && !m.skip) || !m.ready || (m.crossOrigin && !m.cors))) return;
        const g = m.graph || (m.graph = this.mediaGraph(m));
        if (!g) return;
        const fx = m.fx || { gainDb: 0, bands: "" };
        g.source.disconnect();
        for (const f of g.filters) f.disconnect();
        g.filters = [];
        g.source.connect(g.input);
        let node = g.source;
        for (const band of fx.bands.split(";")) {
            if (!band) continue;
            const [hz, db] = band.split(",").map(Number);
            if (!(hz > 0) || hz >= g.ctx.sampleRate / 2 || db === 0) continue;
            const f = g.ctx.createBiquadFilter();
            f.type = "peaking";
            f.frequency.value = hz;
            f.Q.value = 1.41; // about an octave (the native engines' own)
            f.gain.value = db;
            node.connect(f);
            node = f;
            g.filters.push(f);
        }
        node.connect(g.gain);
        g.gain.gain.value = Math.pow(10, fx.gainDb / 20);
        if (m.skip && !m.skipTimer) m.skipTimer = setInterval(() => this.mediaSilence(m), 20);
        if (!m.skip && m.skipTimer) {
            clearInterval(m.skipTimer);
            m.skipTimer = 0;
            this.mediaFast(m, false);
        }
    }

    mediaGraph(m) {
        const Ctx = window.AudioContext || window.webkitAudioContext;
        if (!Ctx) return null;
        try {
            const ctx = new Ctx();
            const g = {
                ctx,
                source: ctx.createMediaElementSource(m.v),
                filters: [],
                gain: ctx.createGain(),
                output: ctx.createAnalyser(),
                input: ctx.createAnalyser(),
                silentSince: -1,
            };
            g.output.fftSize = 2048;
            g.input.fftSize = 512;
            g.gain.connect(g.output);
            g.output.connect(ctx.destination);
            // (made outside a user's gesture, the context starts suspended: playing resumes it)
            const resume = () => {
                if (ctx.state !== "running") ctx.resume().catch(() => {});
            };
            m.v.addEventListener("play", resume);
            m.listeners.push([m.v, "play", resume]);
            if (!m.v.paused) resume();
            return g;
        } catch (e) {
            this.glue.log(1, `kompoz: no WebAudio graph for the media (${e && e.message}): no audio effects`);
            return null;
        }
    }

    // The RMS level of the graph's output now, in dBFS (-100 for silence); NaN without a graph.
    mediaLevel(handle) {
        const m = this.media.get(handle);
        const g = m && m.graph;
        if (!g || g.ctx.state !== "running") return NaN;
        const data = new Float32Array(g.output.fftSize);
        g.output.getFloatTimeDomainData(data);
        let sum = 0;
        for (let i = 0; i < data.length; i++) sum += data[i] * data[i];
        const rms = Math.sqrt(sum / data.length);
        return rms > 0 ? Math.max(-100, 20 * Math.log10(rms)) : -100;
    }

    // Skipping silences: the element can't look ahead, so a silence is played fast instead of jumped over — once
    // the source has been silent (no sample reaching ExoPlayer's threshold, about -30 dBFS) for 100 ms, at
    // MEDIA_SILENCE_RATE times the rate asked (ExoPlayer keeps a fifth of a silence; above 4× browsers mute), back
    // to the rate asked at the first sound.
    mediaSilence(m) {
        const g = m.graph;
        if (!g || m.released) return;
        if (m.v.paused || g.ctx.state !== "running") {
            g.silentSince = -1;
            return this.mediaFast(m, false);
        }
        const data = new Float32Array(g.input.fftSize);
        g.input.getFloatTimeDomainData(data);
        let peak = 0;
        for (let i = 0; i < data.length; i++) peak = Math.max(peak, Math.abs(data[i]));
        const now = performance.now();
        if (peak >= 1024 / 32767) {
            g.silentSince = -1;
            return this.mediaFast(m, false);
        }
        if (g.silentSince < 0) g.silentSince = now;
        if (now - g.silentSince >= 100) this.mediaFast(m, true);
    }

    mediaFast(m, fast) {
        if (m.fast === fast) return;
        m.fast = fast;
        m.v.playbackRate = fast ? m.rate * MEDIA_SILENCE_RATE : m.rate;
    }

    // Whether the element may show another frame since it was last asked: its size packed (w << 16 | h), or 0.
    // ---- Adaptive streams over Media Source Extensions: KompozR's own HLS, DASH and Smooth Streaming player
    // (this library's web/stream.rs) decides; this opens, feeds and asks the MediaSource it says ------------

    mseOpen(id, handle) {
        const m = this.media.get(handle);
        const done = (ok) => {
            this.mediaJobs.set(id, new Uint8Array([ok ? 1 : 0]));
            this.record("media", id, "done");
        };
        if (!m || typeof MediaSource === "undefined") return done(false);
        const ms = new MediaSource();
        m.streamed = true;
        m.ms = ms;
        m.sbs = [];
        ms.addEventListener("sourceopen", () => done(!m.released), { once: true });
        const url = URL.createObjectURL(ms);
        m.urls.push(url);
        m.src = url;
        m.cors = false;
        m.v.removeAttribute("crossorigin");
        m.v.src = url;
    }

    mseAdd(handle, mime) {
        const m = this.media.get(handle);
        if (!m || !m.ms || m.ms.readyState !== "open") return -1;
        try {
            const sb = m.ms.addSourceBuffer(mime);
            m.sbs.push(sb);
            return m.sbs.length - 1;
        } catch (e) {
            this.glue.log(1, `kompoz: the browser takes no ${mime}: ${(e && e.message) || e}`);
            return -1;
        }
    }

    mseChange(handle, index, mime) {
        const m = this.media.get(handle);
        const sb = m && m.sbs && m.sbs[index];
        if (sb && typeof sb.changeType === "function") {
            try {
                sb.changeType(mime);
            } catch {}
        }
    }

    // An update of a buffer (append, remove), its job done with one byte: 0 done, 1 full (quota), 2 failed.
    mseUpdate(id, handle, index, start) {
        const m = this.media.get(handle);
        const sb = m && m.sbs && m.sbs[index];
        const done = (code) => {
            this.mediaJobs.set(id, new Uint8Array([code]));
            this.record("media", id, "done");
        };
        // (an element that failed — a browser with no sound output fails a stream's sound — updates nothing: its update
        // failed at once, or as it fails, not waited for)
        if (!sb || m.released || m.v.error) return done(2);
        let over = false;
        const finish = (code) => {
            if (over) return;
            over = true;
            sb.removeEventListener("updateend", ok);
            sb.removeEventListener("error", bad);
            m.v.removeEventListener("error", bad);
            done(code);
        };
        const ok = () => finish(0);
        const bad = () => finish(2);
        sb.addEventListener("updateend", ok);
        sb.addEventListener("error", bad);
        m.v.addEventListener("error", bad);
        try {
            start(sb);
        } catch (e) {
            finish(e && e.name === "QuotaExceededError" ? 1 : 2);
        }
    }

    mseBuffered(handle, index) {
        const m = this.media.get(handle);
        const sb = m && m.sbs && m.sbs[index];
        if (!sb) return this.glue.hold("");
        const out = [];
        try {
            const b = sb.buffered;
            for (let i = 0; i < b.length; i++) out.push(`${b.start(i) * 1000} ${b.end(i) * 1000}`);
        } catch {}
        return this.glue.hold(out.join(";"));
    }

    mseDuration(handle, ms) {
        const m = this.media.get(handle);
        if (!m || !m.ms || m.ms.readyState !== "open" || m.sbs.some((b) => b.updating)) return;
        try {
            m.ms.duration = ms < 0 ? Infinity : ms / 1000;
        } catch {}
    }

    mseLive(handle, start, end) {
        const m = this.media.get(handle);
        if (!m || !m.ms || m.ms.readyState !== "open" || typeof m.ms.setLiveSeekableRange !== "function") return;
        try {
            m.ms.setLiveSeekableRange(start / 1000, end / 1000);
        } catch {}
    }

    mseEnd(handle) {
        const m = this.media.get(handle);
        if (!m || !m.ms || m.ms.readyState !== "open" || m.sbs.some((b) => b.updating)) return;
        try {
            m.ms.endOfStream();
        } catch {}
    }

    // A stream's manifest or segment: the network's (its headers, a byte range), or a stored download's (Cache
    // Storage, its key). Its job: status, ms taken, the URL answered and the body (null: nothing answered).
    streamFetch(id, url, headers, from, to, cached) {
        const started = performance.now();
        const done = (status, answered, body) => {
            if (status === null) {
                this.mediaJobs.set(id, null);
            } else {
                const u = new TextEncoder().encode(answered);
                const out = new Uint8Array(8 + u.length + body.length);
                const view = new DataView(out.buffer);
                view.setUint16(0, status, true);
                view.setUint32(2, Math.round(performance.now() - started), true);
                view.setUint16(6, u.length, true);
                out.set(u, 8);
                out.set(body, 8 + u.length);
                this.mediaJobs.set(id, out);
            }
            this.record("media", id, "done");
        };
        const range = (b) => (from >= 0 ? b.subarray(from, to >= 0 ? to + 1 : b.length) : b);
        if (cached) {
            caches
                .open("kompoz-media-downloads")
                .then((c) => c.match(url))
                .then(async (r) => (r ? done(from >= 0 ? 206 : 200, url, range(new Uint8Array(await r.arrayBuffer()))) : done(404, url, new Uint8Array(0))))
                .catch(() => done(null));
            return;
        }
        const h = {};
        for (const line of headers.split("\n")) {
            const tab = line.indexOf("\t");
            if (tab > 0) h[line.substring(0, tab)] = line.substring(tab + 1);
        }
        if (from >= 0) h.Range = `bytes=${from}-${to >= 0 ? to : ""}`;
        fetch(url, { headers: h, cache: "no-store" })
            .then(async (r) => done(r.status, r.url || url, new Uint8Array(await r.arrayBuffer())))
            .catch(() => done(null));
    }

    // (stage 17 V9) A media file's first and last MiB (what its container says of its colours: a camera's log, Dolby
    // Vision's record; probe_media's first look): its length (8 bytes), the head's length (4), flags (4: 1 the server
    // gives ranges, 2 the length is the file's, not only what was read), the head, the tail. A server that ignores the
    // range gives its first MiB only (the rest of the body not read), one of another origin that doesn't expose
    // Content-Range no tail.
    mediaProbe(id, url, headerText) {
        const N = 1 << 20;
        const h = {};
        for (const line of headerText.split("\n")) {
            const tab = line.indexOf("\t");
            if (tab > 0) h[line.substring(0, tab)] = line.substring(tab + 1);
        }
        const part = async (range) => {
            const r = await fetch(url, { headers: { ...h, Range: range } });
            if (!r.ok || !r.body) return null;
            const ranged = r.status === 206;
            const total = ranged
                ? Number((r.headers.get("Content-Range") || "").split("/")[1])
                : Number(r.headers.get("Content-Length"));
            const reader = r.body.getReader();
            const chunks = [];
            let n = 0;
            while (n < N) {
                const { done, value } = await reader.read();
                if (done) break;
                chunks.push(value);
                n += value.length;
            }
            reader.cancel().catch(() => {});
            const bytes = new Uint8Array(Math.min(n, N));
            let at = 0;
            for (const c of chunks) {
                const take = Math.min(c.length, bytes.length - at);
                bytes.set(c.subarray(0, take), at);
                at += take;
            }
            const told = Number.isFinite(total) && total > 0;
            return { bytes, ranged, told, total: told ? total : n };
        };
        (async () => {
            const head = await part(`bytes=0-${N - 1}`);
            if (!head) return null;
            let tail = new Uint8Array(0);
            if (head.ranged && head.told && head.total > N) {
                // (not `bytes=-N`: another origin's server would be asked first whether it may be; with its end, as
                // KompozR's reads ask — a browser's element asks open ranges)
                const t = await part(`bytes=${head.total - N}-${head.total - 1}`);
                if (t && t.ranged) tail = t.bytes;
            }
            const out = new Uint8Array(16 + head.bytes.length + tail.length);
            const view = new DataView(out.buffer);
            view.setUint32(0, head.total % 4294967296, true);
            view.setUint32(4, Math.floor(head.total / 4294967296), true);
            view.setUint32(8, head.bytes.length, true);
            view.setUint32(12, (head.ranged ? 1 : 0) | (head.told ? 2 : 0), true);
            out.set(head.bytes, 16);
            out.set(tail, 16 + head.bytes.length);
            return out;
        })()
            .catch(() => null)
            .then((out) => {
                this.mediaJobs.set(id, out);
                this.record("media", id, "done");
            });
    }

    // A stored download's file played from Cache Storage.
    mediaCached(handle, key, mime) {
        const m = this.media.get(handle);
        if (!m) return;
        caches
            .open("kompoz-media-downloads")
            .then((c) => c.match(key))
            .then((r) => (r ? r.blob() : null))
            .then((b) => {
                if (m.released) return;
                if (!b) return this.record("media", handle, "error", 100 + 404, 1, "");
                const url = URL.createObjectURL(b.type ? b : new Blob([b], { type: mime }));
                m.urls.push(url);
                this.mediaAttach(m, url);
            })
            .catch(() => this.record("media", handle, "error", 0, 0, ""));
    }

    // (stage 18) A stored download's file read from Cache Storage: its first and last MiB as mediaProbe answers (the
    // length told, its ranges "given"), or (`whole`) all of it. A `done` record of `id`.
    mediaCachedRead(id, key, whole) {
        const N = 1 << 20;
        caches
            .open("kompoz-media-downloads")
            .then((c) => c.match(key))
            .then((r) => (r ? r.blob() : null))
            .then(async (b) => {
                if (!b) return null;
                if (whole) return new Uint8Array(await b.arrayBuffer());
                const head = new Uint8Array(await b.slice(0, N).arrayBuffer());
                const tail = b.size > N ? new Uint8Array(await b.slice(Math.max(N, b.size - N)).arrayBuffer()) : new Uint8Array(0);
                const out = new Uint8Array(16 + head.length + tail.length);
                const view = new DataView(out.buffer);
                view.setUint32(0, b.size % 4294967296, true);
                view.setUint32(4, Math.floor(b.size / 4294967296), true);
                view.setUint32(8, head.length, true);
                view.setUint32(12, 3, true);
                out.set(head, 16);
                out.set(tail, 16 + head.length);
                return out;
            })
            .catch(() => null)
            .then((out) => {
                this.mediaJobs.set(id, out);
                this.record("media", id, "done");
            });
    }

    storeJob(id, promise) {
        promise
            .then((ok) => this.mediaJobs.set(id, new Uint8Array([ok ? 1 : 0])))
            .catch(() => this.mediaJobs.set(id, new Uint8Array([0])))
            .then(() => this.record("media", id, "done"));
    }

    mediaFrame(handle) {
        const m = this.media.get(handle);
        if (!m || m.audioOnly || m.layer) return 0;
        const v = m.v;
        if (v.readyState < 2 || !v.videoWidth || !v.videoHeight) return 0;
        const fresh = m.dirty > 0 || m.frames !== m.seenFrames || v.currentTime !== m.lastTime;
        if (m.dirty > 0) m.dirty--;
        m.seenFrames = m.frames;
        m.lastTime = v.currentTime;
        return fresh ? ((Math.min(v.videoWidth, 0xffff) << 16) | Math.min(v.videoHeight, 0xffff)) >>> 0 : 0;
    }

    // (stage 17 V7) The element's video transfer, as WebCodecs' VideoFrame of it says (0 SDR, 2 PQ, 3 HLG), read
    // once it has a frame (and again after it was told a new source: `dirty`).
    mediaColor(handle) {
        const m = this.media.get(handle);
        if (!m || m.audioOnly) return 0;
        const v = m.v;
        if (v.readyState < 2 || typeof VideoFrame !== "function") return 0;
        if (m.transfer === undefined || m.transferFor !== v.currentSrc) {
            let transfer = 0;
            try {
                const frame = new VideoFrame(v);
                const t = frame.colorSpace?.transfer;
                transfer = t === "pq" ? 2 : t === "hlg" ? 3 : 0;
                frame.close();
            } catch (_) {
                transfer = 0;
            }
            m.transfer = transfer;
            m.transferFor = v.currentSrc;
        }
        return m.transfer;
    }

    // 0: frames shown and dropped, ms buffered ahead; 1: the seekable range (ms), empty for none.
    mediaInfo(handle, what) {
        const m = this.media.get(handle);
        if (!m) return this.glue.hold("");
        const v = m.v;
        if (what === 1) {
            const s = v.seekable;
            if (!s || !s.length) return this.glue.hold("");
            return this.glue.hold(`${s.start(0) * 1000} ${s.end(s.length - 1) * 1000}`);
        }
        const q = !m.audioOnly && v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality() : null;
        let ahead = 0;
        const t = v.currentTime;
        const b = v.buffered;
        for (let i = 0; b && i < b.length; i++) {
            if (b.start(i) <= t + 0.001 && t <= b.end(i)) ahead = b.end(i) - t;
        }
        return this.glue.hold(`${q ? q.totalVideoFrames : 0} ${q ? q.droppedVideoFrames : 0} ${ahead * 1000}`);
    }

    mediaDrop(handle) {
        const m = this.media.get(handle);
        if (!m) return;
        m.released = true;
        this.media.delete(handle);
        if (m.skipTimer) clearInterval(m.skipTimer);
        if (m.graph) m.graph.ctx.close().catch(() => {});
        for (const [target, type, f] of m.listeners) target.removeEventListener(type, f);
        m.listeners = [];
        m.v.pause();
        // (stage 19: out of the browser's picture-in-picture window, out of the page where it was put for it)
        if (document.pictureInPictureElement === m.v) document.exitPictureInPicture().catch(() => {});
        if (m.pipPlaced) m.v.remove();
        // (detaching the source is what makes the browser drop the connection and the decoder)
        m.v.removeAttribute("src");
        m.v.load();
        for (const url of m.urls) URL.revokeObjectURL(url);
        this.glue.release(handle);
    }

    // (stage 18) The element stops reading its source (KompozR's decoders show the picture and the media has no
    // sound to play): the browser drops the connection and its decoder; the element stays the session's (its handle
    // the records' key) and tells nothing more.
    mediaDetach(handle) {
        const m = this.media.get(handle);
        if (!m) return;
        m.ready = false;
        m.detached = true;
        m.v.pause();
        m.v.removeAttribute("src");
        m.v.load();
    }

    // (stage 18) The session's sound alone: its <video> replaced by an <audio> of the same source, where it was, as
    // fast and loud, playing if it did — KompozR shows the picture (a PREFER mode's), and an audio element decodes no
    // video. The handle stays the session's (its records' key). Not for a stream (its MediaSource is the element's).
    mediaAudioOnly(handle) {
        const m = this.media.get(handle);
        if (!m || m.audioOnly || m.detached || m.released || m.streamed) return;
        // (a source still on its way — fetched with the app's headers —: swapped once it is there)
        if (!m.src) {
            m.wantAudio = handle;
            return;
        }
        const old = m.v;
        const a = document.createElement("audio");
        for (const [target, type, f] of m.listeners) target.removeEventListener(type, f);
        m.listeners = [];
        if (m.graph) {
            m.graph.ctx.close().catch(() => {});
            m.graph = null;
        }
        a.controls = false;
        a.autoplay = false;
        a.preload = "auto";
        a.loop = old.loop;
        a.volume = old.volume;
        a.muted = old.muted;
        a.defaultPlaybackRate = old.defaultPlaybackRate;
        a.playbackRate = old.playbackRate;
        if ("preservesPitch" in old) a.preservesPitch = old.preservesPitch;
        if (m.cors) a.crossOrigin = "anonymous";
        const at = old.currentTime;
        const playing = m.playing;
        old.pause();
        old.removeAttribute("src");
        old.load();
        m.v = a;
        m.audioOnly = true;
        m.swapTime = at;
        this.glue.objects[handle] = a;
        this.mediaListen(m, handle);
        const resume = () => {
            m.swapSeek = at > 0;
            if (at > 0) a.currentTime = at;
            m.swapTime = undefined;
            if (m.playing) a.play().catch(() => {});
            this.mediaAudio(m);
        };
        a.addEventListener("loadedmetadata", resume, { once: true });
        a.src = m.src;
        a.load();
        if (playing) a.play().catch(() => {});
        this.glue.log(0, "kompoz: media: the element plays the sound alone (an <audio>): KompozR shows the picture");
    }

    // (stage 18) `url`'s body fetched whole with `headers` (`name\tvalue` lines): the file KompozR's decoders read
    // where the browser doesn't decode its video. A `media` record `done` with `id` once it is there.
    mediaFetchWith(id, url, headers) {
        const h = {};
        for (const line of headers ? headers.split("\n") : []) {
            const tab = line.indexOf("\t");
            if (tab > 0) h[line.substring(0, tab)] = line.substring(tab + 1);
        }
        fetch(url, headers ? { headers: h } : {})
            .then((r) => (r.ok ? r.arrayBuffer() : null))
            .catch(() => null)
            .then((b) => {
                this.mediaJobs.set(id, b ? new Uint8Array(b) : null);
                this.record("media", id, "done");
            });
    }

    // (stage 18) Whether WebCodecs' VideoDecoder decodes `codec` (`vp09.00.10.08`, `av01.0.04M.08`, `vp8`) at
    // `w` × `h`: a `done` record of `id`, its bytes [1] or none.
    codecsSupported(id, codec, w, h) {
        const done = (yes) => {
            this.mediaJobs.set(id, yes ? new Uint8Array([1]) : null);
            this.record("media", id, "done");
        };
        if (typeof VideoDecoder !== "function" || typeof EncodedVideoChunk !== "function") return done(false);
        VideoDecoder.isConfigSupported({ codec, codedWidth: w, codedHeight: h })
            .then((s) => done(!!(s && s.supported)), () => done(false));
    }

    // (stage 18) A WebCodecs decoder of `codec` for a session whose picture KompozR shows: its handle (0 if none
    // could be made). Rust feeds it the demuxer's coded frames (codecsDecode), and asks at each turn for the frame
    // due at the clock's time (codecsShow); the frame shown is the object of its own handle (`picture`, the
    // VideoBuffer::Web source the renderer copies with copyExternalImageToTexture, as an element's).
    codecsNew(codec, w, h) {
        if (typeof VideoDecoder !== "function") return 0;
        const r = {
            config: { codec, codedWidth: w, codedHeight: h, optimizeForLatency: true },
            frames: [],
            before: null,
            shown: null,
            target: null,
            flushed: false,
            failed: "",
            decoded: 0,
            dropped: 0,
            picture: 0,
            closed: false,
        };
        r.decoder = new VideoDecoder({
            output: (frame) => {
                if (r.closed) return frame.close();
                r.decoded++;
                // (after a seek: those before its target kept back, the last of them shown if none comes after)
                if (r.target !== null && frame.timestamp < r.target) {
                    if (r.before) r.before.close();
                    r.before = frame;
                    return;
                }
                let i = r.frames.length;
                while (i > 0 && r.frames[i - 1].timestamp > frame.timestamp) i--;
                r.frames.splice(i, 0, frame);
                this.schedule();
            },
            error: (e) => {
                r.failed = String((e && e.message) || e) || "error";
                this.glue.log(1, `kompoz: WebCodecs' decoder of ${codec} failed: ${r.failed}`);
                this.schedule();
            },
        });
        r.decoder.configure(r.config);
        // (a placeholder until a frame is shown: the renderer copies nothing of it)
        r.picture = this.glue.add({ kompozNoFrame: true });
        const handle = this.glue.add(r);
        return handle;
    }

    codecsDecode(handle, key, us, bytes) {
        const r = this.glue.get(handle);
        if (!r || r.closed || r.failed || r.decoder.state !== "configured") return;
        r.decoder.decode(new EncodedVideoChunk({ type: key ? "key" : "delta", timestamp: us, data: bytes }));
    }

    // The stream's end: what the decoder holds handed out.
    codecsFlush(handle) {
        const r = this.glue.get(handle);
        if (!r || r.closed || r.failed || r.decoder.state !== "configured") return;
        const decoder = r.decoder;
        decoder.flush().then(
            () => {
                if (r.decoder === decoder) r.flushed = true;
                this.schedule();
            },
            () => {},
        );
    }

    // A seek: what the decoder holds and the frames waiting forgotten; frames before `target` µs kept back (NaN:
    // a seek to the key frame, its first frame shown).
    codecsReset(handle, target) {
        const r = this.glue.get(handle);
        if (!r || r.closed) return;
        for (const f of r.frames) f.close();
        r.frames = [];
        if (r.before) r.before.close();
        r.before = null;
        r.flushed = false;
        r.target = Number.isFinite(target) ? target : null;
        if (r.failed) return;
        // (a decoder's flush under way is aborted by its reset: a new decoder's promise is the one waited for)
        r.decoder.reset();
        r.decoder.configure(r.config);
    }

    // How many frames are on their way or wait (the decoder's queue and the frames decoded, not shown yet).
    codecsQueued(handle) {
        const r = this.glue.get(handle);
        if (!r || r.closed) return 0;
        return (r.decoder.state === "configured" ? r.decoder.decodeQueueSize : 0) + r.frames.length;
    }

    // The frame due at `now` µs shown (`seeking`: the first one after the seek's target at once, whatever the time):
    // its time; -1 none now; -2 the stream's every frame shown; -3 the decoder failed.
    codecsShow(handle, now, seeking) {
        const r = this.glue.get(handle);
        if (!r || r.closed) return -1;
        if (r.failed) return -3;
        let due = null;
        if (seeking) {
            due = r.frames.shift() || null;
            // (a target between two frames: the frame on screen then, the one before it)
            if (due && r.before && r.target !== null && due.timestamp > r.target) {
                r.frames.unshift(due);
                due = r.before;
                r.before = null;
            }
            if (!due && r.flushed) {
                due = r.before;
                r.before = null;
                if (!due) return -2;
            }
            if (!due) return -1;
            if (r.before) r.before.close();
            r.before = null;
            r.target = null;
        } else {
            while (r.frames.length && r.frames[0].timestamp <= now) {
                if (due) {
                    due.close();
                    r.dropped++;
                }
                due = r.frames.shift();
            }
            if (!due) return r.flushed && !r.frames.length && r.decoder.decodeQueueSize === 0 ? -2 : -1;
        }
        const before = r.shown;
        r.shown = due;
        this.glue.objects[r.picture] = due;
        if (before) before.close();
        return due.timestamp;
    }

    // What a decoder knows: its shown frame's handle, width and height as shown, frames decoded and dropped.
    codecsInfo(handle) {
        const r = this.glue.get(handle);
        if (!r) return "";
        const f = r.shown;
        return `${r.picture} ${f ? f.displayWidth : 0} ${f ? f.displayHeight : 0} ${r.decoded} ${r.dropped}`;
    }

    codecsDrop(handle) {
        const r = this.glue.get(handle);
        if (!r) return;
        r.closed = true;
        for (const f of r.frames) f.close();
        r.frames = [];
        if (r.before) r.before.close();
        if (r.shown) r.shown.close();
        r.before = r.shown = null;
        try {
            if (r.decoder.state !== "closed") r.decoder.close();
        } catch {}
        this.glue.release(r.picture);
        this.glue.release(handle);
    }

    // ---- (stage 18) KompozR's decoding worker (decoder-worker.js, web/decoder_worker.rs) --------------------------
    //
    // A picture KompozR shows is decoded off the page's thread where the page can start a worker: the app's module,
    // compiled once, instantiated again in it — or, where the page is cross-origin isolated, the threaded decoding
    // module (kompoz-web-decoder's, shared memory), whose decoders run on several threads (Workers it starts). A session's `remote` here holds the frames it sent (a VideoFrame, or a
    // frame's planes and their description), shown as the module asks at each turn (remoteShow), the worker told what
    // was shown (`ack`) so that it decodes a few more. Each seek has a number; frames of an older one are let go of.

    // The worker (made the first time; null where the page can't have one: no Worker, no compiled module kept).
    decoderWorker() {
        if (this.dw !== undefined) return this.dw;
        this.dw = null;
        if (typeof Worker !== "function" || !this.glue.module) return null;
        try {
            const w = new Worker(new URL("decoder-worker.js", import.meta.url), { type: "module", name: "kompoz-decoder" });
            const dw = { w, remotes: new Map(), thumbs: new Map(), next: 1, broken: "" };
            w.onmessage = (e) => this.remoteMessage(dw, e.data);
            w.onerror = (e) => this.remoteBroken(dw, (e && e.message) || "the worker failed");
            // (a cross-origin isolated page's worker decodes on threads: the threaded module beside this script —
            // `cargo xtask web build --threads`' decoder-threads.wasm —, where it is; else the app's module, on one)
            const threads = self.crossOriginIsolated ? new URL("decoder-threads.wasm", import.meta.url).href : null;
            w.postMessage({ init: true, module: this.glue.module, threads, cores: navigator.hardwareConcurrency || 1 });
            this.dw = dw;
        } catch (e) {
            this.glue.log(1, `kompoz: media: no decoding worker: ${(e && e.message) || e}`);
        }
        return this.dw;
    }

    // The worker can't decode: each of its sessions failed (KompozR then decodes on the page's thread).
    remoteBroken(dw, why) {
        if (dw.broken) return;
        dw.broken = why || "broken";
        this.glue.log(1, `kompoz: media: the decoding worker: ${dw.broken}`);
        for (const r of dw.remotes.values()) {
            if (!r.path) r.path = "none";
            r.failed = r.failed || dw.broken;
        }
        for (const [id] of dw.thumbs) this.remoteThumbDone(dw, id, null);
        this.schedule();
    }

    remoteMessage(dw, m) {
        if (m.log) return this.glue.log(m.level ?? 1, m.log);
        if (m.broken) return this.remoteBroken(dw, m.broken);
        if (m.ready) return;
        if (m.thumb) return this.remoteThumbDone(dw, m.req, m.bytes);
        const r = dw.remotes.get(m.id);
        if (!r) {
            if (m.frame) m.frame.close();
            return;
        }
        if (m.opened) {
            r.path = m.path || "none";
        } else if (m.pcm) {
            if (m.gen === r.gen) r.pcm.push(m);
        } else if (m.frame || m.header) {
            if (m.gen !== r.gen) {
                if (m.frame) m.frame.close();
                return;
            }
            r.decoded++;
            const f = { ts: m.ts, frame: m.frame || null, header: m.header || null, data: m.data || null };
            let i = r.frames.length;
            while (i > 0 && r.frames[i - 1].ts > f.ts) i--;
            r.frames.splice(i, 0, f);
        } else if (m.seeked) {
            r.keys.set(m.gen, m.key);
            if (r.keys.size > 8) r.keys.delete(r.keys.keys().next().value);
        } else if (m.end) {
            if (m.gen === r.gen) r.flushed = true;
        } else if (m.failed) {
            r.failed = m.failed;
            this.glue.log(1, `kompoz: media: the worker's decoder failed: ${m.failed}`);
        }
        this.schedule();
    }

    // A source as the worker reads it: kind 0 a URL (`a`, its headers `b`, `len` bytes), 1 bytes (`a`), 2 a stored
    // download (its key `a`), 3 an adaptive stream's segments fed (remoteFeed). Resolved (a cached download's blob)
    // before it is sent.
    remoteSource(kind, a, b, len) {
        if (kind === 0) return Promise.resolve({ url: new URL(a, location.href).href, headers: b, len });
        if (kind === 1) return Promise.resolve({ blob: new Blob([a]) });
        return caches
            .open("kompoz-media-downloads")
            .then((c) => c.match(a))
            .then((r) => (r ? r.blob() : null))
            .then((blob) => (blob ? { blob } : null));
    }

    // A session's picture decoded by the worker: its handle (0: there is no worker). `force` 1 KompozR's decoders,
    // 2 WebCodecs' (0: WebCodecs where it decodes the codec).
    remoteNew(kind, a, b, len, force, threads) {
        const dw = this.decoderWorker();
        if (!dw || dw.broken) return 0;
        const id = dw.next++;
        const r = {
            dw,
            id,
            gen: 0,
            frames: [],
            shown: null,
            planes: null,
            path: "",
            failed: "",
            flushed: false,
            decoded: 0,
            dropped: 0,
            consumed: 0,
            lastAck: 0,
            keys: new Map(),
            picture: this.glue.add({ kompozNoFrame: true }),
        };
        dw.remotes.set(id, r);
        // (what is sent before the worker was told to open it — a seek — waits for that)
        const held = [];
        r.post = (m, transfer) => (r.sent ? dw.w.postMessage(m, transfer || []) : held.push([m, transfer || []]));
        const opened = (m) => {
            dw.w.postMessage(m);
            r.sent = true;
            for (const [m2, t] of held) dw.w.postMessage(m2, t);
            held.length = 0;
        };
        const forced = force === 1 ? "wasm" : force === 2 ? "webcodecs" : "";
        if (kind === 3) {
            opened({ openFed: true, id, force: forced, threads });
        } else {
            this.remoteSource(kind, a, b, len).then(
                (source) => {
                    if (r.closed) return;
                    if (!source) {
                        r.path = "none";
                        r.failed = "the stored file isn't there";
                        return this.schedule();
                    }
                    opened({ open: true, id, source, force: forced, threads });
                },
                (e) => {
                    r.path = "none";
                    r.failed = String((e && e.message) || e);
                    this.schedule();
                },
            );
        }
        r.handle = this.glue.add(r);
        return r.handle;
    }

    // (stage 18) A session's sound decoded by the worker (KompozR's sound decoders: its track `track` of a source as
    // remoteNew's), its samples taken by the module as they come (remoteSoundNext), the worker told how many were
    // taken so that it decodes more: its handle (0: there is no worker).
    remoteSoundNew(kind, a, b, len, track) {
        const dw = this.decoderWorker();
        if (!dw || dw.broken) return 0;
        const id = dw.next++;
        const r = { dw, id, gen: 0, sound: true, pcm: [], frames: [], path: "", failed: "", flushed: false, keys: new Map() };
        dw.remotes.set(id, r);
        const held = [];
        r.post = (m) => (r.sent ? dw.w.postMessage(m) : held.push(m));
        this.remoteSource(kind, a, b, len).then(
            (source) => {
                if (r.closed) return;
                if (!source) {
                    r.path = "none";
                    r.failed = "the stored file isn't there";
                    return this.schedule();
                }
                dw.w.postMessage({ soundOpen: true, id, source, track });
                r.sent = true;
                for (const m of held) dw.w.postMessage(m);
                held.length = 0;
            },
            (e) => {
                r.path = "none";
                r.failed = String((e && e.message) || e);
                this.schedule();
            },
        );
        r.handle = this.glue.add(r);
        return r.handle;
    }

    // Where a worker's sound stands: -1 opening, 0 it can't (or failed), 1 decoding, 2 every sample taken.
    remoteSoundState(handle) {
        const r = this.glue.get(handle);
        if (!r || r.failed) return 0;
        if (!r.path) return -1;
        if (r.path !== "wasm") return 0;
        return r.flushed && !r.pcm.length ? 2 : 1;
    }

    // A seek of a worker's sound (to the packet at or before `us`): what it sent before is let go of.
    remoteSoundSeek(handle, us) {
        const r = this.glue.get(handle);
        if (!r) return;
        r.gen++;
        r.pcm = [];
        r.flushed = false;
        r.post({ soundSeek: true, id: r.id, gen: r.gen, us });
    }

    // A worker's sound's next decoded packet, held for the module: its time (f64), rate and channels (u32 each), then
    // its samples (f32); none for now.
    remoteSoundNext(handle) {
        const r = this.glue.get(handle);
        const m = r && r.pcm.shift();
        if (!m) return this.glue.hold(null);
        const out = new Uint8Array(16 + m.samples.byteLength);
        const v = new DataView(out.buffer);
        v.setFloat64(0, m.ts, true);
        v.setUint32(8, m.rate, true);
        v.setUint32(12, m.channels, true);
        out.set(new Uint8Array(m.samples.buffer, m.samples.byteOffset, m.samples.byteLength), 16);
        r.post({ soundAck: true, id: r.id, gen: r.gen, frames: m.samples.length / m.channels });
        return this.glue.hold(out);
    }

    // Where it stands: -1 opening, 0 it can't (no decoder for it: KompozR decodes elsewhere), 1 KompozR's decoders
    // decode it in the worker, 2 WebCodecs does.
    remoteState(handle) {
        const r = this.glue.get(handle);
        if (!r) return 0;
        if (!r.path) return -1;
        return r.path === "wasm" ? 1 : r.path === "webcodecs" ? 2 : 0;
    }

    // A seek (exact, or to the key frame before `us`): its number.
    remoteSeek(handle, us, exact) {
        const r = this.glue.get(handle);
        if (!r) return 0;
        r.gen++;
        for (const f of r.frames) if (f.frame) f.frame.close();
        r.frames = [];
        r.flushed = false;
        r.consumed = 0;
        r.post({ seek: true, id: r.id, gen: r.gen, us, exact: !!exact });
        return r.gen;
    }

    // The key frame's time a seek of that number went to (NaN: not known yet, or none).
    remoteKey(handle, gen) {
        const r = this.glue.get(handle);
        const k = r && r.keys.get(gen);
        return typeof k === "number" ? k : NaN;
    }

    // The frame due at `now` µs (the clock running at `rate`) shown (`seeking`: the seek's first at once): its time;
    // -1 none now; -2 every frame shown; -3 the decoder failed.
    remoteShow(handle, now, rate, seeking) {
        const r = this.glue.get(handle);
        if (!r) return -1;
        if (r.failed) return -3;
        let due = null;
        if (seeking) {
            due = r.frames.shift() || null;
            if (due) r.consumed++;
            else if (r.flushed) return -2;
        } else {
            while (r.frames.length && r.frames[0].ts <= now) {
                if (due) {
                    if (due.frame) due.frame.close();
                    r.dropped++;
                }
                due = r.frames.shift();
                r.consumed++;
            }
        }
        // (the worker told what was shown, and the clock, now and then while nothing is)
        const t = performance.now();
        if (r.consumed > 0 || t - r.lastAck > 100) {
            if (r.sent) r.post({ ack: true, id: r.id, gen: r.gen, n: r.consumed, now, rate });
            r.consumed = 0;
            r.lastAck = t;
        }
        // (a picture that stands still for 2 s while its clock runs: what it waits for told, once a stall)
        if (!due && rate > 0 && !(r.flushed && !r.frames.length) && t - (r.lastDue || t) > 2000 && !r.stallTold) {
            r.stallTold = true;
            const first = r.frames.length ? r.frames[0].ts : "none";
            this.glue.log(
                1,
                `kompoz: media: the decoding worker's picture stands still: ${r.frames.length} frames waiting (the first at ${first} µs), the clock at ${now} µs, ${r.decoded} decoded`,
            );
        }
        if (due) {
            r.lastDue = t;
            r.stallTold = false;
        } else if (!r.lastDue) r.lastDue = t;
        if (!due) return r.flushed && !r.frames.length ? -2 : -1;
        const before = r.shown;
        r.shown = due;
        r.planes = due.frame ? null : due;
        this.glue.objects[r.picture] = due.frame || { kompozNoFrame: true };
        if (before && before.frame) before.frame.close();
        return due.ts;
    }

    // The frame shown: `picture w h decoded dropped kind` (kind 0 a VideoFrame, the picture's object; 1 planes).
    remoteInfo(handle) {
        const r = this.glue.get(handle);
        if (!r) return "";
        const s = r.shown;
        const f = s && s.frame;
        return `${r.picture} ${f ? f.displayWidth : 0} ${f ? f.displayHeight : 0} ${r.decoded} ${r.dropped} ${s && !f ? 1 : 0}`;
    }

    // The shown planes' description (what = 0) or bytes (1), for the module to take.
    remotePlanes(handle, what) {
        const r = this.glue.get(handle);
        const p = r && r.planes;
        if (!p) return this.glue.hold(null);
        const bytes = new Uint8Array(what === 0 ? p.header : p.data);
        if (what === 1) r.planes = null;
        return this.glue.hold(bytes);
    }

    // A segment of an adaptive stream's (with its initialization segment ahead), `end`: its last.
    remoteFeed(handle, bytes, end) {
        const r = this.glue.get(handle);
        if (!r) return;
        r.post({ feed: true, id: r.id, bytes: bytes.buffer, end: !!end }, [bytes.buffer]);
    }

    remoteDrop(handle) {
        const r = this.glue.get(handle);
        if (!r) return;
        r.closed = true;
        r.dw.remotes.delete(r.id);
        if (r.sent) r.dw.w.postMessage({ close: true, id: r.id });
        for (const f of r.frames) if (f.frame) f.frame.close();
        if (r.shown && r.shown.frame) r.shown.frame.close();
        r.frames = [];
        r.shown = null;
        r.pcm = [];
        if (r.picture) this.glue.release(r.picture);
        this.glue.release(handle);
    }

    // A thumbnail by KompozR's decoders in the worker (a source as remoteNew's): a `done` record of `id`, its bytes
    // (width, height, RGBA) or none.
    remoteThumbnail(id, kind, a, b, len, us, max) {
        const dw = this.decoderWorker();
        const done = (bytes) => {
            this.mediaJobs.set(id, bytes);
            this.record("media", id, "done");
        };
        if (!dw || dw.broken) return done(null);
        const req = dw.next++;
        dw.thumbs.set(req, done);
        this.remoteSource(kind, a, b, len).then(
            (source) => (source ? dw.w.postMessage({ thumb: true, req, source, us, max }) : this.remoteThumbDone(dw, req, null)),
            () => this.remoteThumbDone(dw, req, null),
        );
    }

    remoteThumbDone(dw, req, bytes) {
        const done = dw.thumbs.get(req);
        if (!done) return;
        dw.thumbs.delete(req);
        done(bytes ? new Uint8Array(bytes) : null);
    }

    // A thumbnail (Nucleus's grabFrame): `url` decoded in an element of its own, sought to `seconds`, the frame
    // drawn into a canvas fitted to `max`; its bytes (width, height, RGBA) kept for the module, a `thumbnail`
    // record told. `headers` fetch the file first; `blob` (a file the app holds) is played as it is.
    mediaThumbnail(id, url, seconds, max, headers, blob) {
        const v = document.createElement("video");
        v.muted = true;
        v.preload = "auto";
        v.crossOrigin = "anonymous";
        const urls = [];
        let finished = false;
        const finish = (bytes) => {
            if (finished) return;
            finished = true;
            v.removeAttribute("src");
            v.load();
            for (const u of urls) URL.revokeObjectURL(u);
            this.mediaJobs.set(id, bytes);
            this.record("media", id, "done");
        };
        v.addEventListener("error", () => finish(null));
        v.addEventListener(
            "loadeddata",
            () => {
                // (stage 18) Drawn once the sought frame is the element's: Chrome's `seeked` can come while it
                // still holds the frame before (the first), so a frame callback is waited for, or a little time.
                const draw = () => {
                    const [vw, vh] = [v.videoWidth, v.videoHeight];
                    if (!vw || !vh) return finish(null);
                    const k = Math.min(1, max / Math.max(vw, vh));
                    const [w, h] = [Math.max(1, Math.round(vw * k)), Math.max(1, Math.round(vh * k))];
                    const c = typeof OffscreenCanvas === "function" ? new OffscreenCanvas(w, h) : document.createElement("canvas");
                    c.width = w;
                    c.height = h;
                    const g = c.getContext("2d", { willReadFrequently: true });
                    try {
                        g.drawImage(v, 0, 0, w, h);
                        const pixels = g.getImageData(0, 0, w, h).data;
                        const bytes = new Uint8Array(8 + pixels.length);
                        const head = new DataView(bytes.buffer);
                        head.setUint32(0, w, true);
                        head.setUint32(4, h, true);
                        bytes.set(pixels, 8);
                        finish(bytes);
                    } catch (e) {
                        this.glue.log(1, `kompoz: a thumbnail of ${url} can't be read: ${(e && e.message) || e}`);
                        finish(null);
                    }
                };
                v.addEventListener(
                    "seeked",
                    () => {
                        let drawn = false;
                        const once = () => {
                            if (drawn) return;
                            drawn = true;
                            draw();
                        };
                        if (typeof v.requestVideoFrameCallback === "function") v.requestVideoFrameCallback(once);
                        setTimeout(once, 250);
                    },
                    { once: true },
                );
                const d = v.duration;
                v.currentTime = Number.isFinite(d) ? Math.min(seconds, Math.max(0, d - 0.001)) : seconds;
            },
            { once: true },
        );
        const play = (u) => {
            v.src = u;
            v.load();
        };
        if (blob) {
            const u = URL.createObjectURL(blob);
            urls.push(u);
            return play(u);
        }
        if (!headers) return play(url);
        const h = {};
        for (const line of headers.split("\n")) {
            const tab = line.indexOf("\t");
            if (tab > 0) h[line.substring(0, tab)] = line.substring(tab + 1);
        }
        fetch(url, { headers: h })
            .then((r) => {
                if (!r.ok) throw new Error(`HTTP ${r.status}`);
                return r.blob();
            })
            .then(
                (b) => {
                    const u = URL.createObjectURL(b);
                    urls.push(u);
                    play(u);
                },
                () => finish(null),
            );
    }


    // A session's <video> shown in layer `id` (filling it, stretched: stage 18, the layer is the picture's shape as
    // the app lays it out, its content scale applied — the box cuts what goes past), or (0) taken out again: its
    // frames then copied into the canvas as before.
    mediaLayer(handle, id) {
        const m = this.media.get(handle);
        if (!m || m.audioOnly) return 0;
        const l = id && this.layers ? this.layers.get(id) : null;
        if (l) {
            Object.assign(m.v.style, { position: "absolute", left: "0", top: "0", width: "100%", height: "100%",
                objectFit: "fill", display: "block" });
            l.inner.appendChild(m.v);
            m.layer = id;
        } else {
            m.v.remove();
            m.layer = 0;
            m.dirty = 2;
        }
        // (moved in the page, a playing element may pause: played on)
        if (m.playing) m.v.play().catch(() => {});
        return 1;
    }

    // (stage 19) Whether a session's <video> can go into the browser's own picture-in-picture window (the Picture-in-
    // Picture API: Chromium's, Safari's; Safari's older presentation mode); Firefox has neither (only its own
    // button on a <video> shown in the page).
    mediaPipSupported(handle) {
        const m = this.media.get(handle);
        if (!m || m.audioOnly) return 0;
        const v = m.v;
        if (document.pictureInPictureEnabled && typeof v.requestPictureInPicture === "function") return 1;
        return typeof v.webkitSupportsPresentationMode === "function" && v.webkitSupportsPresentationMode("picture-in-picture")
            ? 1
            : 0;
    }

    // A session's <video> into the browser's picture-in-picture window (`on`), or out of it: an element shown nowhere
    // in the page is put in it first, out of sight (the browser asks for an element of the document), taken out
    // again as the window closes; its opening and closing told as the session's `pip` records. A click's user
    // activation is needed: a refusal is told as closed.
    mediaPip(handle, on) {
        const m = this.media.get(handle);
        if (!m || m.audioOnly) return;
        const v = m.v;
        const rec = (active) => {
            if (!m.released) this.record("media", handle, "pip", active ? 1 : 0);
        };
        if (!m.pipListening) {
            m.pipListening = true;
            const left = () => {
                if (m.pipPlaced && !m.layer) {
                    v.remove();
                    m.pipPlaced = false;
                }
                rec(false);
            };
            v.addEventListener("enterpictureinpicture", () => rec(true));
            v.addEventListener("leavepictureinpicture", left);
            v.addEventListener("webkitpresentationmodechanged", () => {
                if (v.webkitPresentationMode === "picture-in-picture") rec(true);
                else left();
            });
        }
        const standard = document.pictureInPictureEnabled && typeof v.requestPictureInPicture === "function";
        if (!on) {
            if (standard && document.pictureInPictureElement === v) document.exitPictureInPicture().catch(() => {});
            else if (!standard && v.webkitPresentationMode === "picture-in-picture") v.webkitSetPresentationMode("inline");
            return;
        }
        if (!v.isConnected) {
            Object.assign(v.style, { position: "fixed", right: "0", bottom: "0", width: "2px", height: "2px",
                opacity: "0", pointerEvents: "none" });
            document.body.appendChild(v);
            m.pipPlaced = true;
            if (m.playing) v.play().catch(() => {});
        }
        const failed = (e) => {
            this.glue.log(1, `kompoz: the video's picture-in-picture: ${(e && e.message) || e}`);
            if (m.pipPlaced && !m.layer) {
                v.remove();
                m.pipPlaced = false;
            }
            rec(false);
        };
        try {
            if (standard) v.requestPictureInPicture().catch(failed);
            else v.webkitSetPresentationMode("picture-in-picture");
        } catch (e) {
            failed(e);
        }
    }

    // The library's imports (`s`: a string of the module's memory).
    webMediaImports(glue, s) {
        return {
            web_media_layer: (h, id) => this.mediaLayer(h, id),
            web_media_pip_supported: (h) => this.mediaPipSupported(h),
            web_media_pip: (h, on) => this.mediaPip(h, !!on),
            web_media_new: (audioOnly) => this.mediaNew(audioOnly),
            web_media_source: (h, up, ul, hp, hl) => this.mediaSource(h, s(up, ul), s(hp, hl)),
            web_media_bytes: (h, dp, dl, mp, ml) => this.mediaBytes(h, glue.view(dp, dl).slice(), s(mp, ml)),
            web_media_play: (h) => this.mediaPlay(h),
            web_media_pause: (h) => this.mediaPause(h),
            web_media_seek: (h, ms, fast) => this.mediaSeek(h, ms, fast),
            web_media_set: (h, what, value) => this.mediaSet(h, what, value),
            web_media_select: (h, p, l) => this.mediaSelect(h, s(p, l)),
            web_media_clear: (h, kind) => this.mediaClear(h, kind),
            web_media_time: (h) => {
                const m = this.media.get(h);
                if (!m) return 0;
                // (an element taking over from another: where that one was until it is there)
                return (m.swapTime !== undefined ? m.swapTime : m.v.currentTime) * 1000;
            },
            web_media_audio_only: (h) => this.mediaAudioOnly(h),
            web_media_retry: (h) => this.mediaRetry(h),
            web_media_preload: (h, all) => {
                const m = this.media.get(h);
                if (m && !m.released) m.v.preload = all ? "auto" : "metadata";
            },
            web_media_displayed: (h) => {
                const m = this.media.get(h);
                return m && m.mediaTime >= 0 ? m.mediaTime * 1000 : -1;
            },
            web_media_frame: (h) => this.mediaFrame(h),
            web_media_color: (h) => this.mediaColor(h),
            web_media_info: (h, what) => this.mediaInfo(h, what),
            web_media_fast_seek: (h) => {
                const m = this.media.get(h);
                return m && typeof m.v.fastSeek === "function" ? 1 : 0;
            },
            web_media_drop: (h) => this.mediaDrop(h),
            web_media_effects: (h, gain, bp, bl) => this.mediaEffects(h, gain, s(bp, bl)),
            web_media_level: (h) => this.mediaLevel(h),
            web_sound_open: (rate, channels) => this.soundOpen(rate, channels),
            web_sound_queue: (id, p, frames) => this.soundQueue(id, p, frames),
            web_sound_ahead: (id) => this.soundAhead(id),
            web_sound_time: (id) => this.soundTime(id),
            web_sound_run: (id, running) => this.soundRun(id, running),
            web_sound_flush: (id) => this.soundFlush(id),
            web_sound_latency: (id) => this.soundLatency(id),
            web_sound_close: (id) => this.soundClose(id),
            web_sound_target: () => this.soundTarget(),
            web_media_thumbnail: (id, up, ul, ms, max, hp, hl) =>
                this.mediaThumbnail(id, s(up, ul), ms / 1000, max, s(hp, hl), null),
            web_media_thumbnail_bytes: (id, dp, dl, mp, ml, ms, max) => {
                const mime = s(mp, ml);
                const blob = new Blob([glue.view(dp, dl).slice()], mime ? { type: mime } : {});
                this.mediaThumbnail(id, "", ms / 1000, max, "", blob);
            },
            web_media_fetch: (id, p, l) => {
                // (a subtitle file, any URL the page can fetch: a blob's, a relative one, another origin's with CORS)
                fetch(s(p, l))
                    .then((r) => (r.ok ? r.arrayBuffer() : null))
                    .catch(() => null)
                    .then((b) => {
                        this.mediaJobs.set(id, b ? new Uint8Array(b) : null);
                        this.record("media", id, "done");
                    });
            },
            web_media_probe: (id, up, ul, hp, hl) => this.mediaProbe(id, s(up, ul), s(hp, hl)),
            web_media_fetch_with: (id, up, ul, hp, hl) => this.mediaFetchWith(id, s(up, ul), s(hp, hl)),
            web_media_detach: (h) => this.mediaDetach(h),
            web_codecs_supported: (id, p, l, w, h) => this.codecsSupported(id, s(p, l), w, h),
            web_codecs_new: (p, l, w, h) => this.codecsNew(s(p, l), w, h),
            web_codecs_decode: (h, key, us, dp, dl) => this.codecsDecode(h, key, us, glue.view(dp, dl).slice()),
            web_codecs_flush: (h) => this.codecsFlush(h),
            web_codecs_reset: (h, target) => this.codecsReset(h, target),
            web_codecs_queued: (h) => this.codecsQueued(h),
            web_codecs_show: (h, now, seeking) => this.codecsShow(h, now, !!seeking),
            web_codecs_info: (h) => glue.hold(this.codecsInfo(h)),
            web_codecs_drop: (h) => this.codecsDrop(h),
            web_remote_new: (kind, ap, al, bp, bl, len, force, threads) =>
                this.remoteNew(kind, kind === 1 ? glue.view(ap, al).slice() : s(ap, al), s(bp, bl), len, force, threads),
            web_remote_state: (h) => this.remoteState(h),
            web_remote_seek: (h, us, exact) => this.remoteSeek(h, us, exact),
            web_remote_key: (h, gen) => this.remoteKey(h, gen),
            web_remote_show: (h, now, rate, seeking) => this.remoteShow(h, now, rate, !!seeking),
            web_remote_info: (h) => glue.hold(this.remoteInfo(h)),
            web_remote_planes: (h, what) => this.remotePlanes(h, what),
            web_remote_feed: (h, p, l, end) => this.remoteFeed(h, glue.view(p, l).slice(), end),
            web_remote_drop: (h) => this.remoteDrop(h),
            web_remote_sound_new: (kind, ap, al, bp, bl, len, track) =>
                this.remoteSoundNew(kind, kind === 1 ? glue.view(ap, al).slice() : s(ap, al), s(bp, bl), len, track),
            web_remote_sound_state: (h) => this.remoteSoundState(h),
            web_remote_sound_seek: (h, us) => this.remoteSoundSeek(h, us),
            web_remote_sound_next: (h) => this.remoteSoundNext(h),
            web_remote_thumbnail: (id, kind, ap, al, bp, bl, len, us, max) =>
                this.remoteThumbnail(id, kind, kind === 1 ? glue.view(ap, al).slice() : s(ap, al), s(bp, bl), len, us, max),
            // (the decoding worker's imports: its instance's, never the page's — decoder-worker.js gives them)
            web_dw_read: () => -1,
            web_dw_frame: () => {},
            web_dw_chunk: () => {},
            web_dw_reply: () => {},
            web_dw_pcm: () => {},
            web_media_can_play: (p, l) => {
                try {
                    return document.createElement("video").canPlayType(s(p, l)) !== "" ? 1 : 0;
                } catch (_) {
                    return 0;
                }
            },
            web_mse_supported: (p, l) =>
                typeof MediaSource !== "undefined" && MediaSource.isTypeSupported(s(p, l)) ? 1 : 0,
            web_mse_available: () =>
                typeof MediaSource !== "undefined" && typeof MediaSource.isTypeSupported === "function" ? 1 : 0,
            web_mse_open: (id, h) => this.mseOpen(id, h),
            web_mse_add: (h, p, l) => this.mseAdd(h, s(p, l)),
            web_mse_change: (h, b, p, l) => this.mseChange(h, b, s(p, l)),
            web_mse_append: (id, h, b, dp, dl) => {
                const bytes = glue.view(dp, dl).slice();
                this.mseUpdate(id, h, b, (sb) => sb.appendBuffer(bytes));
            },
            web_mse_remove: (id, h, b, start, end) =>
                this.mseUpdate(id, h, b, (sb) => sb.remove(start / 1000, end < 0 ? Infinity : end / 1000)),
            web_mse_buffered: (h, b) => this.mseBuffered(h, b),
            web_mse_duration: (h, ms) => this.mseDuration(h, ms),
            web_mse_live: (h, a, b) => this.mseLive(h, a, b),
            web_mse_end: (h) => this.mseEnd(h),
            web_stream_fetch: (id, up, ul, hp, hl, from, to, cached) =>
                this.streamFetch(id, s(up, ul), s(hp, hl), from, to, !!cached),
            web_media_cached: (h, kp, kl, mp, ml) => this.mediaCached(h, s(kp, kl), s(mp, ml)),
            web_media_cached_read: (id, kp, kl, whole) => this.mediaCachedRead(id, s(kp, kl), !!whole),
            web_store_put: (id, kp, kl, dp, dl) => {
                const key = s(kp, kl);
                const bytes = glue.view(dp, dl).slice();
                this.storeJob(id, caches.open("kompoz-media-downloads").then((c) => c.put(key, new Response(bytes))).then(() => true));
            },
            web_store_has: (id, kp, kl) => {
                const key = s(kp, kl);
                this.storeJob(id, caches.open("kompoz-media-downloads").then((c) => c.match(key)).then((r) => !!r));
            },
            web_store_delete: (id, pp, pl) => {
                const prefix = s(pp, pl);
                this.storeJob(
                    id,
                    caches.open("kompoz-media-downloads").then((c) =>
                        c.keys().then((keys) => Promise.all(keys.filter((k) => k.url.startsWith(prefix)).map((k) => c.delete(k))))).then(() => true),
                );
            },
            web_media_job_take: (id) => {
                const bytes = this.mediaJobs.get(id);
                this.mediaJobs.delete(id);
                return glue.hold(bytes || null);
            },
        };
    }
}

// The library's part of the page's glue (its imports; the platform's part made first).
export function imports(glue) {
    return libraryPart(glue, WebMedia, (platform, s) => {
        platform.media = new Map();
        platform.mediaJobs = new Map();
        platform.dw = undefined;
        // (KompozR's own sound's ticker as the page hides or shows again: see soundTicker)
        document.addEventListener("visibilitychange", () => {
            if (platform.sounds) platform.soundTicker();
        });
        return platform.webMediaImports(glue, s);
    });
}
