// FileKit's dialogs on the web (kompoz-filekit's JavaScript: its web/ module is the Rust side): the browser's file
// pickers. A part of the page's glue, loaded as the library is linked (`cargo xtask web`: the crate's
// `package.metadata.kompoz.web`; the page's libraries.js lists it). Its methods are the web platform's object's
// (platform.js's: `this` is it — its records, its glue, its `saveFile`), its imports the module's `web_file_pick`,
// `web_file_write` and `web_file_folder`. What was picked comes back as a `filepick` record, which the library's
// record handler takes.

import { encoded, libraryPart } from "./platform.js";

class WebFileKit {
    // ---- File dialogs (this library's web/mod.rs) ------------------------------------------------
    //
    // The browser's pickers: showOpenFilePicker, showDirectoryPicker and showSaveFilePicker where it has them (their
    // handles kept, so that what the app writes goes to the user's file), else a file input (what it picked read;
    // a save then a download of what is written, under its name). What was picked comes back as a `filepick` record:
    // the dialog's id, a transfer of its items (their paths under the pick, their bytes; folders as `dir` items), or
    // why it failed. Handles are kept by `<id>/<path>`, the app's file's key.

    pickTypes(accept) {
        if (!accept) return undefined;
        const parts = accept.split(",").filter((p) => p);
        const extensions = parts.filter((p) => p.startsWith("."));
        const types = {};
        if (extensions.length) types["application/octet-stream"] = extensions;
        for (const m of parts.filter((p) => !p.startsWith("."))) types[m] = [];
        return [{ description: accept, accept: types }];
    }

    async readDirectory(id, dir, path, items) {
        for await (const [name, h] of dir.entries()) {
            const at = `${path}/${name}`;
            this.fileHandles.set(`${id}/${at}`, h);
            if (h.kind === "file") {
                const f = await h.getFile();
                items.push({ kind: "file", mime: f.type, name: at, data: new Uint8Array(await f.arrayBuffer()) });
            } else {
                items.push({ kind: "dir", mime: "", name: at });
                await this.readDirectory(id, h, at, items);
            }
        }
    }

    // kind: 0 files to open, 1 a folder, 2 where to save.
    async pickFiles(id, kind, accept, multiple, name) {
        if (!this.fileHandles) this.fileHandles = new Map();
        const done = (items, error) =>
            this.record("filepick", id, items && items.length ? this.glue.add({ items }) : 0, encoded(error || ""));
        const aborted = (e) => e && e.name === "AbortError";
        try {
            if (kind === 2) {
                if (window.showSaveFilePicker) {
                    let handle;
                    try {
                        handle = await showSaveFilePicker({ suggestedName: name, types: this.pickTypes(accept) });
                    } catch (e) {
                        if (aborted(e)) return done([]);
                        throw e;
                    }
                    this.fileHandles.set(`${id}/${handle.name}`, handle);
                    return done([{ kind: "file", mime: "", name: handle.name }]);
                }
                // (no save picker: written, it is downloaded under its name)
                return done([{ kind: "file", mime: "", name: name || "file" }]);
            }
            if (kind === 1 && window.showDirectoryPicker) {
                let dir;
                try {
                    dir = await showDirectoryPicker({ mode: "readwrite" });
                } catch (e) {
                    if (aborted(e)) return done([]);
                    throw e;
                }
                const items = [{ kind: "dir", mime: "", name: dir.name }];
                this.fileHandles.set(`${id}/${dir.name}`, dir);
                await this.readDirectory(id, dir, dir.name, items);
                return done(items);
            }
            if (kind === 0 && window.showOpenFilePicker) {
                let handles;
                try {
                    handles = await showOpenFilePicker({ multiple: !!multiple, types: this.pickTypes(accept) });
                } catch (e) {
                    if (aborted(e)) return done([]);
                    throw e;
                }
                const items = [];
                for (const h of handles) {
                    const f = await h.getFile();
                    this.fileHandles.set(`${id}/${f.name}`, h);
                    items.push({ kind: "file", mime: f.type, name: f.name, data: new Uint8Array(await f.arrayBuffer()) });
                }
                return done(items);
            }
            const input = document.createElement("input");
            input.type = "file";
            input.accept = accept;
            input.multiple = !!multiple;
            if (kind === 1) input.webkitdirectory = true;
            let answered = false;
            input.addEventListener("change", async () => {
                if (answered) return;
                answered = true;
                const items = [];
                const files = [...input.files];
                // (a folder: the one picked, the first part of its files' paths; an empty one isn't told)
                if (kind === 1 && files.length) items.push({ kind: "dir", mime: "", name: files[0].webkitRelativePath.split("/")[0] });
                for (const f of files) {
                    const at = kind === 1 && f.webkitRelativePath ? f.webkitRelativePath : f.name;
                    const data = new Uint8Array(await f.arrayBuffer().catch(() => new ArrayBuffer(0)));
                    items.push({ kind: "file", mime: f.type, name: at, data });
                }
                done(items);
            });
            input.addEventListener("cancel", () => {
                if (!answered) {
                    answered = true;
                    done([]);
                }
            });
            input.click();
        } catch (e) {
            done(null, `kompoz: the browser's file dialog failed: ${(e && e.message) || e}`);
        }
    }

    // What the app wrote to a picked file (`key`: `<id>/<path>`): to the user's file through its handle (a new one
    // made in a picked folder's), else downloaded under its name.
    async fileWrite(key, bytes) {
        const handles = this.fileHandles || new Map();
        try {
            let handle = handles.get(key);
            if (!handle) {
                const slash = key.lastIndexOf("/");
                const dir = handles.get(key.substring(0, slash));
                if (dir && dir.kind === "directory") {
                    handle = await dir.getFileHandle(key.substring(slash + 1), { create: true });
                    handles.set(key, handle);
                }
            }
            if (handle && handle.kind === "file" && handle.createWritable) {
                const w = await handle.createWritable();
                await w.write(bytes);
                await w.close();
                return;
            }
        } catch (e) {
            this.glue.log(1, `kompoz: can't write ${key}: ${(e && e.message) || e}`);
            return;
        }
        this.saveFile(key, bytes);
    }

    // A folder made in a picked folder (through its handle), or an entry of one removed.
    async fileFolder(key, remove) {
        const handles = this.fileHandles || new Map();
        const slash = key.lastIndexOf("/");
        const dir = handles.get(key.substring(0, slash));
        if (!dir || dir.kind !== "directory") return;
        const name = key.substring(slash + 1);
        try {
            if (remove) {
                await dir.removeEntry(name, { recursive: true });
                for (const k of [...handles.keys()]) if (k === key || k.startsWith(`${key}/`)) handles.delete(k);
            } else {
                handles.set(key, await dir.getDirectoryHandle(name, { create: true }));
            }
        } catch (e) {
            this.glue.log(1, `kompoz: ${key}: ${(e && e.message) || e}`);
        }
    }

    fileKitImports(glue, s) {
        return {
            web_file_pick: (id, kind, ap, al, multiple, np, nl) => {
                this.pickFiles(id, kind, s(ap, al), multiple, s(np, nl));
            },
            web_file_write: (kp, kl, dp, dl) => {
                this.fileWrite(s(kp, kl), glue.view(dp, dl).slice());
            },
            web_file_folder: (kp, kl, remove) => {
                this.fileFolder(s(kp, kl), remove);
            },
        };
    }
}

// The library's part of the page's glue (its imports; the platform's part made first).
export function imports(glue) {
    return libraryPart(glue, WebFileKit, (platform, s) => platform.fileKitImports(glue, s));
}
