# Window Frame

A window that draws its own frame and title bar where the desktop asks apps for one, the system's frame everywhere
else. It is KompozR's `Window(ownFrame = true)` in Rust (`src/lib.rs`) and in Kotlin's syntax (`src/frame.kr`);
`FRAME_SYNTAX=kotlin` runs the Kotlin form of the same window.

The frame is drawn in the Yurt desktop's sessions (`XDG_CURRENT_DESKTOP` naming `Yurt`), or wherever
`KOMPOZ_OWN_FRAME=1` forces it; `KOMPOZ_OWN_FRAME=0` forces it off. Drawn, the window is undecorated and transparent,
its corners rounded by 12 dp with a soft shadow and a thin light edge, the desktop blurred behind it, and KompozR's
title bar (part of the glass, only Minimize, Maximize and Close at its end, in the app's Material theme's colors:
nothing in the app but `ownFrame = true`) is above the content. The switch **Tabs
in the title bar** (or `FRAME_TABBED=1` at the start) has the content place its own bar instead, in the app's theme,
with a tab row from the bar's start; without a frame of its own the tabs stay above the content.

```text
cargo run -p window-frame                                   (the system's frame, outside Yurt)
KOMPOZ_OWN_FRAME=1 cargo run -p window-frame                (its own frame, as in Yurt)
XDG_CURRENT_DESKTOP=Yurt FRAME_TABBED=1 FRAME_SYNTAX=kotlin cargo run -p window-frame
KOMPOZ_HEADLESS=1 KOMPOZ_OWN_FRAME=1 KOMPOZ_SCRIPT="wait 30; shot shot.png; quit" cargo run -p window-frame
```

## Environment

| Variable | Values | Default |
| --- | --- | --- |
| `KOMPOZ_OWN_FRAME` | `1`: the frame drawn anywhere; `0`: never (Yurt's too) | the desktop's: Yurt's sessions |
| `FRAME_TABBED` | `1` or `true`: start with the content's own bar and its tabs | `0` |
| `FRAME_SYNTAX` | `kotlin`: the Kotlin form | Rust |
