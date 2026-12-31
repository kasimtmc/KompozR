# Layer Panel

A panel along an edge of the screen that keeps the other windows out of its way, and a launcher in the middle that
takes the keyboard as it is clicked. It is KompozR's layer window (`Window(layer = WindowLayer(..))`) in Rust
(`src/lib.rs`) and in Kotlin's syntax (`src/shell.kr`); `LAYER_SYNTAX=kotlin` runs the Kotlin form of the same windows.
The panel is a light strip, 300 x 36 dp (along an edge the window is stretched; for `left` and `right` its thickness is
the 300 dp width), with an **Apps** button and a line saying its anchor, level, keyboard and reserve. **Apps** opens the
launcher (`Center`, `Overlay`, `OnDemand`, `close_on_escape`); click it, then Escape closes it.

```text
cargo run -p layer-panel
```

## Environment

| Variable | Values | Default |
| --- | --- | --- |
| `LAYER_ANCHOR` | `top`, `bottom`, `center`, `fill`, `start`, `end`, `top_start`, `top_end`, `bottom_start`, `bottom_end`, `left`, `right`, `top_left`, `top_right`, `bottom_left`, `bottom_right`; `none`: a plain undecorated window, no layer | `top` |
| `LAYER_LEVEL` | `background`, `bottom`, `top`, `overlay` | `top` |
| `LAYER_KEYBOARD` | `none`, `on_demand`, `exclusive` (the panel's; the launcher is always `on_demand`) | `none` |
| `LAYER_RESERVE` | `0` or `false`: no space reserved; `1` or `true` (an edge anchor reserves) | `1` |
| `LAYER_MARGIN` | dp (0 or more) from every edge it is anchored to | `0` |
| `LAYER_TRANSPARENT` | `1` or `true`: a transparent window, the panel 60 % opaque; `0` or `false` | `0` |
| `LAYER_CORNER` | dp (0 or more): the window's `corner_radius`; only with `LAYER_TRANSPARENT`, otherwise ignored | `0` |
| `LAYER_SHADOW` | `0` or `false`: none; `1` or `true`: a default shadow (16 dp blur, black 40 %); dp (0 or more): the shadow's blur radius; only with `LAYER_TRANSPARENT`, otherwise ignored | `0` |
| `LAYER_SYNTAX` | `kotlin`: the Kotlin form | Rust |
| `KOMPOZ_LAYOUT_DIRECTION` | `rtl`: relative anchors (`start`, `top_end` ...) flip | the system's language |

`LAYER_CORNER` and `LAYER_SHADOW` give the window's `corner_radius` and `shadow` (the panel is undecorated, so they
apply as soon as it is transparent); the Kotlin form reads them the same way. Without `LAYER_TRANSPARENT` they are
ignored (still checked for a valid value). Try `LAYER_TRANSPARENT=1 LAYER_CORNER=16 LAYER_SHADOW=1`.

A value that is not accepted ends the program with exit code 2 and a line naming the variable and what it accepts.

## Where it runs

- Wayland with wlr-layer-shell (KDE Plasma, Sway, Hyprland, cosmic-comp): a layer surface. Without it (GNOME): a plain
  undecorated window; it opens, it does not reserve space.
- X11: a dock window on an edge (with a strut where it reserves), a utility window in a corner, the middle or `Fill`.
- Windows, macOS: see docs/limits.md and the guide's part 10 ("Layer windows: panels and launchers").
- A plain transparent undecorated window, to compare with a layer one: `LAYER_ANCHOR=none LAYER_TRANSPARENT=1`.

## How to try it on Windows

Run it on the PC. Either build there with MSVC (`cargo build -p layer-panel`, the exe is
`target\debug\layer-panel.exe`; set a variable in PowerShell with `$env:LAYER_ANCHOR = "bottom"`, in cmd with
`set LAYER_ANCHOR=bottom`), or cross-build on Linux for the project's Windows target and copy the exe:

```text
cargo build -p layer-panel --target x86_64-pc-windows-gnu
# target/x86_64-pc-windows-gnu/debug/layer-panel.exe
```

Checks (the panel is the light strip):

1. Run it with no variable (top, reserving). The work area shrinks by the strip's height: maximize another window, its
   top edge stops under the strip. Try `LAYER_ANCHOR=bottom`, `left`, `right`: a maximized window stops at that edge.
2. The strip is not in the taskbar or Alt+Tab. Click it, then Alt+F4: the app ends and the work area is back at once; a
   maximized window grows to the edge again (`ABM_REMOVE`).
3. Hard kill: start it, End task in Task Manager. See whether the work area recovers. If it stays shrunk, report it
   (nothing can run `ABM_REMOVE` then, so it is up to Windows).
4. Change the resolution while it is up: the strip follows the new width, windows keep clear of it.
5. Change the display scale (100 % to 150 %) while it is up: the strip's thickness follows (36 dp) and the work area
   with it.
6. Move the taskbar to the same edge as the strip (the top): the strip sits next to the taskbar, not over it; move the
   taskbar again and the strip is placed again.
7. `LAYER_RESERVE=0`: no space reserved, a maximized window goes under the strip. `LAYER_LEVEL=bottom
   LAYER_RESERVE=0`: the strip is behind the other windows, and clicking it must not bring it in front of them.
   `LAYER_LEVEL=overlay`: in front of everything (topmost; a full-screen window too is not promised).
   With the strip reserving (`LAYER_RESERVE=1`, the `Top` level), play a video full screen in a browser: the strip
   goes behind it, and is in front again as the video leaves full screen (`ABN_FULLSCREENAPP`). Without reserving it
   stays in front of the video (docs/limits.md).
8. Margin: `LAYER_MARGIN=8`: the strip sits 8 dp in from the top, left and right of the screen, and the work area
   shrinks by the strip's height plus 8 dp.
9. **Apps**, then click the launcher: its keyboard focus is taken on the click; typing goes to it. Escape closes it,
   and the window that was in front before the launcher was clicked (another app's) is in front again, not the panel.
   The panel (`LAYER_KEYBOARD=none`) never takes the keyboard: clicking it leaves the focus in the other window.
   `LAYER_KEYBOARD=on_demand`: Escape in the panel, once clicked, does nothing (the panel doesn't ask for
   `close_on_escape`: the key is its content's).
10. `KOMPOZ_LAYOUT_DIRECTION=rtl` with `LAYER_ANCHOR=start`: the strip is on the right; `left` stays on the left.
11. Corners and shadow: `LAYER_TRANSPARENT=1 LAYER_CORNER=16 LAYER_SHADOW=1` (also `LAYER_SHADOW=24`, and with
    `LAYER_MARGIN=8`, `LAYER_ANCHOR=bottom`, `LAYER_SYNTAX=kotlin`). The AppBar (on Linux the exclusive zone or strut)
    reserves only the visible size of the panel (plus the margin), not the room of its shadow: a maximized window
    stops at the panel's edge. The shadow is visible around the panel, its corners are rounded with no square blur
    behind them, and a click on the shadow goes through to the window below. Without `LAYER_TRANSPARENT` the two
    variables change nothing.
