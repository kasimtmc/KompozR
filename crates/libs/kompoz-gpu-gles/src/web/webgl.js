// KompozR's WebGL 2 backend on the web (kompoz-gpu-gles' JavaScript: its Rust side is src/gl/web.rs): a part of the
// page's glue, loaded as the library is linked (`cargo xtask web`: the crate's `package.metadata.kompoz.web`; the
// page's libraries.js lists it). Its imports are the module's `gl_*`: a WebGL 2 context's calls, the context and its
// objects the glue's handles (0: none), each call naming its context. GL's enums are WebGL 2's numbers.

// The kinds of objects gl_create makes and gl_delete deletes (web.rs has the same numbers).
const KINDS = ["Texture", "Sampler", "Framebuffer", "Buffer", "VertexArray", "Shader", "Program", null, "Sync"];

const FLOAT = 0x1406;
const HALF_FLOAT = 0x140b;
const UNSIGNED_SHORT = 0x1403;
const UNSIGNED_INT = 0x1405;
const UNSIGNED_INT_2_10_10_10_REV = 0x8368;
const UNPACK_PREMULTIPLY_ALPHA_WEBGL = 0x9241;

export function imports(glue) {
    const get = (handle) => glue.get(handle);
    const memory = () => (glue.memory || glue.instance.exports.memory).buffer;
    // `length` bytes at `pointer` as the typed array of `type`'s texels (the memory viewed now).
    const typed = (type, pointer, length) => {
        const buffer = memory();
        switch (type) {
            case FLOAT:
                return new Float32Array(buffer, pointer, length / 4);
            case HALF_FLOAT:
            case UNSIGNED_SHORT:
                return new Uint16Array(buffer, pointer, length / 2);
            case UNSIGNED_INT:
            case UNSIGNED_INT_2_10_10_10_REV:
                return new Uint32Array(buffer, pointer, length / 4);
            default:
                return new Uint8Array(buffer, pointer, length);
        }
    };
    // Each context's last error message (a shader's log), held for gl_get_string(0).
    const logs = new WeakMap();
    const guard = (f, fallback = 0) => (...args) => {
        try {
            return f(...args);
        } catch (e) {
            glue.log(2, `WebGL: ${(e && e.message) || e}`);
            return fallback;
        }
    };

    // Why the last context wasn't made: the browser's `webglcontextcreationerror` message (its blocklist's reason, a
    // driver's failure), held for gl_context_error.
    let contextError = "";

    const calls = {
        gl_context: (canvas, alpha) => {
            const c = canvas ? get(canvas) : new OffscreenCanvas(1, 1);
            contextError = "";
            const told = (event) => {
                contextError = event.statusMessage || "";
            };
            c.addEventListener("webglcontextcreationerror", told);
            let gl = null;
            try {
                gl = c.getContext("webgl2", {
                    alpha: alpha !== 0,
                    premultipliedAlpha: true,
                    antialias: false,
                    depth: false,
                    stencil: false,
                    preserveDrawingBuffer: false,
                });
            } catch (e) {
                contextError = (e && e.message) || String(e);
            } finally {
                c.removeEventListener("webglcontextcreationerror", told);
            }
            if (!gl) {
                if (!contextError && typeof WebGL2RenderingContext !== "function") contextError = "no WebGL 2 here";
                glue.log(2, `WebGL 2: no context${contextError ? `: ${contextError}` : ""}`);
                return 0;
            }
            gl.kompozCanvas = c;
            return glue.add(gl);
        },
        gl_context_error: () => glue.hold(contextError),
        // (stage 17 V7's native layers: the page's count of those under the canvas, as WebGPU's canvas reads it)
        gl_canvas_layered: (context) => (Number(get(context).kompozCanvas.dataset?.kompozLayers || 0) > 0 ? 1 : 0),
        gl_release: (context) => glue.release(context),
        gl_extension: (context, pointer, length) => (get(context).getExtension(glue.string(pointer, length)) ? 1 : 0),
        gl_get_error: (context) => get(context).getError(),
        gl_get_integer: (context, pname) => Number(get(context).getParameter(pname)) | 0,
        gl_get_string: (context, name) => {
            const gl = get(context);
            if (name === 0) return glue.hold(logs.get(gl) ?? "");
            if (name === 0x1f01 || name === 0x1f00) {
                // (The real GPU's name where the browser tells it.)
                const info = gl.getExtension("WEBGL_debug_renderer_info");
                if (info) return glue.hold(String(gl.getParameter(name === 0x1f01 ? info.UNMASKED_RENDERER_WEBGL : info.UNMASKED_VENDOR_WEBGL)));
            }
            return glue.hold(String(gl.getParameter(name) ?? ""));
        },
        gl_context_lost: (context) => (get(context).isContextLost() ? 1 : 0),
        gl_canvas_size: (context, width, height) => {
            const c = get(context).kompozCanvas;
            if (c.width !== width) c.width = width;
            if (c.height !== height) c.height = height;
        },
        gl_enable: (context, cap, on) => (on ? get(context).enable(cap) : get(context).disable(cap)),
        gl_viewport: (context, x, y, w, h) => get(context).viewport(x, y, w, h),
        gl_scissor: (context, x, y, w, h) => get(context).scissor(x, y, w, h),
        gl_clear_color: (context, r, g, b, a) => get(context).clearColor(r, g, b, a),
        gl_clear: (context, mask) => get(context).clear(mask),
        gl_color_mask: (context, r, g, b, a) => get(context).colorMask(!!r, !!g, !!b, !!a),
        gl_blend: (context, sc, dc, sa, da, color, alpha) => {
            const gl = get(context);
            gl.blendFuncSeparate(sc, dc, sa, da);
            gl.blendEquationSeparate(color, alpha);
        },
        gl_create: (context, kind) => glue.add(get(context)[`create${KINDS[kind]}`]()),
        gl_delete: (context, kind, object) => {
            const o = get(object);
            if (o !== undefined && KINDS[kind]) get(context)[`delete${KINDS[kind]}`](o);
            glue.release(object);
        },
        gl_active_texture: (context, unit) => get(context).activeTexture(0x84c0 + unit),
        gl_bind_texture: (context, target, texture) => get(context).bindTexture(target, get(texture) ?? null),
        gl_tex_storage_2d: (context, target, levels, internal, w, h) =>
            get(context).texStorage2D(target, levels, internal, w, h),
        gl_tex_sub_image_2d: (context, level, x, y, w, h, format, type, pointer, length) =>
            get(context).texSubImage2D(0x0de1, level, x, y, w, h, format, type, typed(type, pointer, length)),
        gl_tex_sub_image_source: (context, source, x, y) => {
            const gl = get(context);
            const video = get(source);
            if (!video || (video.readyState !== undefined && video.readyState < 2)) return 0;
            gl.pixelStorei(UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
            try {
                gl.texSubImage2D(0x0de1, 0, x, y, 0x1908, 0x1401, video);
            } finally {
                gl.pixelStorei(UNPACK_PREMULTIPLY_ALPHA_WEBGL, false);
            }
            return 1;
        },
        gl_tex_parameter: (context, target, pname, value) => get(context).texParameteri(target, pname, value),
        gl_pixel_store: (context, pname, value) => get(context).pixelStorei(pname, value),
        gl_generate_mipmap: (context, target) => get(context).generateMipmap(target),
        gl_sampler_parameter: (context, sampler, pname, value) => get(context).samplerParameteri(get(sampler), pname, value),
        gl_bind_sampler: (context, unit, sampler) => get(context).bindSampler(unit, get(sampler) ?? null),
        gl_bind_framebuffer: (context, target, framebuffer) => get(context).bindFramebuffer(target, get(framebuffer) ?? null),
        gl_framebuffer_texture_2d: (context, target, attachment, texture, level) =>
            get(context).framebufferTexture2D(target, attachment, 0x0de1, get(texture), level),
        gl_check_framebuffer_status: (context, target) => get(context).checkFramebufferStatus(target),
        gl_blit_framebuffer: (context, pointer, mask, filter) => {
            const r = new Int32Array(memory(), pointer, 8);
            get(context).blitFramebuffer(r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7], mask, filter);
        },
        gl_invalidate_framebuffer: (context, target, attachment) => get(context).invalidateFramebuffer(target, [attachment]),
        gl_read_pixels: (context, x, y, w, h, format, type, pointer, length) =>
            get(context).readPixels(x, y, w, h, format, type, typed(type, pointer, length)),
        gl_bind_buffer: (context, target, buffer) => get(context).bindBuffer(target, get(buffer) ?? null),
        gl_buffer_data: (context, target, size, usage) => get(context).bufferData(target, size, usage),
        gl_buffer_sub_data: (context, target, offset, pointer, length) =>
            get(context).bufferSubData(target, offset, new Uint8Array(memory(), pointer, length)),
        gl_bind_buffer_range: (context, target, index, buffer, offset, size) =>
            get(context).bindBufferRange(target, index, get(buffer), offset, size),
        gl_bind_vertex_array: (context, array) => get(context).bindVertexArray(get(array) ?? null),
        gl_enable_vertex_attrib_array: (context, index) => get(context).enableVertexAttribArray(index),
        gl_vertex_attrib_pointer: (context, index, size, type, integer, stride, offset) =>
            integer
                ? get(context).vertexAttribIPointer(index, size, type, stride, offset)
                : get(context).vertexAttribPointer(index, size, type, false, stride, offset),
        gl_vertex_attrib_divisor: (context, index, divisor) => get(context).vertexAttribDivisor(index, divisor),
        gl_compile_shader: (context, type, pointer, length) => {
            const gl = get(context);
            const shader = gl.createShader(type);
            gl.shaderSource(shader, glue.string(pointer, length));
            gl.compileShader(shader);
            if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
                logs.set(gl, gl.getShaderInfoLog(shader) || "(no log)");
                gl.deleteShader(shader);
                return 0;
            }
            return glue.add(shader);
        },
        gl_link_program: (context, vertex, fragment) => {
            const gl = get(context);
            const program = gl.createProgram();
            gl.attachShader(program, get(vertex));
            gl.attachShader(program, get(fragment));
            gl.linkProgram(program);
            if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
                logs.set(gl, gl.getProgramInfoLog(program) || "(no log)");
                gl.deleteProgram(program);
                return 0;
            }
            return glue.add(program);
        },
        gl_use_program: (context, program) => get(context).useProgram(get(program) ?? null),
        gl_uniform_blocks: (context, program) =>
            get(context).getProgramParameter(get(program), 0x8a36 /* ACTIVE_UNIFORM_BLOCKS */) | 0,
        gl_uniform_location: (context, program, pointer, length) =>
            glue.add(get(context).getUniformLocation(get(program), glue.string(pointer, length))),
        gl_uniform_1i: (context, location, value) => get(context).uniform1i(get(location), value),
        gl_uniform_block_binding: (context, program, index, binding) =>
            get(context).uniformBlockBinding(get(program), index, binding),
        gl_draw_arrays_instanced: (context, mode, first, count, instances) =>
            get(context).drawArraysInstanced(mode, first, count, instances),
        gl_fence: (context) => glue.add(get(context).fenceSync(0x9117, 0)),
        gl_fence_signaled: (context, fence) => {
            const gl = get(context);
            return gl.getSyncParameter(get(fence), 0x9114 /* SYNC_STATUS */) === 0x9119 /* SIGNALED */ ? 1 : 0;
        },
        gl_flush: (context) => get(context).flush(),
        gl_finish: (context) => get(context).finish(),
    };
    const guarded = {};
    for (const [name, f] of Object.entries(calls)) {
        guarded[name] = guard(f, name === "gl_get_string" || name === "gl_context_error" ? -1 : 0);
    }
    return guarded;
}
