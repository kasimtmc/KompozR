// KompozR's DataStore on the web (kompoz-datastore's JavaScript: its web/ module is the Rust side): a store's file
// kept in the page's localStorage (kept across visits, per origin), its bytes as base64 under the file's key (which
// has the app's id). A part of the page's glue, loaded as the library is linked (`cargo xtask web`: the crate's
// `package.metadata.kompoz.web`). Its imports are the module's `web_datastore_get` and `web_datastore_set`.

import { libraryPart } from "./platform.js";

class WebDataStore {
    // The library's imports (`s`: a string of the module's memory).
    webDataStoreImports(glue, s) {
        return {
            // The bytes kept under the key, held as the glue's result (their length; -1: none kept; -2: the page's
            // storage can't be read: disabled, a sandboxed frame).
            web_datastore_get: (p, l) => {
                let v;
                try {
                    v = localStorage.getItem(s(p, l));
                } catch {
                    return -2;
                }
                if (v === null) return glue.hold(null);
                const binary = atob(v);
                const bytes = new Uint8Array(binary.length);
                for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
                return glue.hold(bytes);
            },
            // The bytes kept under the key (none are bytes too: an empty value, not a removal); 1 if they were (0: the
            // storage is full or can't be written).
            web_datastore_set: (kp, kl, dp, dl) => {
                const bytes = dl ? glue.view(dp, dl) : new Uint8Array(0);
                let binary = "";
                for (let i = 0; i < bytes.length; i += 0x8000) {
                    binary += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
                }
                try {
                    localStorage.setItem(s(kp, kl), btoa(binary));
                    return 1;
                } catch {
                    return 0;
                }
            },
        };
    }
}

// The library's part of the page's glue (its imports; the platform's part made first).
export function imports(glue) {
    return libraryPart(glue, WebDataStore, (platform, s) => platform.webDataStoreImports(glue, s));
}
