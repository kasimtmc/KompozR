// KompozR's haptics engine on the web (kompoz-haptics's JavaScript: its web/ module is the Rust side): a part of the
// page's glue, loaded as the library is linked (`cargo xtask web`: the crate's `package.metadata.kompoz.web`; the
// page's libraries.js lists it). Its imports are the module's `web_can_vibrate` and `web_vibrate_pattern`: the
// Vibration API. (The core's own short pulse for LocalHapticFeedback, `web_vibrate`, is the platform's.)

import { libraryPart } from "./platform.js";

class WebHaptics {
    // The library's imports (`s`: a string of the module's memory).
    webHapticsImports(s) {
        return {
            // (a computer's browser has the function too, and no motor: a device held in the hand only)
            web_can_vibrate: () => (navigator.vibrate && matchMedia("(pointer: coarse)").matches ? 1 : 0),
            web_vibrate_pattern: (p, l) => {
                const numbers = l ? s(p, l).split(",").map(Number) : [];
                return navigator.vibrate && navigator.vibrate(numbers) ? 1 : 0;
            },
        };
    }
}

// The library's part of the page's glue (its imports; the platform's part made first).
export function imports(glue) {
    return libraryPart(glue, WebHaptics, (platform, s) => platform.webHapticsImports(s));
}
