# Known limits of KompozR

What KompozR doesn't do yet, what is left for later on purpose, and what has only been checked on CI, under wine or
in an emulator rather than by hand on real hardware. Everything not listed here is meant to work as Compose's
does; a difference that isn't listed is a bug worth reporting.

## Distribution and signing

- Not published on crates.io: use KompozR from its git repository (or the release's source archive).
- No code-signing identities are used anywhere: macOS apps are signed ad hoc (Gatekeeper treats them as from an
  unidentified developer), Android APKs with the debug key unless the app's own keystore is given
  (`kompoz package android --release --keystore`), Windows programs are not signed. (stage 20) What a release signs
  is its `SHA256SUMS` alone, with KompozR's release key (signify's Ed25519, `SHA256SUMS.sig`), which the updater
  checks; no package's own signature comes from it.
- The editor plugins are not on the VS Code Marketplace or JetBrains Marketplace yet; they are built from
  `editors/`.
- The Flatpak is built locally from the app's program; nothing is published to Flathub.
- (stage 20) The prebuilt packages (GStreamer, WPE WebKit, libmpv, lavapipe and the Vulkan loader, the Android
  bridges) are files of the kompoz tool's `packages-1` release on GitHub, each checked by its SHA-256 as it is
  installed; they are not signed. What there is and isn't of them: "Packaging and release".

## Linux

- Input methods (text-input-v3, XIM) have not been tried by hand with a real fcitx5 or IBus.
- Not tried by hand on a real window: hovering and dragging scrollbars, moving through menus with the keyboard,
  drag icons across outputs of different scales, touch drags on X11.
- (stage 20) In a virtual machine whose mouse is the host's passed on (QEMU's GTK window with `virtio-tablet` or
  `usb-tablet`, and likewise a remote desktop), a host touchpad's tap-to-click double tap is a click, the third tap
  the double click: the host's libinput holds the first tap's release back and sends it with the second press right
  behind it, and the guest times them as they arrive, so the second press is under Compose's 40 ms double tap
  minimum time (the taps' own times are lost before the guest's compositor). A mouse's double click, a touchpad's
  physical click and a touchpad given to the guest itself (QEMU's `virtio-input-host-pci`) are double clicks.

## Linux (Wayland)

- A `Window`'s position and `alwaysOnTop` aren't followed: Wayland has no protocol for a client to set them.
- Tray panels (`Window(popup = …)`) use wlr-layer-shell where the compositor has it (KDE Plasma, Sway, Hyprland);
  elsewhere (GNOME) they are plain undecorated windows.
- (stage 21) Layer windows (`Window(layer = WindowLayer(…))`, the same wlr-layer-shell) are a plain undecorated window
  of their own size where the compositor has no layer-shell (GNOME): they cannot reserve space, stay in front, or take
  an edge. The compositor picks the output; the window cannot ask for one. KDE Plasma's kwin has run them (the display
  tests), and cosmic-comp 1.12, nested, has run a `Top` panel and a plain undecorated transparent window (2026-12-28);
  blur and a real DRM session there, and other layer-shell compositors (sway, Hyprland), have not been looked at.
  A reserving layer's exclusive zone is its thickness: the compositor adds its margin, so the other windows keep out
  of thickness + margin. An undecorated transparent layer with a `shadow` has its surface that much larger (the room
  for its shadow, cut to the margin on its edges): the compositor is given the margin less that room and the zone
  plus it, so the room kept is the same, as long as the compositor adds its margin to the zone (wlroots, Smithay and
  KWin do; one that doesn't keeps out of the thickness and the room alone). The shadow and its room take no clicks.
  A layer whose output goes (the compositor's `closed`) is opened again on the output the compositor picks, its
  content kept: tried on a kwin of two virtual outputs turned off in turn; KWin won't turn every output off, so the
  wait for one to come back where none is left has had unit tests only.
- (stage 21) A layer window's `LayerKeyboard::OnDemand` needs wlr-layer-shell version 4: on an older compositor, which
  knows only all of the keyboard or none, it takes none (rather than all of it as it opens, from every other window
  until it closes), so such a layer is never typed into; one that must take the keys there is `Exclusive`.
- (stage 21) `LayerKeyboard::Exclusive` keeps the keyboard until the layer closes only on the `Top` and `Overlay`
  layers (the protocol's rule); on `Bottom` and `Background` the compositor may move the focus as for other windows.
- A `MenuBar` goes to the desktop's global menu only on KDE Plasma (its appmenu protocol), not on other desktops.
- Input methods can't commit rich content (images, files): text-input-v3 carries text only.
- The PRIMARY selection (middle-click paste) is not supported, as in Compose for Desktop.
- (stage 20) Without ext-data-control or wlr-data-control (GNOME's Mutter, Weston) the app can copy only while a window
  of its own has the keyboard: wl_data_device's selection is taken from the focused client alone. With either (KDE
  Plasma, wlroots compositors) it copies in the background and with no window open too.
- (stage 20) An undecorated window's shadow (`Window(shadow = …)`) and rounded corners were read back from what KDE
  Plasma's kwin shows (its own run in the display tests); GNOME's Mutter, Sway and Weston were not looked at. Its
  input region is set as the shadow's room and the rounded corners need; a click through them to the window behind
  can't be scripted on the test compositor (the app's own script clicks inside the app) and wasn't tried by hand.

## Linux (X11)

- Graphics tablets are not read as styluses on X11 (no pressure or eraser); Wayland's tablet-v2 is.
- The clipboard doesn't answer the `MULTIPLE` and `TIMESTAMP` targets.
- Opening the X input method switches the process's locale for a moment (as SDL does), which is unsafe if
  another thread reads the locale at that time.
- (stage 20) An undecorated window's shadow and rounded corners on X11 need a compositing manager (its 32-bit
  visual) and the X Shape extension for its input; `_GTK_FRAME_EXTENTS` (the window's geometry without the shadow's
  room) is followed by KWin, Mutter and the GTK-aware window managers, others place and snap the room with it. They
  were tested under XWayland only, not by hand on Xorg.
- (stage 20) A touchpad's tap-to-click double tap under Xorg may be a click: Xorg's libinput driver stamps events as
  it posts them, so the first tap's release, held back by libinput, has the next press's time, under Compose's 40 ms
  double tap minimum time. On Wayland the compositor's times are the taps' own and it is a double click.
- (stage 21) A layer window (`Window(layer = …)`) on an edge (`Top`, `Bottom`, `Start`, `End`, `Left`, `Right`) is a
  dock window whether or not it reserves space (with `_NET_WM_STRUT_PARTIAL` where it does); a corner, `Center` or
  `Fill` one is an undecorated utility window. It goes on RandR's primary monitor, placed against the whole monitor,
  not the work area (`_NET_WORKAREA`): it overlaps a desktop's own panel on the same edge, and two reserving layers
  on one edge are not stacked. X11 has two levels only: `Top` and `Overlay` are both `_NET_WM_STATE_ABOVE`,
  `Background` and `Bottom` both `_NET_WM_STATE_BELOW`. The keyboard: `Exclusive` is activated as it opens
  (`_NET_ACTIVE_WINDOW`), `OnDemand` is not focused as it maps (`_NET_WM_USER_TIME` 0), `None` never (WM_HINTS'
  input off); a window manager may still refuse a dock the focus, and the user can click another window away from an
  `Exclusive` one. A reserving layer on an edge between two monitors (the left one's right edge, the lower one's top
  edge) reserves nothing: EWMH's struts are counted from the screen's edge, so `_NET_WM_STRUT_PARTIAL` there would
  take the neighbouring monitor's whole width or height too. Its margin and size are dp, placed in pixels again as
  `Xft.dpi` changes (the display tests'). How a window manager treats the strut, the levels and the focus was checked
  under XWayland only, not by hand on Xorg.

## Windows

Windows has been run on GitHub's `windows-latest` runners, under wine, and (stage 18) on one real PC (Windows 11, Ryzen 5
7600, Radeon RX 6600 and the Ryzen's Radeon iGPU): its media (Media Foundation's and KompozR's decoders, HDR10, HLG,
Dolby Vision, the native video layer, the sound, Bluetooth headphones), the platform crate's tests and the showcase,
looked at by hand; (stage 20) on that PC again (Windows 11 25H2) the showcase with Microsoft's Japanese input method,
Narrator and NVDA. The rest below has not been tried by hand.

- Pens (pressure curve, eraser, barrel button, hover), touch screens and precision touchpads (pinch, pan, fling):
  CI only injects one touch tap and one pen press.
- Input methods: (stage 20) real TSF text services were tried on the PC in the showcase's text field: Microsoft's
  Japanese IME (the composition underlined in the field, the candidate window beside the caret, the commit), and
  Microsoft's Chinese (Simplified, Pinyin) and Korean IMEs. Reconversion, the touch keyboard, the handwriting panel,
  voice typing and IMM32 input methods have not been tried.
- Drag and drop with Explorer, Outlook, browsers and Word, and drag images, have not been tried by hand.
- UI Automation: (stage 20) Narrator and NVDA read the showcase on the PC (buttons, fields and checkboxes by Tab;
  every element under the mouse once Narrator's setting to read with the mouse is on). Accessibility Insights has not
  been tried; scroll percentages of right-to-left horizontal lists are not mirrored.
- Theme, accent and wallpaper changes from Settings, slideshow and per-monitor wallpapers; high contrast is
  unit-tested only.
- Window chrome (snap layouts flyout, Mica, dark captions, transparent windows) is checked by CI tests only; with
  `KOMPOZ_DECORATIONS=kompoz`, Windows 10's thin top border is not painted. (stage 20) An undecorated window's
  resize band, its title bar's buttons told to Windows (`Modifier.windowCaptionButton`: the snap layouts over the
  app's Maximize), the shadow's room letting the pointer through and an opaque undecorated window's rounded corners
  (Windows 11's own radius: `cornerRadius` only turns them on there) are unit-tested and checked by CI's real
  Windows only, not by hand. A layered window (wine) hit-tests its pixels' alpha itself: there the resize band is only
  where the window draws.
- A transparent window is shown through DirectComposition (no frame read back where the renderer's adapter shares
  its textures; read back and uploaded where it doesn't, as on CI's lavapipe); where DirectComposition can't be had
  (wine) it is a layered window, its whole frame read back at every changed frame. Its clicks over what it doesn't
  draw go to the window behind it, as a layered window's do. What counts as drawn is told from the frame's drawings
  without reading pixels back: shapes, strokes and clips by their geometry (outside a rounded card's corner the
  click goes through), but text, images and what is in a layer with an effect or a stretch by their boxes, so a
  transparent pixel of an image or between a text's glyphs takes the click where a layered window's wouldn't. The
  real mouse's click through it to another program's window is checked by CI's real Windows only.
- Tray icons in the real notification area, toasts and the notification center, Explorer restarts, focus assist,
  per-monitor DPI changes and multi-monitor work areas have not been tried by hand.
- Loading the shipped lavapipe directly in an elevated process is only exercised on CI.
- (stage 21) A layer window (`Window(layer = …)`) is a `WS_EX_TOOLWINDOW` window, an AppBar (`ABM_NEW`, `ABM_SETPOS`,
  `ABM_ACTIVATE`, `ABM_WINDOWPOSCHANGED`, `ABM_REMOVE`, also on `WM_DESTROY`) where it reserves space, on the primary
  monitor. `Background` and `Bottom` are both `HWND_BOTTOM`
  (Windows has no layer between the desktop's icons and the windows), and `Overlay` is only topmost: there is no level
  above the taskbar's. A `Top` layer that reserves space (an AppBar) goes right behind a full-screen app on its own
  monitor while one is up (`ABN_FULLSCREENAPP`, the foreground window then; still above the ordinary windows) and is
  topmost again after; if the shell never says the app is gone, there is no fallback: it stays not topmost until it is
  opened again; one that doesn't reserve gets no such word from the shell and stays above full-screen apps (a borderless
  video or game), as `Overlay` does. `Exclusive` takes the keyboard as the layer opens; the user can click another
  window and take it. A layer that has the foreground as it closes hands it, before it is destroyed, to the window it
  took it from (as it opened `Exclusive`, was clicked or touched, or brought to the front), if that window is still
  there (the same handle of the same thread) and shown; else to the nearest window below it that Windows would pick
  itself (no tool window, such as the taskbar or another topmost overlay, none of no size); never to a
  `LayerKeyboard::None` layer. Left to the system, on Windows 11 the None panel took the foreground after the launcher
  closed (seen on a real PC); under wine the window below the closing one is activated, the panel. A click on a None
  layer is answered `MA_NOACTIVATE`, and `to_front` only raises it. The window test ran under wine; another app's
  window as the one given back is to try by hand on a real PC (`examples/layer-panel`). The AppBar's behaviour has had
  the unit tests and a run under wine (where it opens, with no appbar to see), not a real PC: a panel's work area
  after the process is killed (no `ABM_REMOVE`), the taskbar at the same edge, resolution and scale changes are in
  `examples/layer-panel`'s README to try by hand.
- (stage 21) A layer window's corners (`cornerRadius`) on Windows are DWM's (`DWMWA_WINDOW_CORNER_PREFERENCE`): DWM
  draws them square while the window touches the screen's edge (a panel on an edge with no margin), and round once it
  doesn't (a margin, or `Center`). Its shadow and the space it reserves are KompozR's and stay as they are.

## macOS

macOS has only run on GitHub's virtual Macs (Apple's paravirtual Metal device), never on a real Mac.

- VoiceOver has run only on CI's virtual Mac. Each run checks a test window read from another process through the
  Accessibility API, as VoiceOver reads it (roles, labels, values, frames, parents, actions, focus, Tab,
  notifications), and VoiceOver's cursor moved over it (what it says, its action on a button and a switch). The
  rotor, quick nav, the trackpad commander, braille, lists, grids, dialogs and scrolling with VoiceOver, Accessibility
  Inspector and a real Mac have not been tried.
- Input methods: the press-and-hold accent menu, Japanese reconversion away from the caret and dictation
  corrections have not been tried.
- Status items and notifications by hand (real clicks, the dark menu bar, the permission prompt, banners) and window
  positions on several displays have not been tried.
- On CI some window-state steps (minimize, full screen, activation) may be skipped by the virtual Mac; those steps
  then prove nothing.
- A pen's tilt is read but not passed on (pointer events carry pressure only, as Compose's).
- (stage 20) An undecorated window's shadow is macOS's own, of what the window paints: `Window(shadow = …)` turns it
  on or off, its radius, color, offset and spread aren't followed. The resize band and the title bar's double click
  (System Settings' `AppleActionOnDoubleClick`) were checked on CI's virtual Mac only; macOS has no window menu for
  the right click.
- (stage 20) The double click time (`NSEvent.doubleClickInterval`) is read as the metrics are updated: AppKit tells no
  change of it, so a change in System Settings reaches an open window with its next metrics change.
- (stage 21) A layer window (`Window(layer = …)`) sits at a window level (`Background` just above the desktop picture,
  below its icons, `Bottom` just below the normal windows, `Top` at the utility panels' level, above the app windows but
  below the Dock and the menu bar, `Overlay` above the Dock and the menu bar) on every space, on the primary screen's
  visible area (below the menu bar, beside the Dock; `Fill` is that area). `reserve_space` reserves nothing: macOS has
  no API for a window to make the other apps keep off its edge, so maximized windows can cover the panel's area (a `Top`
  panel stays above them, but they are not shrunk). A `Background` or `Bottom` layer sits below the app windows and can
  be hidden under them; a window with `LayerKeyboard::None` never becomes key, and an `Exclusive` one is key as it opens
  but the user can click another window and take it. The layer is placed again as the screens change (resolution, Dock
  size), but a Dock that hides and shows itself may be followed late. It is not shown over another app's full-screen
  space (no `FullScreenAuxiliary`), and `Overlay` may not show over a full-screen app. Never run on a real Mac.

## Android

Android has been tried by hand on one phone (Xiaomi 14 Ultra) and on the API 34 emulator in CI.

- Not tried on a device: a real autofill service, live translation, content capture, the long-screenshot UI, ADPF,
  frame-rate vote categories, drags from and to other apps. (Stage 20, 2026-12-25: the showcase's colors from the
  phone's real wallpaper (`kompoz-wallpaper-color-scheme`) and its video in picture-in-picture (`kompoz-pip`) were
  tried on it.)
- Stylus handwriting and stylus gestures (API 34+) are untested on any device: the phone has no stylus and the
  emulator can't simulate one.
- (stage 20) A device whose Vulkan driver is missing or on the broken-driver list draws through OpenGL ES 3 where
  the app added the `gles` library (kompoz-gpu-gles); without it, it isn't supported. The OpenGL ES backend has run on
  one phone (Xiaomi 14 Ultra, Adreno 750, `KOMPOZ_GPU=gles`): it draws, and its EGL surface is made again as the
  SurfaceView's window changes (turned, sent to the background and back); not on the emulator, nor on a device
  without Vulkan.
- Each popup and dialog has its own `WindowInfo` (as Compose's own windows), but its window focus is KompozR's: the
  topmost focusable one is focused while the activity's window is; a popup that shows above a dialog the system draws
  (another app's, the input method's picker) isn't told apart.
- An activity made again in the same process keeps the app's composition and all its state; what lives in the
  activity's own objects of an app's Java or Kotlin code (fields of its `KompozActivity` subclass) is the activity's,
  made anew. A process the system kills is started again from nothing (the saved state of `rememberSaveable` aside).
- (stage 20) The accessibility tree and content capture leave out the nodes covered by the siblings drawn over them,
  as Compose's Android does (each node told with the part of its touch bounds nothing covers); the desktops and the
  web keep them, as Compose Desktop does. Tested in process (the host's tree as Android reads it) and on one
  phone (Xiaomi 14 Ultra: a button under a surface is gone from `uiautomator dump`; TalkBack, with the showcase's
  navigation drawer open, read the drawer's items alone, not the page under it).
- Hot restart (`kompoz dev android`) has run on one phone (Xiaomi 14 Ultra): a change of the app's own sources or
  of the framework's is built, installed or restarted with its state kept, with Gradle and without it (stage 20); not on the emulator.
- A foldable's folds come from the device's WindowManager extensions (`androidx.window.extensions`, reached by
  reflection: KompozR adds no androidx.window dependency); a device without them (most phones, the emulator's
  default images) has none and the default posture. Tested in process (the folds as the host is told them, the
  posture made of them); not yet on a foldable or a foldable emulator.
- Precision pointer sizing, Android TV's pivot, the stretch overscroll with the system's animations off and the
  app's edge to edge styles are tested in process; on a device they rest on what Android tells (its keyboards and
  mice, `FEATURE_LEANBACK`, `ANIMATOR_DURATION_SCALE`, the window's bars), not yet checked on one.
- Dynamic colors take Android 12's mapping on every version: Android 14's own scheme colors (`system_primary_light`
  and the rest, Compose's `dynamicLightColorScheme34`) aren't read.

## Web

- (stage 20) Browsers without WebGPU (Safari before 26, WebKit on Linux, a browser with it turned off) draw through
  WebGL 2 where the app added the `gles` library (kompoz-gpu-gles); without it they aren't supported.
- Tested in headless Chrome (SwiftShader's WebGPU) and Firefox only; no real GPU in CI. Headless Chrome with a real
  NVIDIA GPU lost its device in local runs.
- (stage 20) The IME (hidden text area), the clipboard and the saved state in `sessionStorage` are driven end to end
  in headless Chrome and Firefox by `cargo xtask web test`: an input method's composition through the browser's own
  pipeline (Chrome's DevTools `Input.imeSetComposition`, Firefox's TextInputProcessor over WebDriver BiDi) — composing
  text grown, its caret moved inside it, committed, called off —, the field's text, caret and composing span checked
  at each step; Ctrl+A, Ctrl+C and Ctrl+V and the text toolbar's Copy and Paste with the browser's clipboard (another
  part of the page's copy pasted); the state back after a reload and not in a new tab. Not driven: a real input
  method's own UI (a CJK IME's candidate window, a phone keyboard's suggestions: tried by hand on a phone's Chrome),
  another application's copy (the headless browsers' clipboard is their own), and drops (unit tests only).
- An app's drag can leave the page only when it began with the browser's `dragstart` (a press held and moved), not
  when it leaves the canvas later.
- The file pickers have not been opened in a real browser (headless browsers can't show them).
- Hot restart (`kompoz dev web`) has run in one real browser, Chrome on an Android phone (a change of the app
  built, the page reloaded, its saved state kept); not by hand in a desktop's browser.
- A pen's tilt is not passed on.
- (stage 20) Touch selection: tried on a real phone (Chrome on Android 16) for the selection and its handles, the
  text toolbar (Copy, Cut, Select all, and Paste once Chrome's clipboard permission was given; its texts in the
  browser's language), the keyboard kept up across them and across long presses, and typing Turkish with the
  keyboard's suggestions; on no other phone or browser. The toolbar and the
  keyboard are also checked in headless Chrome (CDP's touch events: Copy, Cut, Paste — of the app's copy and of
    another app's — written to and read from the clipboard) and by `cargo xtask web test`'s script. The toolbar is
  the page's own element, not the browser's menu (no Share, Translate or the system's
  other items); Paste is offered in a field even when the clipboard is empty (the page can't know without asking),
  and the first Paste asks the browser's permission (Chrome) or shows its paste button (Safari, Firefox); in a page
  served over plain http (not localhost) the browser has no Clipboard API, so Paste pastes only what the app copied.
  Autofill is never offered on the web.

## GPU and rendering

- Backends: Vulkan, Metal, WebGPU, (on Windows) Direct3D 11 and (stage 20, with the `gles` library: Linux, Android,
  the web) OpenGL ES 3.0 / WebGL 2; no desktop OpenGL, OpenGL ES 2 or Direct3D 12. Direct3D 11 needs feature level
  11_0: 10_x hardware draws on WARP instead.
- (stage 20) OpenGL ES 3 / WebGL 2 (kompoz-gpu-gles), the backend of old and limited hardware, draws what the others
  draw with the same shaders (their GLSL ES 3.00), but has less: no HDR output (EGL's windows and WebGL's canvas are
  shown in SDR); no zero-copy video (no dmabuf, `AHardwareBuffer` or shared texture is imported: decoded frames are
  uploaded, the web's `<video>` frames copied with `texSubImage2D`); no GPU timing; pipelines made on the render
  thread only (none warmed on another), and compiled from source as the app runs (no pipeline cache: a pipeline's
  first use takes longer, every run); `R16`/`Rg16` textures only with `EXT_texture_norm16` (video planes fall back to
  half floats), float targets only where the driver can draw into them (`EXT_color_buffer_float` or
  `_half_float`, OpenGL ES 3.2); the window drawn into a texture and copied to the window's buffer at each frame's
  end (no age of the buffer kept: every frame drawn whole); WebGL can't wait for the GPU (its frames are the
  browser's to pace). Linux's automatic order takes it after Vulkan on a GPU and before Vulkan on the CPU (lavapipe),
  on a GPU only there: a renderer on the CPU (llvmpipe, softpipe, SwiftShader) is passed over for lavapipe, and taken
  only after it (a system with no Vulkan driver at all), or when the app or `KOMPOZ_GPU=gles` chooses OpenGL ES;
  Android's after Vulkan; the web's after WebGPU; the headless platform's (tests, shots) keeps Vulkan first. A
  window's frames keep their alpha while it shows what is behind it (a transparent window, a native video layer
  under it: Wayland's EGL buffers ARGB, an X11 window's configuration its visual's); a WebGL canvas always has an
  alpha channel (a context's can't change as a native layer comes), made opaque at each frame's end while nothing
  shows through it. It has run the GPU tests on Linux (Mesa's Intel driver and llvmpipe, NVIDIA's), on the web in
  headless Chrome, Firefox (on Xvfb, llvmpipe: headless Firefox on Linux makes no WebGL context) and WebKit; CI
  runs the Counter and the native video layer in its Wayland (Weston) and X11 (Xvfb) windows on llvmpipe; real
  windows ran on a laptop's Intel iGPU and NVIDIA RTX 4060 under KDE Plasma's Wayland session and its Xwayland (the
  Counter clicked and resized, the native video layer, a transparent window); on Android one phone (Adreno 750) by
  hand. A window's GPU is the window system's (the screen's; PRIME's offload GPU with `__NV_PRIME_RENDER_OFFLOAD=1`
  or `DRI_PRIME=1`) unless `KOMPOZ_GPU_DEVICE` or the Discrete priority asks for another
  (`EGL_EXT_explicit_device`; where that GPU can't draw for the display, as under a nested compositor, the window
  system's again); a device without a window picks among EGL's devices as Vulkan picks its GPUs.
- Direct3D 11's shaders are compiled as the app runs, by Windows' own `d3dcompiler_47.dll` (no DXBC is shipped: its
  compiler is Windows-only): a pipeline's first use in the app's first run takes longer; the bytecode is kept in
  the app's cache directory after, until KompozR or the compiler is updated (`KOMPOZ_GPU_TRACE=1` logs its hits,
  misses and the time spent compiling). Measured on CI (WARP, the Counter, a debug build, 2026-12-26): a first start
  takes 220-280 ms, a later one 97-111 ms, the difference the 7 entry points compiled (~245 ms of compiling, on
  threads of their own beside the window and the fonts); `d3dcompiler_47.dll` compiles on the CPU, so a real GPU's first start
  pays about as much. Prebuilt DXBC isn't shipped for it: only Windows' fxc makes it, so every shader change would
  need a Windows machine to make the bytecode again (KompozR's shaders are made on any machine), and the
  constants' variants are the renderer's choice as it draws, while the cost is paid once a machine and KompozR
  version. It is compiled unoptimized (the driver optimizes it as it makes its own code):
  optimized by `d3dcompiler_47.dll`, its branches drew wrongly on AMD's driver. Its swapchain is FLIP_DISCARD: every frame copies the kept frame whole into it (Vulkan's reuses what an image still holds). A
  removed device (TDR) is made again and everything drawn again; Vulkan doesn't recover from a lost device yet.
  Three-plane shared video textures (I420) aren't imported (Windows' decoders give NV12 and P010).
- Metal has run only on CI's virtual Macs, never on Apple silicon or an AMD/Intel Mac GPU.
- Windows has run on lavapipe (software Vulkan) in CI and under wine, and on one real GPU driver (AMD's, a Radeon
  RX 6600 with the Ryzen's iGPU); NVIDIA's and Intel's Windows drivers have not been tried. Direct3D 11 has run
  under wine (wined3d), on WARP in CI and on that PC (the RX 6600, its iGPU and WARP); its HDR output, device-loss
  recovery and several monitors have been checked only as the test plan's manual steps say. A window drawn by
  Direct3D 11 on the RX 6600 while the screen is on the iGPU (`KOMPOZ_GPU_DEVICE` naming the other GPU) hung in the
  driver there, its process left unkillable until a restart; not yet understood. The automatic choice draws on the
  screen's GPU, and a GPU that doesn't finish in 10 s is now taken as lost (the plan's next choice drawing).
- (stage 20) The first frame's stalls of 40–58 ms were measured and their causes fixed: the system's font scan (now
  on a thread of its own as the app starts) and, on a first start, the pipelines made inside the frame (now warmed
  from a built-in list, then from the app's own). What is left: a start without the driver's cache waits for the
  pipelines its first frame needs while the driver compiles them (47–72 ms on an Intel laptop's GPU, the Counter), and
  a pipeline first needed later that the list doesn't hold is made in its frame (about 45–55 ms each there, without
  the driver's cache). Glyphs, the hinter and path splitting took 5–8 ms together of that first frame. Measured on
  Linux (Intel and NVIDIA laptop GPUs) only.
- (stage 20) A library's own shaders (the renderer's plug-in path, as kompoz-video's) are compiled by KompozR's
  `cargo xtask shaders`, which needs KompozR's checkout and the shader tools (Slang, SPIRV-Cross, spirv-val,
  glslang); the `kompoz` tool has no command for it. The compiled files are committed, so building the library
  needs none of them.
- A bitmap bigger than a tile (4096 px, less where the device's textures are smaller) is drawn into, kept and drawn
  in tiles. What it holds is what one texture of all of it holds, bit for bit (each pixel of a bitmap's drawing is
  worked out from where it is in the bitmap, images' texels fetched where they are in the source), but for meshes
  (`drawVertices`) and shapes in perspective, whose values the GPU interpolates across each tile's target: those may
  be a step of 255 apart at a few pixels. A bitmap drawn into another from its tiles is sampled as from one texture,
  bit for bit; with mipmaps (FilterQuality.Medium) from levels down to 1/16 of its size (a smaller drawing samples
  that level). One drawn on the screen from its tiles is within a step of 255 of one texture of it (the GPU's
  filtering rounds per texture: at up to a sixth of the pixels on SwiftShader). A backdrop effect (a blur of what is
  under it) reads no further than 16 px past a tile's part; an image shader, a mask or a mesh samples such a bitmap
  scaled down to one tile.
- An image asked for smaller is scaled down as it is decoded, never held whole: PNG (interlaced too), WebP (lossy,
  lossless, with alpha, an animated one's first frame), JPEG, GIF (interlaced too, an animated one's first frame) and
  BMP a row at a time (a JPEG a row of blocks at a time, by each of its threads), their pixels those of the whole image
  averaged to the bit (a 3000 x 2000 one decoded to 1/8 holds 0.4 to 2.2 MB at most instead of 24 MB). Where a request
  or its loader says so (`allowJpegDctScaling(true)`) a JPEG is scaled down to 1/8 at most by its inverse DCTs first.
  A progressive JPEG still keeps the coefficients it needs (at 1/2 by DCT, about 70 MB for 37 MP; all of them
  without), and one whose components come in scans of their own keeps their samples. An animated WebP's or GIF's
  canvas is held whole while it plays (its frames scaled as they are shown). HEIC and AVIF are decoded smaller by the
  system's decoder (Windows' own scaling, macOS' thumbnails, Android's `inSampleSize`), but HEVC and AV1 decoders
  decode the whole frame inside, so they hold it meanwhile (a 4000 x 3000 HEIC: 158 MiB at most on Windows, whatever
  the size asked): a HEIC's or AVIF's thumbnail at least as big as asked is decoded in its place. A grid HEIC isn't
  decoded a tile at a time. On the web http(s) URLs are decoded whole by the browser, then drawn smaller. Images to
  show are decoded at most 4096 px each way by default (Coil's `maxBitmapSize`), by powers of two, then resampled to
  the exact size asked for where the request is exact (Coil's `Precision.EXACT`: an area average down, bilinear up);
  `ImageRequestSize::original()` or `maxBitmapSize(Size.ORIGINAL)` gives the full size, up to 32768 px each way and
  2^28 pixels.
- KompozR decodes PNG, JPEG, WebP, GIF and BMP on every platform, from files, URLs and bytes alike. HEIC and AVIF are
  decoded by the system, where there is one that does: on Android by BitmapFactory (HEIC from Android 9, AVIF from
  Android 12), on Windows by WIC with Microsoft's HEIF and AV1 extensions installed (their colors not converted to
  sRGB), on macOS by ImageIO, on the web by the browser (AVIF; HEIC in Safari); on Linux they don't load (KompozR has
  no HEVC decoder; AV1 stills aren't decoded by kompoz-av1 yet). That is
  for images a Coil request or the platform loads; `decode_image` (`decodeToImageBitmap`, resources) has KompozR's
  decoders alone.
- Animated pictures: GIF and WebP are played; an animated PNG, AVIF or HEIC shows its first picture. So does one whose
  canvas is over 2^24 pixels (4096 x 4096). A GIF's color profile isn't read. On the web frames are decoded on the
  page's thread, between its frames: a big animated WebP can make it drop some. A picture given to a shader, or drawn
  from its bitmap, is its first frame.
- The memory cache sees that a local file changed when an image of it is shown anew, not while it stays shown, and
  only by its time and size; a `content://` one only where its provider has such a column; the app's assets and
  http(s) URLs aren't looked at.
- SVG pictures (resources' `.svg`): the filter primitives `feImage`, `feDiffuseLighting`, `feSpecularLighting`,
  `feConvolveMatrix` and `feDisplacementMap` are left out (a filter goes on without them), and a filter is done on
  the CPU over the region's pixels, read back from the GPU once for where it is drawn. A radial gradient's focal
  point isn't taken. Text is laid out left to right on one line a chunk, without `textLength`, `lengthAdjust`,
  `baseline-shift` or decorations; a `foreignObject`'s XHTML is drawn as its text, a paragraph a block, without
  CSS. A marker's properties are its own and its ancestors' aren't inherited. An image file outside the resources
  (an http(s) URL) isn't read.
- JPEGs with arithmetic coding, 12-bit samples or lossless or hierarchical frames aren't decoded by KompozR's decoder.
- Color profiles: a JPEG's, PNG's or WebP's ICC profile is read where it is a matrix and curves, or gray's curve;
  one of tables alone (printers', some scanners'), of CMYK, or a broken one is left out, the picture taken as sRGB. A
  BMP's profile isn't read. Colors outside sRGB are shown on a window while it is in HDR output or in a wide gamut
  (`Modifier.windowColorMode`); other windows are sRGB, as Compose's are. As an image shader,
  a mesh's texture or under a filter made on the CPU such a picture is sRGB too; so are its pixels when read and what
  `compress` writes. On the web http(s) URLs' images come from the browser in sRGB. PNGs in PQ or HLG (cICP) are tone
  mapped to sRGB as they are decoded.
- Windows in a wide gamut (`Modifier.windowColorMode(ActivityInfo.COLOR_MODE_WIDE_COLOR_GAMUT)`): Display P3 in 8 bits on
  Android 8+, macOS and the web, where the display shows it; HDR output comes first while there is HDR content. It is
  never turned on by itself: most phones' photos are Display P3, and each change changes the display's mode. Frames and
  offscreen layers are then half floats and the whole window is encoded each frame. SDR video stays in sRGB, and HDR
  video on a display without HDR is tone mapped to it. On macOS every window
  tells the system its color space (sRGB, Display P3 or HDR's), so the UI's colors are the same in each. Not on Windows (its SDR desktop is sRGB to apps) nor on Linux (whether a
  compositor shows an sRGB color the same through a Display P3 surface isn't verified): sRGB there. Checked by hand on
  one Android phone (Xiaomi 14 Ultra) only.
- Ultra HDR: gain maps are read from JPEGs (Adobe's XMP `hdrgm` 1.0, ISO 21496-1), not from HEIF or AVIF, and written
  into JPEGs where asked (`JpegOptions.withGainmap`; `compress` doesn't write a bitmap's own, as Android's does); a file whose own picture is the HDR one is shown as it is. Shown in HDR where a request allows it
  (`allowHdr`) and the window can go to HDR output (the platforms and the 2 s of HDR video, below); as a brush, an
  image shader or a mask, and drawn into a bitmap, it is the SDR picture. On Android HDR output is HDR10, its SDR
  white sent as 203 cd/m² whatever the screen's brightness: the rest of the window can look brighter or darker
  meanwhile, as beside an HDR video. `KOMPOZ_HDR=extended` (Android 14+) sends it relative to SDR white instead; not
  checked on a device yet. On the web an http(s) JPEG is decoded by KompozR rather than by the browser where its
  request allows HDR, the display is HDR and the file has a gain map.
- JPEG is written baseline (no progressive scans, no optimized Huffman tables); an EXIF block goes in
  whole up to the 64 KB a JPEG segment holds (a bigger one is refused, not cut).

## Text and text input

- Compose 1.12's new text context menu is off by default on every platform (Compose for desktop's default; Compose's
  Android default is on). (stage 20) Its default toolbar on Android is the floating toolbar with every enabled item of
  the menu, the app's own too (see "The platform's own context menus"); on the web it is the page's text toolbar,
  which shows only the standard items (cut, copy, paste, select all, autofill): an app's own items show in the
  dropdown there, or in a toolbar of its own given as `LocalTextContextMenuToolbarProvider`. An item's leading icon
  (a composable) is drawn for Android's toolbar in its text color and shown where Android shows icons: beside the
  item's text in its overflow panel, not in its row (Android shows only its own smart action's icon there). Android's
  other apps' text actions (`ACTION_PROCESS_TEXT`: Translate, a dictionary's) follow the text's own items in its menus,
  as in Compose 1.8 on, while smart selection is on; on the other platforms there are none.
- Smart selection is KompozR's own on every platform: it finds URLs, email addresses and phone numbers, not Android's
  TextClassifier entities (addresses, dates, flight numbers), and offers no entity's actions (call, open the map) in the
  menu.
- Characters Unicode shows as text by default follow the system's own font order on Android, as in Compose: ↕ and ↔ are
  text, ☀, ☎, ♥ and ❤ emoji (U+FE0E and U+FE0F choose). On Windows, macOS and Linux they are text wherever a text font
  has them; on Windows and macOS this has not been compared with Compose Multiplatform.
- A pen's tilt, rotation and a touch's contact size are not passed on on any platform (Compose carries pressure
  only).
- The `hyphenation-patterns` library has no Hungarian, Armenian or Latvian patterns (their licences are GPL, LGPL or
  MPL only), no Romanian (no licence given) and no Finnish but hyph-utf8's "school" Finnish (`fi-x-school`); where the
  platform has none either (Windows, the web, Linux without their `hyphen-*` dictionaries) those languages are
  hyphenated only by patterns the app gives. Its Russian and Swedish are hyph-utf8's, not Android's (LGPL and MPL),
  so a few words break otherwise than on Android.

## Runtime

- On purpose: no platform installs a `RetainedValuesStore` at the root, as Compose's Android activity does for a
  configuration change. KompozR's activity is kept across configuration changes (`configChanges`), and one made
  again while the process lives gets the same composition back, so nothing leaves the composition to be retained
  across; `LocalRetainedValuesStore` at the root is the forgetful store. Navigation 3's entries get a store each
  from `rememberRetainedValuesStoreNavEntryDecorator()`; Navigation 2's `NavHost` installs none, as in Compose.

## Navigation

- On purpose: Navigation 2's Android-only API (XML graphs, Safe Args, `ActivityNavigator`, `NavDeepLinkBuilder`) is
  not ported; its useful ideas are. KompozR's navigation is code (typed routes, Navigation 3) on every platform, with
  one activity: there are no XML graphs or their inflater, no Safe Args `NavDirections` (a typed route is that), no
  activities to navigate between. `NavDeepLinkBuilder`'s idea is `NavController.deepLinkTo(route)` (a destination's
  deep link filled with its arguments), with `androidIntentUri` (the intent a notification's `PendingIntent` is made
  from) and `webAddress`; `navigateUp()` with one destination on the stack goes to its parent graph's stack as
  Compose's Android controller relaunches its activity with it.
- A notification of the `notifications` library carries no link: its click opens the app and is told to the app's
  `NotificationActionHandler`, which navigates. A notification that opens a deep link by itself is the app's own
  Android code's, its `PendingIntent` made from `androidIntentUri`'s intent (`Intent.parseUri`). The app's activity
  needs an intent filter for its links' scheme (the showcase's has `kompoz`; `kompoz new --android`'s has none until
  the app adds its own).

## Rust syntax

- Kotlin's lambda forms (`content = { … }`, `on_click = n += 1`, `it`, `remember(mutable_state_of(0))`) aren't
  Rust's grammar where they would need another: `{ v -> … }` (rustc rejects `->` there before any macro runs: `|v| …`
  or `it`), a block after a call, `Row { … }` (a struct literal: `Row(content = { … })`), braces for a lambda of two
  or more parameters (`|a, b| …`).
- The macro knows a parameter takes a lambda by the function's name, from KompozR's API and the crate's own
  `#[kompozable]` and `#[named]` functions (a crate of its own outside this repository: KompozR's only). Where
  functions or methods of one name take different lambdas, none gets the forms, unless a method's receiver's type is
  written where it is bound (`|list: &mut LazyListScope|`); a closure works everywhere. `r#name(…)` and
  `#[kompozable(plain(name))]` leave a call as written.
- State variables (`let mut x = remember(mutable_state_of(0))`) are read and written through the state in the body's
  code and in `format!`-like macros (`format!`, `println!`, `write!`, `panic!`, `assert!`…); another macro's
  arguments see the name as it is, the `MutableState`. Changing the value in place through a method is an error for
  std's mutating methods (`push`, `insert`, `clear`…); another `&mut self` method of the value would change a copy:
  write `state!(x).update(|v| v.change())`.

## Kotlin syntax

- Inside `kompoz! { }` Rust's lexer reads the text first, so what it rejects can't be written there: backticked
  names, the escapes `\$`, `\b` and four-digit `\u`, raw strings with backslashes, a name right before a quote.
  Use a `.kr` file through `kompoz_file!` (no such limits), or write `${'$'}`, `\u{8}`, `\u{41}`.
- rustc's own errors and warnings (a type mismatch, a deprecation) in a `.kr` file are at the Kotlin line and
  column, but the path rustc prints is the file's copy under the target directory
  (`target/<profile>/kompoz-kr/<crate>/<path>`: the same text at the same positions), not the file itself: a macro
  of stable Rust can point only into a file the compiler read as Rust. In an editor (rust-analyzer's macro server,
  which has no target directory to keep the copy in) they are at the `kompoz_file!` call; kompoz-lsp shows them in
  the file.
- Kotlin's `package` is not translated, and an `import` is checked, not needed: names come from the Rust module's
  `use`s (the prelude) and from KompozR's API index, whether imported or not. An import is checked against KompozR's
  packages (`dev.kompozr.…`, by the crate or by the module under it; Compose's `androidx.*` ones are errors) and a
  third party's library's own (its `kotlin.txt`'s `kotlin-package`), and (stage 20) it decides a name several
  packages have: without it such a name is the prelude's, or an error naming the imports where none is the default.
- (stage 20) The `kompoz` tool doesn't write a third party's library's API index (`kompoz-index/kotlin.txt`) from its
  sources yet (KompozR's own are written by `cargo xtask kotlin-index`): its author writes the records by hand and
  checks them with `kompoz index check` ([the libraries reference](reference/en/libraries.md)). A library without one
  is called from Rust's syntax, and a Kotlin file reaches it through the crate's Rust.
- Errors on purpose, as KompozR has no place for them: context parameters (`context(…)`), definitely non-null types
  (`T & Any`), callable references on a type with type arguments, collection literals outside annotations.
- Errors because Kotlin itself refuses them (local extension properties, destructuring without a value, local type
  aliases, `break` outside a loop, `super` alone, …) say they are Kotlin's rule.
- Differences on purpose:
  - A data class is a Rust value: `==` works as in Kotlin, `===` of two data class values is an error.
  - A value class is a data class of one property and also has `copy` and `componentN`.
  - Under declaration-site variance, an interface's or plain class's object is seen through an adapter:
    `adapter === object` is false where Kotlin's is true.
  - A collection of narrower elements given where one of wider elements is taken (`List<Dog>` as `List<Animal>`) is
    a new collection of the same elements (`===` false; a mutable one is read when given). A `StateFlow<Dog>` is not
    a `StateFlow<Animal>` (its mapped view would be read from any thread): `Flow<Animal>` is.
  - A top-level type named as a Rust prelude name (`Sized`, `Clone`, `Result`, `Ok`, …) is `Kt…` in Rust
    (`KtSized`).
  - A read-only map's entries are pairs (their text is `(k, v)`, not `k=v`).
  - `withContext(Dispatchers.IO) { … }` runs on another thread: what it captures must be `Send` (not the user's
    class objects), and a `delay` in it holds its worker.
  - Exceptions and non-local jumps unwind: the program needs `panic = "unwind"` (Rust's default).
  - Java's date classes run on ICU4X: CLDR's short zone names, `Y` reads as the year, no `SimpleDateFormat()`.
  - (stage 20) A skeleton's best pattern (`getBestDateTimePattern`, `DateUtils.formatDateTime`) is ICU4X's for its
    fields at one length, the month's width deciding it (numeric short, abbreviated medium, full long): a skeleton
    mixing widths, or with fields ICU4X's field sets have no place for (a quarter, a week of the year), may differ
    from ICU's own best pattern (German `yMMMd` is `dd.MM.y`, not `d. MMM y`; the latter is written as a pattern).
    The relative times' data is ICU's (CLDR 48), generated into the framework, not read from the system.
  - Android's APIs off Android: `Build.VERSION.SDK_INT` is 36, the device's names are `Build.UNKNOWN`, the app is
    one activity.
  - Android resource ids are a `Res`'s own.
  - (stage 20) Rust's integer types keep their own Kotlin types (`u32` is `UInt`, `u64` `ULong`, …), but the API's
    `usize` and `isize` are `Int`s, as Compose's indices and counts are: a value outside `Int`'s range throws
    `ArithmeticException` where it is read, as a negative `Int` given to a `usize` does (never a value cut short).
    `i128` and `u128` have no Kotlin type: such a value keeps Rust's, and doesn't mix with `Int` and `Long` in
    arithmetic.
  - A member property's `saved { }` key is the class's simple name and the property's.
  - (stage 20) A public field of an API struct is read as Kotlin's property, a copy of its value; it is written only
    where it is a field of the object a block is lent (`maxRetries = 3` in `install(HttpRequestRetry) { }`,
    `url.encodedPath = …` in a request's block), elsewhere not (`action.enabled = false` is an error saying to make a
    new value): the struct is a Rust value, where Kotlin would share one object.
  - (stage 20) Where several libraries have a type of one name (kompoz-http's `Cookie` and the web view's), a value's
    members are those of the type the name means in the file — its import by name, a wildcard of the library's
    package (`import io.ktor.http.*`), else the prelude's pick —: a value of the other type in a file whose imports
    don't name it (one an API function gives) has the members of the prelude's type of the name. Import it.
  - (stage 20) Compose's two `Shadow` classes are KompozR's `Shadow` (text's, in pixels) and `ShapeShadow`
    (`ui.graphics.shadow`'s, in dp, what `dropShadow`, `innerShadow` and a style's shadows take). `Shadow(radius =
    …)` and `Shadow(radius = …, brush = …)` make the second, any other `Shadow(…)` the first; a type written `Shadow`
    is text's, so a variable of the second is written `ShapeShadow` or left to inference.
  - A top-level `var`, a top-level `val` that isn't a constant and an `object`'s state are each thread's own: code on
    another thread (inside `withContext(Dispatchers.IO)`) sees a copy made afresh there.
  - (stage 20) Ktor's client in the Kotlin syntax: `parametersOf(…)` isn't written (Ktor's overloads take a name and
    its values, or pairs of a name and a list of values; kompoz-http's `parameters_of` takes pairs of one value each):
    `parameters { append(…) }` is. A `var` a lambda captures is shared through an `Rc`, so it can't be captured by
    `loadTokens` and the other credentials' loaders, which run on any thread (they read what is kept: a store, a
    secret).

## WebView

- macOS (WKWebView) and the web (`<iframe>`) show the page as a native view laid over the window: it is cut to its
  visible rectangles (the app's content drawn over it is cut out), but it can't be rotated, scaled, faded or
  clipped to a rounded or other shape.
- Linux (WPE WebKit), Android and Windows (WebView2) draw the page into the app's content, so it can be clipped,
  transformed and drawn over.
- Linux needs WPE WebKit (2.50 or later, with its WPE Platform API; loaded at run time): the system's, or
  (stage 20) the kompoz tool's prebuilt `wpewebkit` package (x86_64, aarch64 and ARMv7; with the five GStreamer
  packages its media needs), which `kompoz add webview` fetches after a yes, `kompoz dev` runs the app with and
  `kompoz package linux` ships in the .tar.gz, the AppImage and the Flatpak (some 70 MB compressed). Windows needs the
  WebView2 runtime. Without an engine the WebView says pages can't be shown.
- On the web, a page of another origin can't run scripts (`evaluateJavaScript`, the JS bridge), report its
  console, share cookies, have its navigations intercepted, or report its URL, history and title as it moves (the
  browser forbids it); what it navigates to by itself is an entry of the tab's history, which the WebView can't take
  back. Only a same-origin page's own navigations are asked of the request interceptor: no request of a page's (an
  image, a script, a fetch) is, as compose-webview-multiplatform intercepts none on the web. A URL can't be loaded
  with extra headers; the saved state doesn't keep a page's `history.state`, and a form's answer is gone back to (and
  restored) by its URL.
- On Windows, the saved state is the page alone (its URL, or its HTML and base URL, and its scroll): WebView2 has no
  session to give, so the back and forward history is lost.
- On Windows, the page's keyboard and input methods are WebView2's own.
- Windows and macOS WebViews have run on CI only (wine has no WebView2); Android hover and cursor only on the
  emulator.

## Video player

- The engine of Linux is GStreamer (1.22 or later, with `playbin3`; gst-plugins-base and -good for the common
  formats, gst-libav or -bad for H.264 and the rest), loaded at run time: without it, opening a media fails with an
  error saying so. (stage 20) It is the system's, or the kompoz tool's prebuilt packages (`gstreamer-core`, `-base`
  and `-good`, which `kompoz add media` fetches after a yes; x86_64, aarch64 and ARMv7), which `kompoz dev` runs the
  app with and `kompoz package linux` ships in the .tar.gz, the AppImage and the Flatpak. An app run with the
  packages has their plugins alone, never the system's (another build's), and they are GStreamer's LGPL parts only:
  H.264, H.265, AAC and AC-3 are decoded by `gstreamer-libav` (FFmpeg linked into its plugin), MPEG-TS and the
  hardware decoders are `gstreamer-bad`'s — VA-API's on x86_64, aarch64 and ARMv7; NVIDIA's NVDEC (`nvcodec`, which
  loads the driver's CUDA and NVDEC libraries at run time) on x86_64 and aarch64; the V4L2 stateless decoders
  (`v4l2codecs`: the video blocks of Rockchip's, Allwinner's, NXP's i.MX 8 and the Raspberry Pi 5's HEVC) on aarch64
  and ARMv7 —, and those two come only with the WebView's package or installed by name (`kompoz packages install`) — and are
  shipped only where a library of the app's needs them, so an app of `media` alone plays, from the packages, what
  KompozR's codec libraries it adds decode (`media-codecs`: AV1, VP9, VP8, Theora, Opus, Vorbis, FLAC, MP3) and no
  H.264 or AAC. The packages have no
  waylandsink and no X video sink (a native layer's video is drawn as content with them), no hardware decoders but
  those three (no V4L2 stateful decoders — gst-plugins-good's `v4l2`, the Raspberry Pi 4's H.264 —, no Intel's
  `qsv`), no gst-plugins-ugly, and none of the software H.264, HEVC and AAC encoders an export looks for (x264, OpenH264, x265, fdk-aac, FFmpeg's).
  Android's is KompozR's own MediaCodec engine (the `media` library's: no AndroidX, no Media3), or
  Media3's ExoPlayer (1.11) where the app adds the `media-exoplayer` library (kompoz-media-exoplayer, its
  `:kompoz-media-exoplayer` Gradle module): "Android has two engines" below. Windows' is Media Foundation's media engine (frame-server mode; Windows N needs its Media Feature
  Pack, Windows Server its Media Foundation feature), macOS's AVFoundation's `AVQueuePlayer`, the web's an HTML
  `<video>` per session.
- Frames go to the GPU as the decoder gave them (stage 17 V7): YCbCr (4:2:0, 8 to 16 bits) made RGB by the renderer
  with the stream's matrix, range, chroma siting and transfer. (stage 18) The renderer also draws every layout
  KompozR's own software decoders give (`kompoz-av1`, `kompoz-vpx`, `kompoz-theora`; every engine's where the
  platform can't decode a video: below): three planes at 4:2:0, 4:2:2, 4:4:0 or 4:4:4, 8, 10 or 12 bits; RGB coded in planes (VP9's sRGB, AV1's
  identity matrix); luma alone (AV1's monochrome, shown grey). Their frames are handed over without a copy
  (kompoz-video's `software`) and uploaded as planes; tests compare each layout with FFmpeg's own
  conversion. Subsampled chroma is interpolated by the renderer's shader itself, in 32-bit floats, not by the GPU's
  texture filter (which works at 8 bits on most GPUs and short of 16 bits on Apple's): the same on every GPU, within
  float arithmetic of an exact conversion. Every matrix of H.273 is converted as it
  says: BT.601, BT.709, BT.2020, the FCC's, SMPTE 240M, YCgCo, ST 2085's Y'D'zD'x, the chromaticity-derived ones,
  the identity; BT.2020's constant luminance through the transfer (G from linear light), ICtCp (PQ's and HLG's,
  BT.2100's scene light for HLG), YCgCo-R (lossless, exact); tests compare each with zimg's conversion (H.273's and
  BT.2100's equations for HLG's ICtCp and YCgCo-R, which zimg takes otherwise or hasn't), at 4:4:4, 4:2:2 and 4:2:0.
  Every primaries and transfer of H.273 is shown as it says too: BT.470 M's, film's, XYZ's (ST 428's and ST 2085's
  X'Y'Z'), DCI-P3's and EBU 3213's primaries, their white points brought to D65 by Bradford's (as zimg); gamma 2.2
  and 2.8, SMPTE 240M's, the two log curves, xvYCC's and BT.1361's (their extended gamut past 0..1), sRGB's and ST
  428's transfers, each with the light it means on an SDR display, in sRGB's curve (the window's: sRGB's own shown
  as it is; SMPTE 240M's, xvYCC's and BT.1361's, BT.1886's on a display, shown as BT.709's R'G'B' are, as they are),
  constant luminance through its OETF; tests compare each with zimg's linear light. Only what is left unspecified
  (2) or reserved is guessed: BT.601 or BT.709 by the picture's height. Linux: a VA-API decoder's dmabufs
  imported where they are when the renderer's GPU is the decoder's (else, and for software decoders, the planes in
  memory, uploaded: one copy, no conversion on the CPU). (stage 20) NVIDIA's own decoders (GStreamer's `nvh264dec`,
  `nvh265dec`, `nvav1dec`, `nvvp9dec`…: NVDEC's) give frames in CUDA's memory where the renderer draws on that NVIDIA
  GPU with Vulkan: CUDA can't hand its memory to Vulkan as it is, so it copies each frame, inside the GPU, into images
  the renderer made and exported to it (one copy in video memory, none through the CPU or across the bus; NV12, P010,
  P012, 4:4:4 and G'B'R' at 8 bits; the CUDA driver API and GStreamer's CUDA library loaded at run time only then).
  Where another GPU draws (a laptop's integrated one: the automatic choice), with OpenGL ES, without CUDA or with
  `KOMPOZ_NO_CUDA=1`, they give frames in memory as before (copied out of the GPU by the decoder, uploaded again).
  Measured here (an RTX 4060 laptop GPU beside an Intel one; a release build drawing each frame): 1080p60 H.264 from
  about 37 % of a core to 19 %, 4K30 10-bit HEVC from about 76 % to 34 % (187 MB and 746 MB a second no longer
  copied across the bus each way). Where the renderer draws on the GPU of the VA-API decoders GStreamer picks (the
  dmabuf path above), those decoders now rank above NVIDIA's (GStreamer ranks both the same, and NVIDIA's came first
  by name): a laptop drawing on its integrated GPU decodes there, its frames imported where they are and the NVIDIA
  GPU left asleep (here 1080p60 from about 66 % of a core to 38 %, 4K30 10-bit from 148 %, frames dropped, to 69 %);
  a codec its VA-API driver doesn't decode still goes to NVIDIA's. mpv's player (kompoz-mpv) needs none of this: mpv
  decodes with NVDEC into the OpenGL it draws with on the renderer's GPU itself (checked here: `hwdec-current`
  `nvdec`, drawn into dmabufs). macOS: the pixel buffers' IOSurfaces, sampled where they are. Windows: the engine's Direct3D 11 textures
  shared with Vulkan where both are on the same adapter (else read back into memory: a software Vulkan such as
  lavapipe, CI's). Thumbnails are RGBA in memory. The shared-texture, dmabuf and CUDA paths are tested where there
  is a GPU (the dmabuf one on this machine's Intel GPU, the CUDA one on its NVIDIA GPU — an RTX 4060 laptop GPU,
  driver 620 —, skipped elsewhere; the Direct3D 11 one has no GPU on CI: its import isn't run there).
- (stage 18) AV1, VP9, VP8 and Theora decoded by KompozR itself (`kompoz-av1`, `kompoz-vpx`, `kompoz-theora`) where
  the platform has no decoder for the video, its profile or depth (`ExtensionRendererMode.ON`, the default), for every
  such video (`PREFER`) or never (`OFF`); (stage 20) each family only where the app adds its codec library
  (`media-codecs-av1`, `-vpx`, `-theora`; `media-codecs` all of them): `media` alone has none, and a codec no library
  is added for plays only where the platform decodes it. They decode on the CPU (threads where the platform has
  them; on the web only on a cross-origin isolated page): 1080p AV1 and VP9 hold real time on a desktop, 4K AV1 is heavy on phones. Where
  the platform reads the container they run inside its engine, the sound and the clock its own: GStreamer elements of
  the process (`kompozav1dec`, `kompozvp9dec`, `kompozvp8dec`, `kompoztheoradec`, ranked above every decoder, each
  refusing to open unless its session's mode uses it; their frames handed over as decoded, each with a buffer meta of
  KompozR's the renderer reads — the frame's own colours, layout and dynamic HDR metadata: YCgCo, ICtCp, ST 2085, the
  derived matrices, film primaries, BT.1361's curve and the rest of H.273 GStreamer has no name for, 4:4:0, 12-bit
  grey —; converted to a format GStreamer names only where the element after them reads neither that meta nor video
  metas), a Media3 extension renderer, the MediaCodec engine's own path, a Media Foundation decoder registered in the
  process (registered while any engine wants it, but each player's mode decides: a session's media sources are made by
  its media engine extension, which tags their media types with it, and the decoder refuses a type whose session's
  mode doesn't use it — the topology then takes the next decoder; each frame is handed to its session as decoded and
  shown as it is, every colour, layout and depth with its dynamic HDR metadata, in a native DirectComposition layer
  too (drawn there by KompozR's renderer on the GPU into a texture shared with the engine's device, then copied into
  the layer's swapchain: scRGB on an HDR monitor; the engine's own conversion only where there is no Vulkan device on
  the engine's adapter), and a thumbnail of a file KompozR's demuxer reads is decoded by KompozR's decoder too (the
  frame of Windows' decoder as it decoded it otherwise, converted by KompozR — the source reader's RGB32 only for a
  format not read —; the copy Media Foundation gets — NV12, P010, P016, YUY2, Y210, Y216, AYUV, Y416 or RGB — is
  what other consumers of the topology see), AVFoundation with its video disabled (the sound
  AVPlayer's), the web's `<video>` for the sound (WebCodecs or the module's decoders for the picture). Where the
  platform can't read the container — WebM, Matroska, Ogg and IVF on macOS, IVF (and an Ogg without the Web Media
  Extensions) on Windows, IVF and an Ogg the browser can't play on the web — KompozR's own engine plays it, its sound
  decoded by KompozR too (next point). Android: in a native SurfaceView a video KompozR decodes is shown in a layer of
  KompozR's in the view's window (`ASurfaceControl`, both engines): 8-bit and 10-bit 4:2:0 as decoded where Android's
  data spaces name its colours (BT.709, BT.601, BT.2020, BT.470 M, film; BT.709's, sRGB's, gamma, linear, PQ and HLG
  curves), HDR10's static metadata beside it; other colours and layouts, and every frame a colour transform or the
  video effects' look applies to, drawn RGB into the buffer by KompozR's renderer on the GPU (a Vulkan device of the
  layers' importing the hardware buffers; the CPU's model only without one, milliseconds a frame per million pixels);
  the buffers come from a pool that grows to what the compositor's queue needs (six at most), each reused once its
  release fence signals. Each frame's dynamic HDR metadata (HDR10+, Dolby Vision's level 1) has no way of its own to
  the compositor in the NDK, so: on an SDR display KompozR tone maps such frames itself, each scene to its own peak;
  on an HDR display from Android 14 it tone maps them to the display's headroom now in extended range
  (`setExtendedRangeBrightness`, asking for the content's; the next frames follow what the system gives); before
  Android 14 they go as decoded with the scene's peak and average as each frame's MaxCLL and MaxFALL (whether the
  compositor or display re-reads them per frame is the device's); Android 15 is told the headroom HDR content wants
  (`setDesiredHdrHeadroom`). The display's headroom is the window's `Display.getHdrSdrRatio` as last read; ExoPlayer
  hands Theora over HTTP to the MediaCodec engine by an `.ogv` name only; the MediaCodec engine's key-frame seeks land
  on the key frame at or before (the device's: the closest). The web: KompozR's decoders (and WebCodecs for them) run
  in one decoding worker. On a cross-origin isolated page (served with `Cross-Origin-Opener-Policy: same-origin` and
  `Cross-Origin-Embedder-Policy: require-corp`, and the app built with `--threads`, which adds `decoder-threads.wasm`)
  the worker loads the threaded decoding module (shared memory), and AV1 and VP9 decode on up to 8 threads, Workers
  started ahead of the decoders: as many as the machine's cores plus one, more as decoders take them, at most 48. Such
  a page needs every resource from another origin to allow it (CORS, or `Cross-Origin-Resource-Policy`), and the app's
  module itself stays without shared memory (a wait on the page's thread would trap). Elsewhere the worker is a second
  instance of the app's module, each decoder single-threaded, so the module's decoders drop frames above about 720p in
  a release build (the page stays smooth: frames late by half a second are passed over to the next key frame); without
  a worker (a browser that can't instantiate the module in one) they run on the page's thread from the whole file, as
  before. The worker reads by synchronous range requests (a server without ranges is read once whole; one that refuses
  CORS can't be read there). A stream's rendition goes to KompozR's pipeline only if the stream's first segment's
  codec says so (variants of another codec than the first aren't switched to); a transport stream with its sound muxed
  in stays the browser's where it plays it (else its picture plays without sound); a stream without a separate audio
  rendition and with only KompozR's picture plays on a clock of its own. `PREFER` with sound swaps the `<video>` for
  an `<audio>` (not for a stream: its sound buffer is the element's MediaSource's). Adaptive streams with AV1 or VP9
  on macOS stay AVFoundation's. On KompozR's path each frame carries its dynamic HDR metadata on every engine: AV1's
  T.35 metadata OBUs (HDR10+, and Dolby Vision profile 10's RPU — its level 1) given to the frame its temporal unit
  shows, VP9's HDR10+ from WebM/Matroska BlockAdditional ID 4 beside each frame, every frame its own whatever its
  transfer: read by KompozR's demuxer, by Media3's Matroska extractor (its supplemental data, handed to KompozR's
  decoder with the sample), and — where GStreamer's and Media Foundation's demuxers drop it — by KompozR's container
  index of the file beside them (local files; its clusters walked as playback reaches them; over HTTP those two
  engines' frames have none); Dolby Vision profile 10 plays its AV1 base (10.1 as HDR10, 10.4 as HLG), 10.0 refused
  with a codec error.
- (stage 21) ALAC, WavPack, Monkey's Audio and DSD decoded by KompozR itself (`kompoz-alac`, `kompoz-wavpack`,
  `kompoz-ape`, `kompoz-dsd`, with their codec libraries `media-codecs-alac`, `-wavpack`, `-ape`, `-dsd`); AIFF and
  AIFF-C, CAF, WavPack's, Monkey's Audio's, DSF and DSDIFF files read by KompozR's demuxer and played by KompozR's
  own engine wherever the platform's can't (Linux and Windows: all of them; macOS: WavPack, Monkey's Audio and DSD;
  Android: what MediaExtractor doesn't read; the web: what the browser can't play), a local file by its first bytes, a
  URL by its extension. Not decoded: ALAC's CCE and PCE elements; WavPack's correction files (`.wvc`: a hybrid file
  plays lossy), its DSD blocks, WavPack 3 and older, blocks of more than 2²⁰ samples; Monkey's Audio before 3.95,
  its 32-bit and multichannel files; DST-compressed DSDIFF (listed, not playable). DSD plays as PCM only (176.4 or
  192 kHz, or 88.2 or 96 kHz with `set_pcm_rate(PcmRate::Standard)`), never as DSD over DoP or ASIO; SACD's 0 dB is
  −6 dBFS (nothing clipped); the conversion's 0.2–0.35 ms delay isn't taken off the timeline. CAF's ALAC priming
  frames aren't dropped, and a CAF's edit count is passed over. WavPack and ALAC in Matroska are played by KompozR's
  engine only where Linux's GStreamer reads the file (its `kompozalacdec` and `kompozwavpackdec` elements) or on
  KompozR's own engine; Media Foundation and AVFoundation don't open a Matroska. On Linux KompozR's own engine plays
  these files on PulseAudio (or PipeWire's pulse server) through kompoz-audio, not through GStreamer's sink: a
  player's `KOMPOZ_MEDIA_AUDIO_SINK` doesn't apply to them.
- (stage 18) Opus, Vorbis, FLAC, MPEG audio and PCM decoded by KompozR itself (`kompoz-opus`, `kompoz-vorbis`,
  `kompoz-flac`, `kompoz-mp3`; stage 20: Opus, Vorbis, FLAC and MPEG audio only with their codec libraries,
  `media-codecs-opus`, `-vorbis`, `-flac`, `-mp3`) where the platform can't, under the same extension renderer mode
  as videos; AAC, AC-3,
  E-AC-3, DTS and TrueHD never (left to the platform: not playable where it has no decoder). KompozR's own engine
  plays them on Core Audio's default output (macOS), WASAPI's shared stream on the default endpoint (Windows), an
  `AudioContext` (web), nothing headless (decoded, not heard); more than two channels are mixed into two. The
  platforms' own engines use them too: GStreamer as KompozR's decoder elements (`kompozopusdec`, `kompozvorbisdec`,
  `kompozflacdec`, `kompozmpadec`, ranked as the mode says), Media Foundation as KompozR's audio decoder transform
  (registered in the process, each player's mode deciding), ExoPlayer as a Media3 extension renderer
  (`KompozAudioRenderer`, placed as the player's `ExtensionRendererMode` says), Android's MediaCodec engine directly.
  AVFoundation can't be given a decoder: a file it opens whose sound AudioToolbox doesn't decode (Vorbis always; Opus,
  FLAC, MPEG audio where the Mac has no decoder; all of them with `PREFER`) is played whole by KompozR's own engine
  when that engine plays all of it — no picture, an audio-only player, or a picture KompozR decodes — and only from
  a local file; an H.264 or HEVC picture with such a sound (a Vorbis in an MP4) stays AVPlayer's, silent, its sound
  listed not playable (AVPlayer's picture can't follow another clock). The browser's `<video>` plays only the sounds
  it decodes; a sound-only file it can't play (an Ogg on Safari) is played by KompozR's own engine, decoded in the
  decoding worker as it reads the file by ranges, as KompozR's pictures are (where the page can't start a worker,
  only a file the app holds is). On the web the
  sound is scheduled ahead of what is heard — a third of a second while the tab is visible, a second and a half while
  it is hidden — and fed from a worker's timer that the browser doesn't slow as it does a hidden tab's loop (a
  browser that throttles workers too, or freezes the tab, may still let it run dry); the `AudioContext` waits for the
  page's first user gesture as autoplay does.
  macOS and Windows open the default output once per stream (a change of the default output is followed on macOS by
  Core Audio; on Windows the stream stays on its device until that goes, then the new default is opened, a moment of
  the sound lost); their latency is the device's as the
  system tells it (Bluetooth's may be told short). Sound in a Matroska file whose blocks have no times (laced
  without a `DefaultDuration`) and an MP3 seek in a VBR file without a table of contents land near their time, not on
  its sample. Opus's decoder is checked against libopus 1.6 (final range, RFC 8251's `opus_compare`), Vorbis's against
  libvorbis, MP3's (Layers I, II, III; MPEG-1, 2 and 2.5) against mpg123: streams made by
  other encoders than those on the machine that ran the tests are tested only as far as they share the formats.
- HDR (PQ, HLG): tone mapped to SDR white (BT.2390's EETF, BT.2020 made BT.709) on an SDR display;
  shown as HDR where the display is (`LocalHdrCapabilities`: macOS's EDR headroom, Windows' HDR on its monitor;
  Linux with `KOMPOZ_HDR=1`, where the compositor manages HDR and says nothing to apps): the window then turns to an
  HDR color space while an HDR video shows (Vulkan HDR10 or scRGB swapchains with the content's metadata, Metal's
  EDR) and back 2 s after; `KOMPOZ_HDR=0` keeps it SDR. SDR white is taken as BT.2408's 203 cd/m² (Windows' "SDR
  content brightness" isn't read). No HDR display was at hand: the HDR swapchains are untested on a real one; the
  encodings and tone mapping are pixel-checked on lavapipe. Windows: every frame of Windows' decoders comes as it gave
  it (HDR's P010 or P016, SDR's NV12 Direct3D 11 textures, kept by a video effect of KompozR's in the media engine,
  shared with the renderer or read back where it is on another adapter; packed 4:2:2 and 4:4:4, luma alone and RGB
  read back into planes; checked on a Radeon), its visible part, in the colours the stream's headers say — the engine's
  own conversion tone maps HDR to the display Windows shows and gets SDR's padding, odd sizes, siting and G, B, R
  planes wrong, so it is shown only for a format the effect doesn't read (none seen) —; what Windows' decoders lose
  themselves stays lost: VP9's 4:2:2, 4:4:0 and 4:4:4 given as 4:2:0, its 12 bits as 10 or 8 and AV1's as 8 (`OFF`
  only: `ON` has KompozR's decoders decode those), and the Web Media Extensions' Theora decoder's 4:2:2 and 4:4:4 as
  4:2:0 (`OFF` only: an Ogg's Theora is KompozR's under `PREFER`, and under `ON` in those layouts; its 4:2:0 decodes as
  libtheora's); Windows' AV1 decoder now and then gives a 4:2:2 stream no frame at all (`OFF`: the media engine shows
  none either — where the engine has a frame the decoder's copies don't, its own is shown after 300 ms rather than
  none); and its HEVC needs the system's extension
  (absent on CI's server: the HDR test skips it there; VP9 and AV1 play through KompozR's decoders without theirs, stage
  18). Android: ExoPlayer decodes into an ImageReader (PRIVATE, GPU-sampled) whose AHardwareBuffers Vulkan imports where
  they are, sampled through a YCbCr conversion of the decoder's external format (checked on a Xiaomi 14
  Ultra, HDR10+ and Dolby Vision's own decoder too; the emulator's driver reads its decoders' chroma in the wrong
  layout, so frames go through memory there); a device that can't import falls back to GLES copies into RGBA for good;
  the window's color mode turns HDR while HDR video shows (Android 8+, an HDR display). The web: what the browser
  gives
  (`copyExternalImageToTexture`), its transfer told by WebCodecs; HDR video makes the canvas half floats with WebGPU's
  extended tone mapping where the display is HDR (`(dynamic-range: high)`) and the browser has it (checked headless
  with `KOMPOZ_HDR=1`), else SDR (a browser refusing it is not asked again).
- The video surface draws frames as content by default (`VideoSurfaceType::Texture`, media3's `TextureView` way:
  clipped, under effects). `VideoSurfaceType::NativeLayer` (media3's `SurfaceView` way) shows it in a layer of the
  system's own, composited by the system (no KompozR clipping beyond the rectangle, no transforms, alpha or effects
  on the picture; (stage 18) scaled as `content_scale` says, as frames drawn as content are — the layer as big as the
  picture, centred, cut by the surface's box where it goes past (Crop, FillWidth, FillHeight), the hole only where the
  picture is; a Wayland subsurface isn't cut by its window, so it is the part that shows and a videocrop in front of
  waylandsink cuts the rest away, a crop meta the sink shows through its viewport — paused, the frame shown has its
  meta set again, or is decoded again where it has none; a video stored turned is shown upright, the layer the turned
  picture's shape — waylandsink turns it itself from GStreamer 1.24 (`rotate-method`: the buffer's transform, no
  copy; before 1.24 a videoflip in front of it, a copy), a videoflip in front of the X sinks, the renderer on Windows
  where Media Foundation gives the stored picture (needs the layers' Vulkan renderer: without one it shows as stored),
  AVFoundation, the browser and Android's decoder by themselves — checked on Linux only (waylandsink's transform and
  cut in a nested KWin); macOS, Windows, the web and Android untried): Android, ExoPlayer into an `AndroidExternalSurface` behind
  the window; Wayland, GStreamer's waylandsink in a subsurface below the window's (the window composited with its
  alpha while it has one; converted into shared memory where the compositor takes no dmabufs); the web, the `<video>`
  element in a box under the canvas; macOS, an AVPlayerLayer under the view's Metal layer (the view backed by a plain
  layer, the Metal layer its sublayer, composited with its premultiplied alpha while a layer is under it); Windows, a
  DirectComposition visual Media Foundation presents into (a composition swapchain), under the UI's visual — while a
  window has a native layer it is shown through DirectComposition, the renderer's frames going to a premultiplied
  composition swapchain (Direct3D 11 textures shared on the same adapter; read back and uploaded where the adapters
  differ, as on CI's lavapipe: slower), its Vulkan swapchain's again once none is left (other windows, and a window
  without one, present as before; a transparent window is shown through DirectComposition from its start, its native
  layers under it as a normal window's; a layered one, where DirectComposition can't be had, has none: its frames are
  drawn as content). On those
  the composable is a transparent hole and whatever the app draws over the picture — translucent controls,
  anti-aliased subtitles, shadows — blends with it. X11 (a child window an X video sink draws into) puts the layer over
  the window's content instead, cut where the app draws over it: opaque controls and subtitles show, but a translucent
  or anti-aliased part of them over the picture shows the app's frame there, not the picture (X11 blends no child
  windows without a compositor of the app's own). Where the platform has none, the frames are drawn as content.
  Checked by shots of the compositor's picture, the app's translucent band over the bars found blended with them
  (Weston's screenshooter, Chrome's DevTools, macOS's screencapture, Windows' screen copy, KDE locally; on X11's Xvfb
  the bars and the controls only).
- (stage 20) A live stream served as one progressive file (no length, or no byte ranges served: a fragmented MP4 sent
  in chunks) is read as it arrives by the engines that read the media themselves — KompozR's MediaCodec engine and
  its software engine —: it has no duration and isn't seekable (`is_seekable` false, Media3's
  `isCurrentMediaItemSeekable`), a seek leaving it where it is and its replay or loop asking its server anew from the
  start (an app seeks by opening its URL again with the start its server takes). KompozR's own demuxer reads only an
  MP4 (fragmented, or with its header first) so — Matroska, WebM and Ogg read as they arrive are refused (its readers
  look at the file's end) and stay the platform engines' —; a media read as it arrives has no thumbnail
  (`load_video_thumbnail` gives none) and no frames read apart (`FrameDecoder`), a reader that starts late (a
  sound track chosen once more than 8 MiB has gone by, past the first 2 MiB kept) finds nothing and plays no more, and
  the software engine reports no buffering while its bytes are awaited (the MediaCodec engine does). Its connection
  fails once no byte comes for 20 s (the core HTTP layer's socket timeout, every platform's); nothing reconnects
  it.
- (stage 21) Gapless playlists and crossfades. Sample-exact joins of a playlist's sound items (each item's encoder
  delay and padding dropped) are KompozR's own engine's (every format its demuxers read: LAME's and Xing's header,
  an MP4's edit list, Ogg's pre-skip and last granule, FLAC and WAV as they are), Android's MediaCodec engine's (the
  delay and padding MediaExtractor reports — `encoder-delay`, `encoder-padding`: LAME/Xing, iTunSMPB, an edit list —,
  else the end KompozR's demuxer reads; an Ogg file read through MediaExtractor keeps its last page's padding; a local
  item only: an http(s) one is opened in a session of its own as the end comes and swapped in, with a moment's gap;
  tested by host unit tests, not on a device) and GStreamer's on Linux (its playbin3 queues the next item: lossless
  formats join exactly; Vorbis and AAC within a sample; MP3 keeps its LAME delay and padding, which mpegaudioparse
  doesn't read — KompozR's own engine trims them). Items with a picture are never joined (each opens as before).
  A crossfade (`MediaPlaybackState.crossfade`) is mixed sample by sample along its curve by KompozR's own engine
  only; elsewhere the player overlaps two sessions of its own, their volumes stepped every 20 ms (no sample-exact
  overlap: the next item starts when its session is ready, a moment after the overlap's start), and an item shorter
  than the overlap fades over its own length. The overlap is at most 12 s (`MAX_CROSSFADE_MS`); a seek during it
  ends it at once.
- Windows: the media engine plays one source at a time, so a playlist's next item is swapped in at the end (opened
  ahead, but not gapless; macOS's queue player goes on without a gap); the pitch at another speed is the engine's
  (`preservesPitch` is ignored); the media's own subtitles are read from the container by KompozR (Media Foundation's
  sources list none): Matroska's SubRip, SSA and WebVTT, MP4's timed text and WebVTT, their cues once a subtitle track
  is chosen (an HTTP source read again by ranges), and the audio tracks' names and default one from it too; HTTP
  headers go through a loopback proxy of the app's (Media Foundation sends none of an app's); timed metadata isn't
  reported (the engine gives none). macOS: headers go with AVFoundation's own requests
  (`AVURLAssetHTTPHeaderFieldsKey`); an HLS stream's video tracks are its variants (choosing one caps the adaptation
  at its size and bit rate, as AVPlayer allows); AVFoundation changes its players' states on the main thread, so a
  program of its own (not a KompozR app, whose AppKit loop or headless loop runs it) runs the main run loop
  (`kompoz_platform::macos::run_main_loop`).
- Windows' engine is tested on CI's Windows runner (wine's Media Foundation is partial: see the CI job); macOS's on
  CI's macOS runner only.
- The web's engine is an HTML `<video>` per session: it plays what the browser decodes (Chrome and Firefox: WebM
  and Matroska with VP8, VP9, AV1, Vorbis, Opus; MP4 with H.264 and AAC where the system has them), its frames
  copied into the WebGPU content on the GPU (Firefox, whose copy takes no `<video>`, through a 2D canvas). A media
  of another origin is drawn only if its server allows CORS; without it, it plays its sound and shows no picture
  (the browser forbids the page to read it). An element sends none of the app's headers: a media with
  `MediaItem.headers` is fetched whole first (a CORS request the server must allow), then played from a blob URL,
  so it doesn't stream; the browser's own headers (Cookie, Referer, User-Agent, Range) can't be set. Audio and video
  tracks are listed only where the browser exposes them (Safari; Chrome and Firefox behind a flag): elsewhere only
  text tracks. Key-frame seeks (`SeekMode.CLOSEST_SYNC`) where the browser has `fastSeek` (Firefox, Safari); Chrome
  seeks exactly. HLS, DASH and Smooth Streaming: see "Adaptive streams and offline downloads". A file FileKit picked, or one
  dropped, is played from a blob copy of its bytes (both in memory). `Res.getUri` gives a bundled file's `blob:` URL
  there.
- A video's frame as a picture (`loadVideoThumbnail`) is decoded by the engine that would play the media, so it has
  that engine's limits: none on Linux without GStreamer (and, from the kompoz tool's packages, no H.264 frame without
  `gstreamer-libav`), none of a format the platform's engine and KompozR's decoders both lack. The key frame nearest
  the time (`SeekMode.CLOSEST_SYNC`) is looked for over at most 1000 coded frames after the one before (2000 by
  KompozR's demuxer; a longer group of pictures gives the key frame before; on Linux a media KompozR's demuxer doesn't read, or one over HTTP, by GStreamer's key-unit seek, which snaps by the container's index); on the web an element's (not KompozR's
  decoders') where the browser has `fastSeek` (Firefox, Safari), elsewhere (Chrome) the exact frame; Android's
  `MediaMetadataRetriever` (ExoPlayer's fallback) picks its own. It is decoded whole and scaled down on the CPU (a
  box filter); it suspends (a coroutine's), there is no blocking call of it.
- Autoplay: a browser may refuse to start playback with sound before the user's first gesture; the player then
  reports itself paused (`isPlaying` false), as when the system pauses it.
- Android plays what the device's decoders do (MP4, WebM and Matroska, Ogg, MP3, FLAC, WAV, …; HLS, DASH and Smooth
  Streaming with their Gradle modules). Its engines run on the API 34 emulator on CI (`cargo xtask android
  media-check [--engine exoplayer|mediacodec]`) and have been tried by hand on one phone (Xiaomi 14 Ultra).
- Android has two engines (stage 17 V8), chosen by `AndroidEngine` (`EngineConfig.android_engine`,
  `create_media_playback_state(android_engine = …)`, or app-wide `set_default_android_engine`): ExoPlayer (stage 20: the
  `media-exoplayer` library, kompoz-media-exoplayer, its `:kompoz-media-exoplayer` module and its AndroidX Media3
  libraries; `media-streaming` brings it) and KompozR's own MediaCodec engine (the `media` library's: the NDK's
  MediaExtractor, MediaCodec and AAudio, its Java side `:kompoz-media` with no Google or AndroidX library). `Auto` (the
  default) is ExoPlayer when the app has `media-exoplayer` (its engine registered as it is linked and its module found),
  else MediaCodec; asking for ExoPlayer without it fails with an error saying what to add. What only ExoPlayer does:
  HLS, DASH and Smooth Streaming (opened on the MediaCodec engine, a source error says they are ExoPlayer's), offline
  downloads (refused without it, the log saying so), the disk cache (`CacheConfig`), TTML subtitles, timed metadata
  (ID3/EMSG); (stage 21) gapless playlists are both engines' (MediaCodec's: local sound items, as above). The
  MediaCodec engine plays what the device's MediaExtractor reads (MP4/MOV, Matroska/WebM, MPEG-TS, Ogg, MP3, FLAC, WAV,
  AAC, AMR, 3GP) and its decoders decode, from files and `file:` URIs, `fd:N` (a descriptor another app passed: an "open
  with"), `content://` URIs (opened by their provider), the APK's assets and http(s) URLs (read range by range through
  the core HTTP layer — `HttpEngine` or `HttpURLConnection` —, the session's headers on every request; (stage 20) one
  whose server tells no length or serves no ranges — a live stream served as one progressive file — read as it arrives
  on its first connection, which asks for no range: no duration, not seekable, played again from its start: see the live
  stream's line below); its in-stream subtitles are MediaExtractor's text tracks (MP4's timed text, Matroska's SubRip,
  ASS and WebVTT where the device's extractor lists them). Sound tracks MediaExtractor leaves out — AC-3, E-AC-3 and DTS
  in Matroska, DTS and every sound track but one in MPEG-TS — are read from the file by KompozR itself and played where
  the device has a decoder, if the media's length is known; DTS in MP4, which MediaExtractor calls AAC, is named and
  decoded as DTS. DTS-HD is played by a plain DTS decoder from its core. Listed but not played where MediaExtractor
  doesn't read them: MPEG-TS's AAC in LATM, TrueHD, LPCM, AC-4 and Opus, and Matroska sound compressed with zlib. Sound
  of more than two channels is given to AAudio with its speakers named (Android 12L+), else mixed into two channels by
  KompozR. Its speed keeps the pitch with KompozR's own time stretching (WSOLA, 0.25× to 4×), or shifts it by
  resampling; its loop seeks back at the end (a moment's gap, not ExoPlayer's gapless wrap); the audio focus and
  "becoming noisy" (headphones unplugged) pause it as ExoPlayer's do (a regained focus doesn't resume it). Its sound's
  clock is AAudio's presentation time; a device whose output never plays (no audio device) is detected after a second
  and the picture goes on by the monotonic clock. Frames are the decoder's AHardwareBuffers (an ImageReader of its
  private format, each after its fence) where the renderer imports them, else its images in memory (YUV 4:2:0, P010 for
  10-bit on Android 12+) uploaded as planes; the native layer is the decoder's output switched to the SurfaceView's
  window (`AMediaCodec_setOutputSurface`, no restart).
- A sound track the device has no decoder for (DTS on most phones) is listed by both Android engines with
  `MediaTrack.playable` false; selecting it does nothing, and a video with no other sound plays silent without an error.
  A media of that sound alone (no picture, or opened for its sound only) fails in both with `CodecError` ("format not
  supported: …", naming the formats). `MediaTrack.sample_mime_type` is the codec's as the engine tells it: a media
  element's tracks on the web don't say theirs (an adaptive stream's do).
  ExoPlayer opens MPEG-TS of 188-byte packets only (no `.m2ts`), and is told to take a transport stream's type 0x82 as
  DTS, which is what ffmpeg writes: an old US cable recording that has SCTE-27 subtitles there may not start in it.
- Colour beyond the stream's tags (stage 17 V8, every engine since V9), on every platform's frames (the renderer's LUT
  stage and the CPU model alike; the web's frames, which the browser copies as RGB, go through the same LUT pass after
  its copy, SDR ones only — an HDR element's copy isn't transformed): camera log footage (Sony S-Log3, Panasonic V-Log,
  Canon Log 3, ARRI LogC3, Apple Log, Fujifilm F-Log) is shown as log by default (its code values as they are: flat,
  never tone mapped as HDR) and made viewable by `MediaPlaybackState::set_color_transform` (`ColorTransform::ToDisplay`:
  the curve's published inverse → linear → its gamut made BT.709's with a film-like curve, or BT.2020 PQ with diffuse
  white at 203 cd/m² for an HDR view), a `.cube` LUT (`Lut3d::parse_cube`, 3D or 1D, any size and domain; at the input
  or the display stage), or both composed into one 33³ table. What the container says is read the same way by every
  engine (kompoz-video's `container`): a log curve from the camera's metadata strings in an MP4/MOV's
  `udta`/`meta`/`uuid`/`XMP_` boxes or a Matroska file's tags and info (Sony's XAVC XML, Apple's, phones'), only where
  the camera names it — DJI, Nikon, Xiaomi, Samsung and other unpublished curves are reported as an unknown log (shown
  as it is; viewable with the maker's LUT); macOS also takes Apple Log as AVFoundation tags its pixel buffers. The
  container is read from local files (paths, `file:` URIs) on the desktop engines; on Android through the NDK engine's
  sources (files, `content://`, `fd:`, assets, http(s)) for both engines; on the web from the file's first and last MiB
  fetched with range requests (or its bytes, for a picked or kept file) — a desktop player's http(s) media isn't read
  (its log not detected, its Dolby Vision left to the platform). HDR10+ (ST 2094-40) reaches each frame
  (`GpuVideoFrame.dynamic_hdr`), its scene's peak replacing MaxCLL in the tone mapping (the Bézier curve and the
  percentiles aren't used), and so does a Dolby Vision RPU's level 1 (its scene's brightest light: profile 8's in HEVC
  NAL units of type 62, profile 10's in AV1 T.35 messages; read from the samples as HDR10+ is): Android's MediaCodec
  engine reads it from the samples it feeds its decoder (HEVC/H.264 SEI, AV1 metadata OBUs); ExoPlayer, GStreamer, Media
  Foundation and AVFoundation, whose decoders don't hand it over with their pictures, have it read from the file's own
  samples at each frame's media time (MP4/MOV sample tables, Matroska blocks and VP9's BlockAdditional; ExoPlayer's
  frames matched to their media time by its frame metadata listener; Windows' frames aim their tone mapping at the
  scene's peak too) — local files on the desktop, every source the NDK engine reads on Android. The web has no HDR10+:
  browsers give neither a frame's dynamic metadata (WebCodecs' `VideoFrame.colorSpace` holds primaries, transfer, matrix
  and range only) nor the samples of an element's media, and tone map HDR themselves. Dolby Vision is decided the same
  way on every engine (`DolbyVisionConfig::decide`): the platform's Dolby Vision decoder where it has one (Android's
  `video/dolby-vision`, Windows with Dolby's extension, AVFoundation — which decodes every profile —, the browser's
  `dvh1`/`dvav`/`dav1` per `canPlayType`; its output's colours as it says them), else its base layer where that is a
  picture of its own (profile 8.1 and 7 as HDR10, 8.4 as HLG, 8.2 and 9 as SDR, 10 by its AV1 base; in those colours on
  Android's engines and GStreamer, which has no Dolby Vision decoder; Media Foundation and the browser convert the base
  layer's colours themselves), its enhancement layer and the RPU's reshaping and other levels ignored; profile 5 (IPT,
  no compatible base) without a Dolby Vision decoder is refused with a codec error saying so, never shown in wrong
  colours (ExoPlayer before it starts; the web's element once its head is fetched).
- Audio effects (`loudnessGainDb`, `equalizer`, `outputLevelDb`) are KompozR's own processing on every native
  engine (Nucleus's: peaking filters of Q 1.41, a gain, the RMS level after them), run where each engine hands out
  its decoded audio: GStreamer's audio filter, a Media Foundation transform inserted in the engine, an
  `MTAudioProcessingTap` on the item's audio mix, an ExoPlayer audio processor. macOS: AVFoundation applies an audio
  mix to files only, so an HLS stream gets no effects and no level there. The web: the element's sound goes through
  a WebAudio graph (peaking `BiquadFilterNode`s, a gain, an analyser), made once a non-flat effect or the skipping is
  first asked for; a media of another origin whose server doesn't allow CORS gets none (WebAudio would silence it:
  it keeps its sound, without effects, level or skipping); the graph's `AudioContext` starts with playback, which a
  browser may refuse before the user's first gesture (then no sound, as for autoplay). Android's platform
  `Equalizer`/`LoudnessEnhancer` aren't used: their device bands and their place after any measurement would make
  the platforms differ.
- `skipSilence`: ExoPlayer skips silences itself (Android: shortened to a fifth, as Media3 does). Elsewhere KompozR
  watches the decoded audio (a block is silent below about -30 dBFS, ExoPlayer's threshold) and seeks over a
  silence of 450 ms or more as playback reaches it, 100 ms kept at each end — shorter pauses play as they are, and
  each jump is a seek (a video's picture may pause a moment there). How far ahead the silence's end is known depends
  on the engine's buffering (Linux: 2 s of audio held for it; Windows: what the engine decodes ahead), so a long
  silence may take more than one jump. Where nothing is seen ahead — the web's element, macOS's tap (AVFoundation
  hands it the audio just as it is played) — a silence is played 4× faster (above 4× players mute) from 100 ms into
  it until the first sound, which may reach the speakers a little fast; Windows does the same where its effect sees
  no further than the position. 8 s with 3 s of silence play in about 5.8 s on Linux, Android and the web, 6.2 s on
  macOS.
- `probeMedia` reads MP4/QuickTime, Matroska/WebM, MPEG-TS (packets of 188 and 192 bytes), AVI, MPEG program
  streams, FLV and ASF/WMV itself on every platform, their headers within a budget of reads, and local Ogg, FLAC, MP3,
  WAV and IVF files through KompozR's own demuxer. An AVI's length is its main header's frames (an OpenDML file's
  extended count where there is one), a program stream's the span of its first and last time stamps, an FLV's its
  `onMetaData`'s (else its last tag's time), an ASF's its file properties' play duration less its preroll. An MPEG-TS file's tracks are those of its PMT (a private stream without a
  descriptor isn't listed); a picture size or duration it doesn't find is asked of the platform. A
  fragmented MP4 that has neither a duration nor an index is measured only from a file (over HTTP its `durationMs` is
  null), a Matroska track's `bitrate` is known only from its muxer's statistics tags, and HDR10+ is looked for in the
  first three pictures. Other media are the platform's to tell: on Android the NDK's MediaExtractor (no HDR10+); on the
  desktop and the web, and for adaptive streams everywhere, a paused, silent session of the engine (one at a time on a thread, given
  up after 15 seconds), which tells no codec MIME types or `codecs`, no Dolby Vision, the channels and sample rate of the
  playing audio track alone, and only media the engine can open. A server without byte ranges is read up to 4 MiB. On the web a media of another
  origin without CORS is told by the browser's element: its size and duration.
- Windows: CI's runner has no sound device, and a media of sound alone can't play there (the engine says "no sound
  device"): the effects and the silences in playback have not run on Windows; the effect itself (the transform the
  engine is given) is tested as Media Foundation drives it, under wine too.
- Picture-in-picture is the activity's, on Android: see "Android's external surfaces and a video's window".
- On Linux, an audio or subtitle track chosen while paused switches when playback resumes (GStreamer's `playbin3`
  can't switch a paused stream).
- Fullscreen fills the app's window (a dialog over it), not the screen.
- Headless (`KOMPOZ_HEADLESS=1`, kompoz-test), media no platform engine plays there play on the dispatcher's clock
  (`kompoz_media_engine::clocked`): their length, picture size and tracks from KompozR's header reader, the position
  moving with the test's clock, their frames where KompozR decodes them (VP8, VP9, AV1, Theora), else a dark frame of
  the picture's shape. No sound is heard and no H.264, HEVC or AAC is decoded there. Nor is there a network: an
  http(s) URL fails to open as on a device offline (ExoPlayer's `ERROR_CODE_IO_NETWORK_CONNECTION_FAILED`: a
  `NetworkError`) unless `ClockedEngine::with_media` describes it.

## Video editing and export

- The media transformer (`kompoz-media-transformer`, Media3's Transformer) exports on Android (MediaCodec's
  decoders and encoders, MediaMuxer), Linux (GStreamer), Windows (Media Foundation: an `IMFSourceReader`'s frames,
  Windows' H.264, HEVC and AAC encoders, an `IMFSinkWriter`'s MP4) and macOS (AVFoundation: an `AVAssetReader`'s
  frames, VideoToolbox's H.264 and HEVC, AudioToolbox's AAC, an `AVAssetWriter`'s MP4 — a QuickTime movie where the
  path ends in `.mov`), in a window and on the headless platform alike (an app's UI tests export too). The web tells
  the listener's `on_error` (`ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED`) that it isn't supported there yet; a player's
  `set_video_effects` works everywhere. `Transformer::is_supported()`, `supported_output_mime_types()` and
  `is_hdr_output_supported()` say what the device can do (KompozR's: Media3 has no such query); the pictures need a
  GPU device (a software one, lavapipe or llvmpipe, does).
- (stage 20) On Linux the decoders and encoders are GStreamer's plugins, found as the export runs (in a window and on
  the headless platform alike): H.264 from VA-API,
  NVIDIA's, Quick Sync or V4L2 encoders where one works, else x264 (gst-plugins-ugly) or OpenH264; HEVC likewise, else
  x265; AAC from fdk-aac, gst-libav's `avenc_aac`, VisualOn's or FAAC; Opus from `opusenc`; `mp4mux` (or `qtmux`)
  writes the file. A device without the format asked for falls back to the other of its kind (HEVC and H.264, AAC
  and Opus: `on_fallback_applied`); without either, or a media whose decoder is missing, the error names what
  GStreamer lacks. A hardware encoder is tried on a test picture of the output's size before it is used (a few
  hundred milliseconds, once per size). Some VA-API drivers write HEVC Main 10 headers that ffprobe reads as Main.
  The kompoz tool's prebuilt GStreamer packages have none of the software encoders but Opus's ("Video player"): an
  app run with them exports H.264 or HEVC only through a hardware encoder's plugin, where the packages have one.
- (stage 20) On Windows, HEVC needs the HEVC Video Extensions or a GPU's encoder (without one the transformer writes
  H.264 and says so in `on_fallback_applied`), and HDR (HEVC Main 10) an encoder taking P010 (a GPU's), else the
  video is tone mapped to SDR. Media Foundation's AAC encoder takes 44.1 and 48 kHz only: sound at another rate is
  resampled to 48 kHz. Windows and macOS write no Opus (an Opus output falls back to AAC). A Windows Server without
  its Media Foundation feature has no encoders: `Transformer::is_supported()` is false there.
- (stage 20) On Windows and macOS the decoded pictures come in memory (the export's renderer imports no decoder's
  buffers there): one copy a picture. The encoder names in `ExportResult` are the platform's (Windows' MFT friendly
  names; on macOS VideoToolbox's first encoder of the codec, AudioToolbox's AAC).
- Its items are video and audio files; image items (Media3's `setImageDurationMs`) aren't supported, and
  `set_transmux_audio` / `set_transmux_video` are ignored: everything is decoded and encoded again.
  `set_flatten_for_slow_motion` is kept but does nothing.
- (stage 20) Fragmented MP4 sent as a stream (`InAppFragmentedMp4Muxer`; `start_to_stream`) carries no index of its
  fragments (no `sidx`, no `mfra`; the file Android's and Linux's write ends with an `mfra`): a player seeks in it only
  once it has all of it (ExoPlayer plays a stream of it as unseekable);
  to seek in a stream the app starts another export from the position (a clip's start begins at the key frame before
  it). Media3's other `Muxer.Factory`s (`DefaultMuxer`, an app's own `Muxer`) aren't taken: KompozR's muxers are the
  platform's. Linux's fragmented output writes no edit list for the sound encoder's priming (its `mp4mux` file
  doesn't either): the sound track can be a frame or two of AAC longer than the video. On macOS a fragmented export needs macOS 11
  (AVAssetWriter's segments) and writes AAC alone (Apple's HLS profile); before 11 it fails saying so. On Windows
  the fragments are Media Foundation's fragmented MP4 sink's, one from each key frame; where the sink goes back to fix
  a box, the stream (which already has it) keeps the first bytes. The web exports nothing yet (see the reference:
  WebCodecs' encoders and KompozR's muxer could).
- The colour effects of an item (`RgbMatrix`, `HslAdjustment`, `SingleColorLut`) are baked into one table: they can't
  change over time (an `RgbMatrix` whose matrix depends on the time is taken at 0), and they colour the frame only,
  never the overlays, wherever the overlay is in the list (Media3 colours an overlay drawn before a colour effect).
- (stage 20) One video sequence without gaps or transitions keeps its source's frames: the output's frame rate is
  its first item's (60 at most; `set_frame_rate` doesn't resample it), a later item of a higher rate has frames
  dropped to it. Several video sequences, a gap or a transition are drawn on the composition's clock
  (`set_frame_rate`, else the first video's rate, 60 at most): each layer shows its frame at or before each tick
  (frames repeated or dropped, never blended between). The composited picture's size is the compositor settings'
  (Media3's default: the first video input's after its effects, made even); an item of another size is fitted into
  its layer, centred.
- (stage 20) `input_id` in `VideoCompositorSettings` and `TrackLayout`'s tracks count the video sequences only (in
  Media3 it is the sequence's index among all of them): a music sequence doesn't move the tracks after it. Media3's
  `DefaultVideoCompositor` picks a secondary input's frame closest in time to the primary's; KompozR shows each
  layer's frame at or before the tick. A layer's alpha below 1 is drawn as one group (its item's overlays fade with
  it).
- (stage 20) Transitions are KompozR's (Media3's Transformer has none): crossfade, fade to black and slides left and
  right, 0.2 to 2 s, decided per item (`set_transition_in` / `set_transition_out`); no wipe, zoom or custom shader
  transition.
- (stage 20) A composition effect of colour or geometry draws the composited picture a second time (it is read
  back from the GPU and drawn through the effects: one more copy a picture); overlays alone are drawn in the same
  pass.
- The output's sound is AAC (Opus where the device has no AAC encoder, or `set_audio_mime_type` asks for it) at
  the first sound item's rate (8 to 48 kHz), mono or stereo (more channels mixed down).
  The composition's own audio processors aren't told the end of the stream: one that holds samples back (a delay, a
  time stretch) loses its last ones.
- HDR: HLG is made with a 1000 cd/m² display's OOTF; Dolby Vision is exported as its base layer's HDR (HDR10 or HLG),
  never as Dolby Vision. A device without an HEVC Main 10 encoder gets SDR (said in `on_fallback_applied`).
- The preview (`VideoPlayerState::set_video_effects`) times overlays by the media's position (a composition's
  clipping and speed aren't the player's), and isn't drawn in `VideoSurfaceType::NativeLayer`'s surface of the
  system's own.
- (stage 20) `CompositionPlayer` draws each picture on the GPU and reads it back (an RGBA copy a picture, at most
  `set_max_height` high: 720 by default) for `VideoPlayerSurface` to show; it plays at speed 1 only (the state's
  `playback_speed` doesn't change it), without proxies (each item's own media decoded, as the export does), always
  SDR, and from the platform's export backend (Android, Linux, Windows, macOS; elsewhere opening it says the
  platform has no export). A media that can't be opened is left out of the preview where the export fails on it.
  What a media player has and a composition doesn't (URIs, playlists, tracks, subtitles) does nothing on it.

## Android's external surfaces and a video's window

- `AndroidExternalSurface`, `AndroidEmbeddedExternalSurface` and the window's brightness, orientation and system
  bars are Android's. They build on every platform (an app's code is one), but elsewhere the surfaces lay out and
  show nothing (`onSurface` is never called) and `screenBrightness`, `screenOrientation` and `hideSystemBars` do
  nothing. A desktop's full screen is `WindowState.placement` (`WindowPlacement.Fullscreen`), the web's the browser's
  own; desktops have no window brightness or orientation.
- (stage 20 U2) Picture-in-picture, on every platform, needs the `pip` library (kompoz-pip); without it
  `enterPictureInPictureMode` returns false and `maxNumPictureInPictureActions` is 0. The wallpaper's own colors
  (`wallpaperLightColorScheme` …) need the `wallpaper-color-scheme` library (kompoz-wallpaper-color-scheme); without
  it they are the accent's schemes (`dynamicLightColorScheme` …), Material's baseline where there is no accent either. (The system's own colors, Android 12's and the accent, are the core's.)
  With it the wallpaper is read on Android, Linux and Windows; macOS, the web and headless runs have no wallpaper's
  colors (the accent's schemes there too).
  On Linux the library finds the wallpaper only on the desktops it knows (by `XDG_CURRENT_DESKTOP`): KDE Plasma,
  GNOME and the desktops keeping its settings (Unity, Budgie, Pantheon), Cinnamon, MATE, Xfce and Yurt (no picture
  decoded: the palette Kilim writes in `$XDG_CONFIG_HOME/yurt/kilim-palet.toml`, with where it comes from; none while
  Kilim has written none, or the file is not of the format); elsewhere (Sway, Hyprland, COSMIC, LXQt …) the wallpaper's
  colors are none. KDE Plasma's slideshow wallpaper isn't read. `is_dark_theme_system_setting` and
  `is_wallpaper_color_system_setting` are true on Yurt alone: no other desktop KompozR knows keeps either as one setting
  for every app (Android, Windows and macOS have a system dark theme, but their apps keep their own theme setting).
- (stage 19) Picture-in-picture on desktops and the web (the activity's window, the guide's chapter 10):
  - Wayland can't put a window above the others nor place it. With wlr-layer-shell (KDE Plasma, Sway, Hyprland) the
    window is reopened as an overlay layer surface (its GPU surface made again: a frame's pause), moved and resized
    by KompozR within its output, not to another output; without it (GNOME) it is a small frameless toplevel the
    compositor places, under the others as they are raised. The coming `xx_pip_v1` protocol (KWin 6.8 has it behind
    `KWIN_WAYLAND_SUPPORT_XX_PIP_V1`) isn't used: its XML isn't in the protocols KompozR carries.
  - X11's window managers differ: the aspect ratio is a size hint, kept by KWin, Mutter and Xfwm, not by every
    tiling one; a tiling window manager may tile the window anyway. Being on every desktop is asked (the sticky
    state and desktop 0xFFFFFFFF) but KWin's virtual test session, of one desktop, kept it on desktop 0.
  - The web's is Chromium's Document Picture-in-Picture (116+), entered from a user's gesture (a click) or by the
    media session as a video plays and the tab hides; a refusal reads as entered, then left. Firefox and Safari have
    none (`maxNumPictureInPictureActions` 0). The video's own (`enterPip`) is the `<video>`'s in Chromium and Safari;
    Firefox lets no page open one, so a KompozR app has no picture-in-picture there.
  - macOS's AVKit picture-in-picture plays from a hidden player layer under the window's content when the video is
    drawn as content; it has not run on a Mac by hand (CI builds it), nor has Windows' window on a real desktop
    (wine tests the styles, sizes and sizing).
  - The controls are KompozR's drawing over the app: no system controls (a desktop's PiP has none to give); actions
    beyond the first three aren't shown.
- `AndroidExternalSurface` is a `SurfaceView` laid out at the composable's bounds (cut to the part that shows, moved
  out of the window when none does): a rectangle, not drawn with the composable's alpha, transform or shape, as in
  Compose. Behind the content (`Behind`, `MediaOverlay`) the composable leaves a transparent hole in what is drawn
  under it in its layer; inside a `graphicsLayer` drawn offscreen (an alpha below 1, a blend mode, an offscreen
  compositing strategy) the hole reaches that layer only, so what is under the layer shows there instead of the
  picture (Android's hole punch reaches the window). Its place follows the composable's within a frame or so (the
  view's moves are the system's, KompozR's frames Vulkan's).
- KompozView (the app's own surface) is made translucent, and its Vulkan swapchain presents with its alpha, only while
  a surface is behind it; an app without one keeps its opaque surface. Each change makes KompozView's surface again
  (its format), so the first frame after it may be late. Before Android 16 (`SurfaceView.setCompositionOrder`), with a
  `MediaOverlay` surface KompozView is put over the window, and an `OnTop` surface's order against it is then the
  system's.
- `AndroidEmbeddedExternalSurface`'s frames are drawn by GLES into an RGBA image, copied and uploaded (as the media
  player's Android frames are): dearer than the other one, for a picture that must take part in the UI's effects.
- Picture-in-picture: the app's manifest must allow it (`android:supportsPictureInPicture="true"` on its activity:
  the showcase's does, `kompoz new`'s template says where); an aspect ratio outside Android's 1:2.39 to 2.39:1 is
  brought within it; an action's icon is an encoded image or a drawable named by its package and name (the system's
  `android` media icons), not a vector; auto-enter before Android 12 is KompozActivity's `onUserLeaveHint`. The title,
  subtitle, close action and expanded aspect ratio need Android 13; auto-enter and seamless resize Android 12.
- These have run on the API 34 emulator (`cargo xtask android window-check`), not on a phone; Android 16's composition
  order hasn't run anywhere.

## Adaptive streams and offline downloads

- HLS, MPEG-DASH and Smooth Streaming (Nucleus's media-hls, -dash, -smoothstreaming: `kompoz-media-hls`, `-dash`,
  `-smoothstreaming`) play on every platform: Linux by GStreamer's demuxers (hlsdemux2, dashdemux2, mssdemux2: in
  gst-plugins-good and -bad; H.264 streams need gst-libav), Windows by Media Foundation's media engine, Android by
  Media3's modules (the `:kompoz-media-hls`, `:kompoz-media-dash` and `:kompoz-media-smoothstreaming` Gradle modules:
  an app's project without one can't play that format, and says so), macOS HLS by AVFoundation and DASH and Smooth
  Streaming through KompozR's bridge (served as HLS on loopback), the web by KompozR's own player over Media Source
  Extensions (where there are none the element plays what it can itself: Safari's HLS).
- Variants are video tracks everywhere; choosing one caps the adaptation. Linux pins the demuxer's bitrate range on it
  (an HLS variant by its `AVERAGE-BANDWIDTH` when it has one, what hlsdemux2 compares); Windows opens the source again
  with its manifest served (by the loopback proxy) with that variant alone, and goes back to where it played — a
  short pause at the switch; Android and the web switch at once (what is buffered past the position of another is
  dropped); macOS caps AVPlayer's peak bit rate.
- Subtitles of a stream: WebVTT (HLS's renditions, DASH's files) shows on Linux, Android, macOS and the web; Windows'
  engine lists no subtitle renditions of HLS. TTML (DASH's and Smooth Streaming's `stpp`) shows on Android only.
- Timed metadata: a DASH manifest's events everywhere; in-band events and timed ID3 (`emsg`, a transport stream's ID3)
  on Android and the web.
- The web's player: transport streams are remuxed into fragmented MP4 (H.264, AAC, MP3; not H.265, which then fails
  as a codec error); `AES-128` segments are decrypted, `SAMPLE-AES` and any DRM (PlayReady, Widevine, FairPlay,
  DASH's encrypted adaptation sets) aren't played anywhere by KompozR's own code. It adapts to the throughput it
  measures (a moving average, 80 % of it), keeps 30 s ahead, and reads a live manifest again as often as it says.
- Downloads (`MediaDownloads`): a live stream can't be stored. Desktop: in the app's data directory
  (`KOMPOZ_MEDIA_DOWNLOADS_DIR` instead), a file fetched in 4 MiB ranges, a stream resource by resource, every
  variant and rendition (no choice of what to store); a stored stream is served to the engine on loopback. The web:
  Cache Storage, a resource at a time (a paused file starts over), within the browser's quota. Android: Media3's
  `DownloadManager`, whose cache is keyed by URL: two downloads sharing segments' URLs share them.

## Media session, media controls and the audio player

- The system's media controls (kompoz-media-session, kompoz-media-control) are one per app, as Nucleus's: the latest
  `MediaSessionBinding` (or `MediaSessionEffect`) shows its player. On the desktop and the web releasing any binding
  unregisters the app's controls (two players shown at once take turns); on Android the binding before it is shown
  again, and after the last one the session stays the app's for 3 s (a player scrolled out of a list and back keeps
  it rather than make it anew).
- Linux: an MPRIS player on the session bus (KompozR's own D-Bus client), checked on a bus of the tests' own and in
  the showcase's media check on a virtual kwin; KDE's and GNOME's media applets themselves haven't been looked at.
  Its `DesktopEntry` is the app's id (the desktop file KompozR's packages install), its rate 1 only (`Rate` set by the
  media center is accepted and ignored, as Nucleus's).
- Windows: System Media Transport Controls of a hidden window of KompozR's own, tested on CI's Windows runner only
  (wine has no SMTC: there the controls are off). The media flyout names the app by its Start Menu shortcut (a
  classic installer's is given the app's AppUserModelID); fast forward and rewind seek by 10 s; SMTC has no app's
  volume.
- macOS: Now Playing and the remote command center, tested on CI's macOS runner only (`tests/now_playing.rs`); the
  app's name and icon are its bundle's (a program run outside a bundle shows as its executable); no app's volume.
- Android (stage 21): without Media3 the session is the framework's own `android.media.session.MediaSession` of
  `:kompoz-media-session` (the `media-control` library's module, no AndroidX): the lock screen's and the quick
  settings' controls, headsets' and Bluetooth's buttons while the session is the system's latest, its artwork read
  by KompozR (a URL's downloaded through the core HTTP layer), a `Notification.MediaStyle` notification (the app's
  icon as its small icon; previous, play or pause, next) posted by a `mediaPlayback` foreground service while it
  plays and left as a plain notification while it is paused. What it doesn't do: a play key with the app's process
  gone (no playback resumption), the browsable library (`is_media_library_available` false: Android Auto, Wear OS),
  a notification when Android refuses the foreground service from the background (Android 12 and later: the
  notification is posted without it, and playback in the background may be stopped by the system). Tested by
  compiling it and its rules' host tests only, not on a device. Media3's session (`media-session-media3`, or
  `media-exoplayer` with `media-control`) is as follows.
- Android with Media3: Media3's session (media3-session 1.11.1, the player's version) in a `MediaLibraryService` of
  `:kompoz-media-session-media3`'s (kompoz-media-session-media3's module, stage 21; stage 20: `:kompoz-media-session`;
  it shows either engine's playback, the service's own playback resumption plays through an ExoPlayer of its own), as
  Nucleus's: Media3's own media
  notification (its small icon Media3's, its channel named by Media3's strings) and foreground service, started as the session first plays; starting it from the background can
  be refused by Android (the session's controls still work, without the notification). A headset's or a car's play
  key with the app's process gone resumes playback through Media3's `MediaButtonReceiver` (declared by the module):
  the service's own player plays the library item played last, its folder from it on (nothing when no library item
  was played: a player the app opened by itself isn't resumed). A controller's edits of the playlist (adding,
  moving, removing items) are not taken: the playlist is the app's. Tested on the API 34 emulator only (`cargo
  xtask android media-check`, the play key pressed with `adb shell input keyevent`).
- The media library (`MediaLibraryEffect`, `MediaLibraryBinding`: a tree of `LibraryItem`s) is browsed on Android
  alone, with Media3's session (stage 21: `is_media_library_available`) — Android Auto, Android Automotive, Wear OS and the system's playback resumption, through the same service
  (exported, with the framework's and Media3's browser actions); the desktop and the web have no system browser of an
  app's media (there it is shown nowhere). One library per app, the latest binding's. Android Auto lists an app once
  its manifest says so, one line of its own (an app without a library mustn't show in the car):
  `<meta-data android:name="com.google.android.gms.car.application"`
  `android:resource="@xml/kompoz_automotive_app_desc" />`
  (the showcase has it). The tree is kept in the app's files: a browser connecting while the app isn't running (its
  process started for the service) browses it and plays it with an ExoPlayer of the service's own, as it does once
  the app's `MediaLibraryEffect` leaves the composition; while the app shows its library, an item played from a browser
  goes to the app's `onPlay` (its folder's playable items from it on, Android Auto's way), and the app's player shown
  in the session (`MediaSessionEffect`) is what the browser sees play. Searching (Android Auto's search box and voice)
  finds playable items by every word of the query in their title, artist or album. Artwork is handed to other apps as
  `content:` URIs of `:kompoz-media-session-media3`'s read-only provider (only the URIs the app made artwork; a URL's picture
  downloaded once into the app's cache, through the core HTTP layer as a media's URL is). Items take no HTTP headers (an
  app's `onPlay` can add them; the service's own player plays without them). Checked with the framework's and Media3's
  browsers bound to the service in the showcase's media check on the API 34 emulator, not in a car or the Desktop Head
  Unit.
- The web: `navigator.mediaSession` (what the browser shows depends on the browser and the OS), checked headless in
  Chrome and Firefox by `cargo xtask web media-check`.
- iOS isn't one of KompozR's platforms: Nucleus's iOS session has no counterpart.
- The audio player and the sessions live on the UI thread, as every KompozR state (Nucleus's `AudioPlayer` may be
  called from any thread).
- `MediaControlService` delivers its events typed (`MediaControlEvent`), not as the JSON Nucleus's native bridges pass
  across JNI.

## mpv

- libmpv isn't a part of KompozR's crates: it is loaded at run time, the system's (Linux's `mpv`/`libmpv` package; on
  Windows `libmpv-2.dll` beside the app or on the `PATH`; on macOS Homebrew's `mpv`), the app's own copy named with
  `KOMPOZ_MPV_LIBRARY`, or (stage 20) the kompoz tool's prebuilt `libmpv` package, which `kompoz add mpv` fetches
  after a yes: Linux (x86_64, aarch64: mpv built without its GPL parts) and Windows (x86_64, ARM64: mpv's own LGPL
  build); none for ARMv7 Linux or macOS. Only libmpv 2 (client API 2.x) is loaded.
- Android and the web have no mpv: `MpvPlayerState` there is unavailable (its `error` says why) and `MpvPlayer` shows
  that in its place. KompozR's own media engine plays on them.
- Windows and macOS: only compiled and checked with the fake mpv here (no run against a real libmpv on them yet). The
  picture is drawn by mpv's software renderer (the CPU's), slow for large videos; mpv's Direct3D 11 render API and an
  OpenGL/Metal path aren't used, and `MpvSurfaceType.NativeLayer` is `Texture` there (mpv can't draw into those
  platforms' layers).
- Linux, `Texture`: frames go to KompozR's renderer as dmabufs where mpv's EGL device is the renderer's GPU and the
  renderer imports the driver's format and modifier (checked per size); otherwise each frame is read back into memory
  and uploaded (a copy each way). mpv draws at the size the picture is shown at, capped at 8192 px a side.
- Linux, `NativeLayer`: on X11 it is mpv's own `gpu` output in the layer's window: KompozR's clips, transforms and alpha
  don't reach it, what the app draws over it cuts it (X11's shape), and its frames are timed by mpv, not by KompozR. On
  Wayland the subsurface is synchronised with nothing of KompozR's (desync): a resize may show a frame at the old size
  for a moment. Where the layer can't be made, or on Wayland EGL fails, it falls back to `Texture`.
- One `MpvPlayer` shows a state's video at a time (mpv has one video output); a second one composed meanwhile shows
  nothing.
- The state's properties come from mpv's thread through the UI thread's event pump: a composition sees them a frame
  or so after mpv. `property(name)` observes a property for as long as the state lives (mpv's observers aren't
  removed when no composition reads it any more).
- With hardware decoding on (the default, `hwdec=auto-safe`), mpv's render API loads its hardware decoders'
  interops as the player's context is made: on a GPU asleep (a laptop's NVIDIA, CUDA's) that may take seconds before
  the first picture (mpv plays on meanwhile). `hwdec=no` loads none (`gpu-hwdec-interop=no` with it); `hwdec` turned
  on later at run time decodes into memory then (`*-copy`).

## Charts

`kompoz-vico` has Vico 3.x's line, column and candlestick charts and its pies, with scrolling, zooming, markers,
legends, decorations, fading edges and animated changes of the data. What differs from Vico:

- A `null` or a NaN in a series is a gap, which Vico doesn't have.
- A series' key is a text, an integer or Unit, not any object.
- A horizontal axis's line reaches over both vertical axes' lines, and an `End` title has its room at the axis's end
  from right to left too.
- `BaseAxis.Size` limits the labels' width as well as the axis's.
- `runTransaction` builds the models where it is called (Vico moves to `Dispatchers.Default`): nothing in it waits.
- A marker locked to its place (`CartesianMarkerController.Lock.Position`) is found again from that place when the
  chart is drawn, where Vico replays the interaction: the same targets, the listener told at the next frame.
- In Rust, Vico's `Interaction` is `CartesianMarkerInteraction` (Compose's `Interaction`, a press of an interaction
  source, is another), `marker at x` is `scope.at(&marker, x)`, and what Vico nests in a companion is a function of
  its own (`Zoom.fixed()` is `fixed_zoom()`, `PieSize.Inner.fixed(…)` is `fixed_inner_pie_size(…)`).
- A chart and a pie have no accessibility description of their own: give one with `Modifier.semantics`. Neither the
  marker nor a pie's rotation is reachable from the keyboard.
- Drags, flings, pinches, the mouse wheel, hovering and a pie's turning were tried in headless tests only, with
  injected pointer events, not by hand in a window or on a device.

## Files' types, huge text files and PDF pages

- `kompoz-mime`'s table is Android's (MimeTypeMap's, about 330 extensions) with a few common ones added; its guesses by
  bytes read the first 16 KiB and know the common formats only (no libmagic database): a format it doesn't know is
  text when its bytes are text, else `application/octet-stream`. A ZIP's kind (APK, JAR, OpenDocument, Office, EPUB)
  is told by its first entries' names.
  On Linux the `shared-mime-info` feature reads the desktop's own database instead (the XDG data directories' shared
  MIME info), as GIO does, read once as the app first asks: a database installed or updated while the app runs is
  seen from its next start. Its XML namespaces (an XML file's type by its root element) and tree magic (a mounted
  disc's type by its folders) aren't read, nor its descriptions and icon names. The other platforms have the table alone: Windows' registry, macOS's Uniform Type Identifiers and
  Android's own `MimeTypeMap` aren't asked, so that a type is the same on each of them.
- `kompoz-file-icons`' kinds are KompozR's own grouping (no Compose or Android counterpart); its icons are Material's
  extended set's, so a theme's icons build into the app with that theme's feature.
- `kompoz-textviewer` highlights line by line with simple rules (keywords, strings, comments, numbers, annotations), not
  a parser: a language's every construct isn't told (Rust's lifetimes, Kotlin's string templates' code, a here-doc),
  and a string or comment going on over a cut long line is told again from the cut. Text is read as UTF-8 (a BOM
  skipped; UTF-16 files aren't decoded). Long lines (over 4 KiB) are cut into rows of their own, numbered with the
  line's number. A selection is of the rows composed: copying more than a screen's rows goes through `state.text(from,
  to)`. Tabs are shown as 4 spaces' width, not as tab stops. Search is of plain text (no regular expressions), within
  a row (a match over a cut long line's rows isn't found), at most a million matches.
- `kompoz-pdf`: the desktops have no PDF engine of their own here: PDFium or Poppler's GLib API is loaded at run time
  where installed (neither is part of KompozR, and the kompoz tool doesn't fetch or ship one yet), else documents
  can't be opened (`PdfError.Unsupported`). macOS's own PDFKit and Windows' `Windows.Data.Pdf` aren't used. PDFium was
  checked only by its API here (no PDFium on the development machines); Poppler on Linux. The web has none (pdf.js
  would need to be the app's own script, and isn't there offline). Pages are rendered whole into bitmaps (no tiles, no
  text layer, no links, forms or selection); a password needs Android 15 there. A page rendered meanwhile can't be
  cancelled: its result is dropped.
- Android's `KompozPdf` (`:kompoz-pdf`) and the PDF composables have run in headless tests only, with a test's engine,
  not yet on a device or the emulator.

## Audio tags

- `kompoz-audio-tags` doesn't read or write: Ogg FLAC (refused), an Ogg file of several streams interleaved (read,
  not written), RF64 (WAVs over 4 GiB), Matroska/WebM, WMA/ASF, Lyrics3 and an ID3v2 tag appended at an MP3's end
  (left as they are), MP4 chapters. (stage 21) A CAF file's `info` chunk is read, not written (a save says it isn't
  supported); a DSDIFF file's `DIIN` title and artist are read, not written (its `ID3 ` chunk is what is written); a
  DSDIFF file whose `ID3 ` chunk comes before its DST index isn't written (the index's places would move); WavPack's
  and Monkey's Audio's APEv2 tag has no padding, so a change of its length over a path writes a new file. A fragmented MP4 is written only where
  its `moov` keeps its size or shrinks.
- An MP3's ID3v2 tag is written in its own version (a new one: 2.4), without unsynchronisation, the extended header
  (its CRC would be wrong) or a footer, which a tag that had them loses; ID3v1 and APEv2 are updated where the file
  has them, never added; only the first ID3v2 tag is read and written (later ones are kept as they are). In ID3v2.2
  and 2.3 text is written in ISO-8859-1 where it fits, else UTF-16. Encrypted frames are kept, not read. A frame of a
  kind this doesn't know can be set only as text (`TXXX:…`, `COMM:…`, `USLT:…`, a `T…` or `W…` frame) or removed.
- The audio's properties (`sampleRate`, `bitsPerSample`, `bitrate`, `channels`, `durationMs`) are read from headers
  only, nothing decoded or counted: AAC in ADTS has no length or bitrate (its frames would have to be counted); a
  variable-bitrate MP3 without a Xing or VBRI header says its first frame's bitrate and a length worked out from it;
  HE-AAC that signals its SBR only implicitly (not in its `AudioSpecificConfig`) says its core's rate, half the rate
  heard; an Ogg file of several streams interleaved counts every stream's pages in its bitrate.
- An MP4's covers read as front covers and lose a picture's description (`covr` has neither); APEv2 keeps a
  picture's description where its file name goes. ID3v2.2's pictures are written as PNG or JPEG (its three-letter
  image formats; another type is said to be JPEG).
- A track's or disc's total without its number can't be said in ID3v2's `TRCK`/`TPOS` or APEv2's `Track`/`Disc`
  (`number[/total]`; `0/12` is a number 0 to most readers): it is written as a `TXXX` or an item `TRACKTOTAL` /
  `DISCTOTAL` of its own, which players that read only `TRCK`/`TPOS` don't see. ID3v1 and a WAV INFO's `ITRK` hold
  no total (the ID3 tag or chunk beside them has it; a WAV INFO's `IPRT` holds it beside a number only). A number 0
  is read as none in every format and never written.
- Saving over a descriptor (`saveFd`, `save_to`) can't be atomic: an interruption while a FLAC's, an MP3's or an Ogg
  file's audio is moved leaves a stretch of it twice until the save is made again (the guide says what each format
  does). An MP4 saved over a descriptor keeps its old `moov` as a `free` atom, its new one after the audio, so the
  file isn't "fast start" any more; a save over a path writes it back compactly. A path's save replaces a file with
  other hard links by a new one: the other links keep the old file. Windows replaces a file open elsewhere only
  where its other openers allow it (`save` then fails, the file untouched).
- The length (`durationMs`) is what the file's headers say: a VBR MP3 without a Xing/Info or VBRI header is measured
  from its first frame's bitrate.
- Written files were checked with ffprobe/FFmpeg, `flac -t` and `metaflac` here; not yet against foobar2000, Mp3tag,
  iTunes or Android's `MediaMetadataRetriever` on a device.

## Archives (kompoz-archive)

- Not read: zip entries encrypted or compressed otherwise than stored or deflated (Deflate64, bzip2, LZMA, Zstandard
  in a zip), split or spanned zips, GNU tar's sparse files (each refused with `Error::Unsupported`); Zstandard frames
  made with a dictionary; `.lzma` (LZMA alone, before xz), `.bz2`, `.7z` and `.rar` files.
- Not written: encrypted zips, a zip's NTFS times or Windows attributes (a folder's aside), tar's user and group names,
  extended attributes and ACLs; a hard link is written as a second copy of its file. The xz encoder writes one block on
  one thread; the Zstandard encoder has no optimal parser (zstd's levels 16 and up), long-distance matching or
  dictionaries, and is single-threaded (its ratio beside zstd's: [the archives reference](reference/en/archives.md)).
- Unpacking sets a file's modification time and mode, a folder's mode, never an owner; a folder's time is left as
  unpacking made it. On Windows modes aren't set and a symbolic link is made only where the user may make them
  (Developer Mode, or an administrator): elsewhere the entry's error is asked about (retry, skip, abort).
- A compressed tar is read as a stream: listing it decodes it through, and each `extract` of it reads it again from
  its start (a zip's entries are read where they are).
- The observer is called on the operation's own thread, and nothing is asynchronous: a program runs the operation on a
  worker thread.
- In Kotlin's syntax the archive's enums (`Format`, `Answer`, `ErrorAnswer`) have their text in a string template
  (`"$format"`) only, not in a list's (`formats.joinToString()`): kompoz-archive is built below the runtime, which
  gives the other libraries' enums their Kotlin text.
- A zip entry with only an MS-DOS time (Python's `zipfile`, most Windows zips) carries no zone: it is read in the
  reading machine's local time, so a zip made in another zone reads shifted by the zones' difference (as `unzip`,
  7-Zip and Windows' Explorer read it), and of the hour clocks repeat when they go back the earlier instant is
  taken. On the web, where the platform has no zone here, it is read as UTC. The kompoz tool's reproducible
  package zips (`write::zip`) keep their UTC calendar time in the MS-DOS fields (the same bytes on every host) and
  the instant in `UT`, so a reader without `UT` shows UTC there.
- Zip64 is read from bsdtar's and Python's archives and written where it is needed; an archive past 4 GiB wasn't made
  or read by the tests (their sizes stay small). Info-ZIP's `zip` wasn't on the machine the tests were made on; its
  way is bsdtar's and 7-Zip's, which are.

## The spectrum of the sound playing

- mpv's client API gives no samples: an `MpvPlayer` has no spectrum (its `lavfi` filters could measure, but not the
  same numbers on the same clock).
- On the web the element's sound is analysed through its WebAudio graph, made the first time a spectrum asks (the
  sound plays through it from then on, as with the audio effects): a media of another origin served without CORS has
  none. The analyser has no timestamps: it holds what the graph renders now, ahead of what is heard by the context's
  output latency (some tens of ms; more over Bluetooth).
- AVFoundation applies an audio mix to files, not to HLS streams: an HLS stream on macOS has no spectrum. Its taps go
  in the first time a spectrum observes the player (the item's audio mix set while it plays).
- A media whose sound Media Foundation can't route through KompozR's effect, or Android's audio offload and
  passthrough (compressed audio sent to the output as it is), has no spectrum, as it has no audio effects.
- At another speed the engines that stretch the sound after their tap (KompozR's own, MediaCodec, ExoPlayer, Media
  Foundation) analyse the media's sound at its own pitch; GStreamer's and AVFoundation's taps are after the
  stretching (what is heard). The clocked test engine plays no sound.
- `beat` is an onset (spectral flux above the last second's mean and spread), not a tempo: no BPM, no beat grid.
- Checked here on KompozR's own engine (headless, its clock and a test device's latency) and GStreamer; Media
  Foundation's and AVFoundation's taps run on CI only; MediaCodec's and ExoPlayer's (its sink's clock) compile and
  pass clippy but haven't run on a device yet.

## File dialogs

- Windows (`IFileDialog`) and macOS (`NSOpenPanel`/`NSSavePanel`) dialogs have run on CI only.
- Android's Storage Access Framework pickers have run on the emulator only.
- The web pickers have not been opened in a real browser.

## The authentication prompt and secure windows

- The prompt has been tried by hand on one Android phone (a fingerprint, Xiaomi 14 Ultra) only: Windows Hello's and
  macOS's are built and their answers unit-tested, polkit's is tested against a polkit of the test's own.
- It isn't available on the web: WebAuthn proves a user to a server that registered them, it has no prompt for an app
  alone. Headless it isn't either.
- Windows Hello and polkit can't ask for a biometric alone or the PIN or password alone, macOS not for the password
  alone: `availability` says `NotAvailable` for those.
- On Linux the prompt needs the app's polkit action installed (`[package.metadata.kompoz] authentication`) and a polkit
  agent, which desktops run. An AppImage and a Flatpak can't install one, so they have no prompt. Its text is the
  action's, not the request's, and whether a fingerprint is taken is the system's PAM configuration's.
- On Android the library's module declares `android.permission.USE_BIOMETRIC`, merged into the app's manifest; an
  app that takes it out of its merged manifest gets `MissingPermission` from `availability` and `authenticate`.
- Android 10 without an enrolled biometric shows the system's credential screen, with the title and the texts alone.
  Windows may leave a cancelled Hello prompt up until the user closes it.
- `Modifier.secureWindow()` has no effect on Linux and the web: neither Wayland, X11 nor browsers let a window leave
  itself out of captures. Before Windows 10 2004 the window is captured black. On macOS, capture tools built on
  ScreenCaptureKit may still see the window (macOS 15 and later). What the system draws in windows of its own (file
  dialogs, an Android WebView's drop-down lists) isn't covered.
- On Android 10 and 11 the window's surface is made again as it becomes secure and as it no longer is, which may show
  for a frame.

## DataStore

- Tested here on Linux (files in a temporary folder, the preferences codec against bytes androidx DataStore 1.2.1
  wrote, a composition collecting the data); Windows', macOS' and the web's folders are compiled for and clippy-checked
  here, run on CI; Android's folder and a file androidx DataStore wrote are checked on CI's emulator
  (`cargo xtask android datastore-check`).
- One process: DataStore's `MultiProcessDataStoreFactory` (a lock file and a version shared between processes) isn't
  ported; a store doesn't see another process's writes to its file, and two processes writing one file lose each
  other's changes. A desktop app makes itself a single instance (`App::single_instance`).
- No `scope` parameter: a store lives as long as its handles (Rust's ownership); the last one dropped, its file is
  free for another store. `preferencesDataStore` and `dataStore` keep theirs for the program's life.
- `Preferences.get` of a key whose value is of another type gives null (Kotlin's unchecked cast throws as the value is
  used).
- Migrations are blocking calls on the worker (`shouldMigrate`, `migrate`, `cleanUp` don't suspend);
  `SharedPreferencesMigration` isn't there (KompozR apps have no SharedPreferences).
- The web: a store is the page's `localStorage` value (base64), its writes synchronous on the UI thread (the web has no
  workers for it); a few megabytes for the whole origin; a sandboxed frame without storage fails with `IOException`.
- A crash during a write leaves the old file (the rename is atomic); the directory's sync after the rename is done on
  Linux, macOS and Android (Windows has no directory sync: `MoveFileEx`'s rename is what it gives).

## The secret store

- Tested here against a Secret Service of the test's own (prompts completed, dismissed, cancelled) and the desktop's
  GNOME Keyring; the keychain's and the Credential Manager's backends run their tests on CI; Android's Keystore files
  have been tried on the emulator and by hand on one phone at most.
- Not available on the web (`Unavailable`): a page has no store its own scripts can't read. IndexedDB with a
  non-extractable WebCrypto key was left out: any script of the origin can still use that key, so it would only look
  safer.
- Linux: the secrets cross the session bus in the Secret Service's `plain` session (libsecret's encrypted session needs
  Diffie-Hellman and AES, crypto KompozR doesn't carry); the bus is the user's own. The prompt belongs to no window of
  the app's. The Secret portal (`org.freedesktop.portal.Secret`) isn't used: a Flatpak needs
  `--talk-name=org.freedesktop.secrets`, else it gets `Unavailable` (stage 20: `kompoz package linux`'s Flatpak asks
  for it where the app has the `secrets` library; a Flatpak made another way must ask itself). A collection made for
  want of a default one is labelled "Login".
- macOS: the items are the login keychain's (the data protection keychain needs a signed program with an entitlement).
  Their access list is the program that made them, so another build (signed otherwise, or not at all) is asked about
  by the system; a denied prompt answers `UserCanceled`.
- Windows: at most 2560 bytes a secret (`TooLarge`); the credentials are kept on this computer only
  (`CRED_PERSIST_LOCAL_MACHINE`) and any program of the user's can read them.
- Android: the secrets are files of `noBackupFilesDir`, out of backups on purpose (the Keystore's key isn't backed up).
  A file the key no longer opens answers `Platform`. The key doesn't ask for the user's authentication and isn't
  requested in StrongBox.
- A service may not have a `/` (Windows' credentials are named `service/key`). Kotlin reads a failure's text
  (`exceptionOrNull()`), not its `SecretStoreError` value.
- Headless (tests) there is no system store: a test sets a `MemorySecretBackend`.

## Haptics

Felt on one Android phone only (Xiaomi 14 Ultra, whose motor plays waveforms, not primitives): elsewhere the
patterns' translation to each platform's form is tested, how they feel is not.

- Only Android 16 hardware with envelope effects has a control for a vibration's sharpness; elsewhere sharpness
  changes taps alone (which primitive, how long a pulse). There too it isn't followed by a loop that vibrates without
  a rest, nor by a vibration after its player was changed while playing.
- Android: the library's module declares `android.permission.VIBRATE`, merged into the app's manifest; an app that
  takes it out of its merged manifest plays nothing (the log and `capabilities().isPermissionMissing` say so).
- Android plays it as touch feedback: nothing is felt with that setting off or in battery saver, and `start()` can't
  always tell. A changed intensity starts the rest of the pattern anew, at most every 50 ms.
- A vibrator without amplitude control, and the web, only switch on and off: an intensity is the share of the time the
  motor is on.
- On the web the Vibration API is Chromium's on Android; Safari and Firefox have none. A tablet without a motor can't be
  told from a phone.
- macOS performs the ready-made effects alone, at the trackpad's own strength, while a finger rests on a Force Touch
  trackpad; whether there is one can't be asked.
- Linux: through feedbackd (phones with Phosh or Plasma Mobile), never run against a real one; nothing on a desktop.
- Windows: not available. Its `VibrationDevice` is for phones; PCs' haptic touchpads are not reached through it.

## The sound output (AudioTrack)

Heard through PulseAudio's null sink and each CI runner's output (the Windows and macOS runners may have none: the test
says so and skips), and on real devices on 2026-12-25: a phone (the device test, and a tone heard clean through
AAudio), a Linux laptop's speaker (a tone heard clean through PipeWire's pulse server) and a Windows 11 PC (the same
tone through WASAPI). (stage 20) On an Android emulator, by CI's emulator job (`cargo xtask android audio-check`):
the device test on AAudio (its callback pulling the frames at the device's pace), the emulator's sound card
captured to a WAV file on the host and the test's 440 Hz tone found in it — checked locally on an API 36 emulator;
CI's (API 34) runs it with the emulator job.

- Only `MODE_STREAM`: `MODE_STATIC` (a whole sound loaded once), `ByteBuffer` writes, markers, periodic positions,
  loop points and `setPlaybackRate` are not there. Encodings other than linear PCM (AC-3, Opus, …) are refused.
- More than two channels are mixed into two; macOS always opens two (mono plays on both).
- Linux needs PulseAudio's library (`libpulse.so.0`; PipeWire's pulse server is enough): without it `build()` fails
  with `NoOutput`. `KOMPOZ_AUDIO_SINK` names a sink other than the default.
- The stream's name and role reach PulseAudio, PipeWire and Windows' session; macOS shows neither, Android and the web
  have no name. AAudio gets the usage and content type; Windows maps them to its few stream categories.
- `getPlaybackHeadPosition` counts the frames handed to the output, `getTimestamp` subtracts the output's latency as
  the platform reports it: how near that is to what is heard depends on the device.
- On the web `WRITE_BLOCKING` can't wait (the page has one thread): it takes what fits, as `WRITE_NON_BLOCKING`. The
  browser may start an `AudioContext` only after the user touched the page.
- A volume (`setVolume`) is applied to the samples; the system's stream volume is the user's.
- (stage 21) Output devices: tested on a private PipeWire (null sinks, the test's own server: listed, a sink added,
  removed and made the default heard, a track moved to a chosen sink, the graph switched to a 96 kHz stream's rate),
  Windows' listing under Wine (its endpoints over the same private server), and with `FakeAudioDevices`; macOS's,
  Android's and the web's device code is compiled, not yet run on a real device, and no hi-res or bit-perfect output
  has been heard on a real USB DAC yet.
- Where each feature is (`AudioManager.supports`): the list, a device chosen and the changes everywhere a sound
  server or browser has them (Linux needs libpulse and a server; the web needs `mediaDevices`); the device's rate
  following the stream's on PipeWire (within `default.clock.allowed-rates`), Windows (exclusive mode), macOS (the
  nominal rate) and Android 14 (mixer attributes); bit-perfect only on Windows (exclusive mode), macOS (hog mode and
  an integer physical format) and Android 14 to a device that lists a bit-perfect mixer attribute (USB). PulseAudio
  and PipeWire's pulse server always mix in floats: no exclusive or bit-perfect stream on Linux (PipeWire's own
  exclusive nodes aren't reached through libpulse).
- Bit-perfect means the stream's own samples at volume 1 with no effects: a 16 or 24-bit file's samples are exact
  through KompozR's float render; 32-bit integer files lose their lowest 8 bits. A track's volume, a player's
  equalizer, loudness or speed other than 1 change the samples.
- Windows: an exclusive stream holds the endpoint (another app's sound waits, or the stream falls back to shared where
  another app holds it); Media Foundation's player can't choose a device (`isAudioDeviceRouted` false: its sound
  stays on the default; KompozR's own engine, playing what Media Foundation doesn't, can).
- macOS: a nominal rate set changes the device for every app while the track plays (given back as it closes); hog
  mode keeps other apps' sound off the device meanwhile.
- Android: the default is the media route (`getAudioDevicesForAttributes`, Android 13; before it Android's routing
  order is guessed: Bluetooth, USB, wired, HDMI, the speaker); mixer attributes need Android 14 (`supports` false
  before), and a rate left to the stream is set as each track opens. The app's Gradle project includes
  `:kompoz-audio` (what `cargo xtask new --android` writes).
- Web: `setSinkId` on an AudioContext is Chromium's (Chrome, Edge 110 and later), on a media element Chromium's and
  Firefox's (116 and later); Safari has neither (the sound stays on the default). Device names are empty until the
  page may see them (a microphone's permission, or `selectAudioOutput`, Firefox's picker: `OutputPicker`). The kind of
  device is guessed from its name. No hi-res, exclusive or bit-perfect output.
- The device types are Android's; a desktop names fewer kinds (a USB headset is `TYPE_USB_DEVICE` where the system
  doesn't say it has a microphone, a DisplayPort output is `TYPE_HDMI`). Input devices aren't listed (`GET_DEVICES_INPUTS`
  gives none).

## QR codes and the camera

The encoder and the decoder are tested against ISO 18004's example, every version and level, and pictures drawn
(turned, under perspective, mirrored, light on dark, with a logo over the middle); the camera layer and `QrScanner`'s
permission flow on a camera of the tests'. No platform's camera code was run against a real camera before this release
(the Android phone is the first).

- The decoder reads QR codes, not Micro QR or rMQR codes; structured append's parts are read each alone, and FNC1's
  GS1 data as plain text. Kanji segments are given as bytes (Shift JIS), not decoded.
- A code needs about 3 px a module in the frame (the least tested; a version 10 code: some 200 px wide); blur and
  glare are read as far as the local thresholds allow, without the deblurring that ML Kit does.
- `QrScanner` reads one frame at a time off the UI thread: frames that come meanwhile are shown, not read. It reports
  the first code a frame has (`decodeQrCodes` gives them all).
- The cameras: one at a time per app; no torch, zoom, focus or exposure controls; the frames' size is the nearest the
  camera has to 1280 × 720.
- Android: the library's module declares `android.permission.CAMERA`, merged into the app's manifest (asked at run
  time before a camera starts); the permission's rationale is the scanner's own text, after a first no (Android's
  `shouldShowRequestPermissionRationale`).
- macOS: an app bundle without `NSCameraUsageDescription` in its Info.plist gets no camera (asking would end it); a
  program run from a terminal is the terminal's to allow.
- Linux: V4L2's devices that give YUYV or Motion JPEG (every UVC webcam); the PipeWire camera portal isn't used, so a
  Flatpak needs `--device=all` (stage 20: `kompoz package linux`'s Flatpak asks for it where the app has the `camera`
  library: every device, not the camera alone). Permission is the device file's: there is no prompt, and `DeniedPermanently` means the
  user isn't in the `video` group (or the seat's ACL).
- Windows: Media Foundation's sources; the privacy setting refused reads as `DeniedPermanently`, its page opened by
  the scanner's button.
- The web and headless runs: no camera (`LocalCamera.current.isAvailable()` is false; the scanner says so).

## Following the clipboard and a single instance

- Clipboard changes reach every platform's way of telling, but not every platform tells:
  - Wayland compositors without ext-data-control or wlr-data-control (GNOME's Mutter) tell only the focused client:
    `watchSupport()` is `WhileFocused`, and a change made while the app has no keyboard focus shows as one change once
    it gets the focus back (or none, if the text is what it was).
  - X11 follows CLIPBOARD alone, not PRIMARY: KompozR has no API for the primary selection.
  - macOS has no notification: the pasteboard's change count is read every half second while someone listens.
  - Android 10 and later tell only the app in the foreground (or the input method): `watchSupport()` is
    `WhileFocused`, and a clip copied in another app meanwhile shows as one change as the app's window gets the focus
    back (found by the clip's description's time stamp, Android 8 and later, without reading the clip; none if it
    was emptied meanwhile).
  - The web has no event, and reading the clipboard without a gesture asks the user: `Unsupported`.
- (stage 21) Files cut (`withCut(true)`): Linux writes and reads GNOME's and KDE's marks, Windows the Explorer's
  `Preferred DropEffect`; macOS and Android have no system mark, so cut files leave the app as copied ones (the app
  moving them is the app's own doing). The marks were checked in the tests (the entries offered and read back);
  Windows' wasn't tried with the Explorer yet.
- Clipboard changes run on X11, Wayland (with and without data-control) and headless in the tests; Windows' and macOS's
  are built for CI but not tried on a desktop yet, Android's not yet on a phone.
- `watchSupport()` is read as the content composes: it doesn't follow the platform's callbacks changing afterwards.
- A single instance's later launch is heard on Linux (the session bus, else an abstract socket) in the tests; Windows'
  named pipe and macOS's socket, reopen and opened URLs are built for CI only, Android's new intents not yet on a phone.
- On macOS an app opened again (its Dock icon, the Finder) or with URLs is always told as a later launch, whether or not
  it asked for a single instance: the system keeps one instance of a bundle. A program run from a terminal more than
  once isn't a bundle opened again: it is a single instance only if it asks.
- On Windows the mutex and pipe are the session's: another user, or the same user in another session, runs an instance
  of their own. The later launch can't tell whether the first one handled it: it ends once the pipe took its command
  line.
- On X11 the later launch's startup id is set on the window and its `_TIME` is the request's; window managers that
  ignore `_NET_ACTIVE_WINDOW` from applications won't raise it.
- Not on the web (each tab is its own app). Headless each run is its own unless `KOMPOZ_HEADLESS_SINGLE_INSTANCE`
  names a group: the headless runs of that group then find each other (their claim is `<app id>.headless.<group>`,
  on each system's own way), never the app running on the display nor another group's runs. The app's renderer
  starts even with no window, so the handover's test needs a GPU device: CI runs it on Windows and macOS; Linux's
  test job has none (skipped there), and it ran on a Linux desktop.

## Notifications and long jobs

- None of it has been tried by hand yet on a real Android phone, Windows PC or Mac: Android's is checked in an
  emulator, Windows' compiles under the GNU target, macOS's under its cross target; Linux's against KDE Plasma 6 and a
  fake server in the tests.
- Linux: only dunst and SwayNC are known to draw the `value` hint as a progress bar; elsewhere (KDE Plasma, GNOME,
  mako) the percent is written under the text. KDE's job progress (its JobView) isn't used. A server without actions
  (`notify-osd`, some minimal ones) shows no buttons. In Flatpak the portal's notifications can't be updated without
  alerting on every desktop, and have no progress. The app's icon is found under its id in an icon theme directory of
  `XDG_DATA_HOME` and `XDG_DATA_DIRS` (else beside the program of a package not installed) as the notifications start;
  installed while the app runs, it is seen from its next start. A server that ignores `desktop-entry` and
  `image-data` (some minimal ones) shows the app's name and its type's icon only. A notification's own picture
  (`largeIcon`) crosses the bus uncompressed, at most 256 pixels each way.
- Windows: a toast clicked after the app has quit doesn't start it again (that needs a COM activator registered for
  the app); while it runs, buttons and clicks reach it. An unpackaged app registers its AppUserModelID under the
  user's `Software\Classes\AppUserModelId` as it first notifies (as the Windows App SDK does); it is left there.
  A change of a toast's buttons shows it anew (without a popup) rather than in place. An unpackaged app's icon there
  (its `IconUri`) is the app's icon (its own, else its window's, else its tray icon's), a PNG in its cache folder:
  an app with none of them has Windows' own. Its
  notifications' own pictures (`appLogoOverride`) are PNG files in the same folder, one for each picture, left there.
- macOS: no progress bar (the Notification Center has none): the percent is written under the text. A program run
  outside an app bundle shows notifications through `osascript` (as Script Editor's): no buttons, no click back, no
  update, no removal, no picture of its own (`largeIcon`), and Script Editor's icon. A button's click doesn't bring the
  app to the front.
- Android: the framework's `Notification.Builder` (no AndroidX); grouping, big pictures, inline replies, people and
  messaging styles aren't offered. A `DataSync` job has Android 15's six hours a day; `ShortService` about three
  minutes; then the jobs are cancelled. The app's process killed ends its jobs (they are threads of the process,
  not WorkManager's work: nothing is resumed). The small icon is the app's `dev.kompozr.notification_icon` meta-data,
  else a bell: the launcher icon isn't taken (the status bar draws only its alpha, so a full-color icon would be a
  white square).
- Web: no buttons (a page's notifications have none; only a service worker's), no progress bar (the percent in the
  text, each update the notification shown again silently under its tag, at most once a second), no channels; none on
  Chrome for Android (it shows only a service worker's). Chrome and Edge on Windows put an update in the notification
  center without popping it up: the toast keeps its first state, the notification center shows the progress (no
  progress in pop-ups on the web, by design). A long job of `startForegroundJob` runs on the page's thread: `sleep` returns at once there
  and the work runs to its end in one turn, so its notification shows only where it ended (popped up once, taken
  away four seconds later), not its progress. A job whose progress is to be seen is `launchForegroundJob`'s (a
  coroutine: its delays are real timers). A hidden page draws no frames; a worker's timer wakes its coroutines on
  time. What the page hands the Notification API and a hidden page's turns are checked headlessly (`cargo xtask web
  notifications-check`); what Edge on Windows then shows (the notification center's progress going on,
  the toast's first state) was checked by hand, not here. The app's icon is the page's `<link rel="icon">`; a browser
  that shows only the site's own icon (Safari) ignores it and a notification's own picture.
- Headless and in tests: notifications written down, not shown (a `RecordingNotifications` each time a headless
  platform starts, allowed); a test gives its own to read them (`set_notifications_backend`).

## Scrolling with a mouse

- `DesktopScrollType` reaches the one-axis scrollables (`Modifier.scrollable` and all built on it: the lazy lists and
  grids, `horizontalScroll`/`verticalScroll`, the pagers, the carousels). `Modifier.scrollable2D` takes the wheel
  only, as in Compose for desktop; a mouse drags it through `Modifier.draggable2D` or `pointerInput` of its own.
- A vertical wheel's turn scrolls a horizontal scrollable only where no vertical scrollable under the pointer (around
  it or inside it: a pager's pages) can scroll: in a vertical page that scrolls, rows take Shift and the wheel, a
  horizontal wheel, a trackpad or a drag.
- A wheel's turn no scrollable can take goes to the nested scroll chain at once, not smoothly (Compose's wheel goes
  only to a scrollable that can scroll that way): an app bar that scrolled away comes back by a notch's jump over a
  page that fits without it.
- A draggable around a scrollable a mouse drags (a drawer, a sheet, a swipe to dismiss, a pager) waits, while the
  scrollable waits for its touch slop and can scroll the way the mouse goes, until the mouse has moved as far along
  its own axis; only then does its far smaller mouse slop count. Where the scrollable can't scroll that way (a row
  at its start dragged towards it) the draggable takes the drag at its first pixel, as Compose's.
- A text field's own scrolling (a single-line field sideways) takes the wheel only, as Compose's: its mouse drags
  select text.
- On Linux and Windows, Shift and the wheel turn a vertical turn sideways (a turn down goes right) when the mouse's
  turn has no horizontal part; macOS and the browsers turn it themselves.

## Run-time permissions and storage volumes

- None of it has been tried by hand yet on a real phone, Windows PC or Mac: Android's runs in the emulator, Windows'
  compiles under the GNU target, macOS's under its cross target; Linux's is read from this machine's mount table.
- `MANAGE_EXTERNAL_STORAGE` (all files access) is allowed on Google Play only to apps whose core use needs it (file
  managers, backup and restore, antivirus, document managers…), declared in the Play Console; other apps are
  rejected. The showcase declares it to show the API.
- Android: a permission's "denied for good" is KompozR's reading of what the system says (no rationale after a
  request that was answered no); a permission the user resets in the settings reads as not asked only once the app
  is resumed. Android 10 has no all-files page: `requestAllFilesAccess` asks the storage permissions there.
- Desktops and the web: only the camera's and the notifications' permissions are the platform's (asked through the
  camera and the notification manager: macOS's AVFoundation and UNUserNotificationCenter, the web's
  `getUserMedia` and Notification API; `Unavailable` where there is no camera or no notification server); every other
  permission (the microphone, the location, contacts…) reads granted, the system asking, where it does, as it is
  used. macOS's Full Disk Access is read by trying to open the TCC database (a sandboxed app is told no).
  `openAppSettings` opens the camera's privacy settings where the platform has such a page, else nothing.
- Storage volumes: Linux lists the mounts by GIO's rules for which a user sees, and through UDisks2 the drives and
  encrypted volumes it knows that aren't mounted; without UDisks2 (a container, a minimal system) only the mounts,
  and nothing is mounted, unmounted, ejected or unlocked. A network share isn't unmounted on Linux (UDisks2 mounts
  block devices only). A busy volume's processes are those of the user `/proc` lets the app read (another user's
  aren't named). Windows lists the drives with letters (volumes mounted in a folder aren't); a network drive's sizes
  are the share's; it mounts every volume itself (no mount, no BitLocker unlock), unmounts and ejects removable
  drives only (a USB hard disk's unmounted volume is mounted again as it is next used), and names no process that
  keeps a drive busy but the program its eject's veto names (its pid not told). macOS: the hidden volumes are left
  out; an encrypted APFS volume isn't unlocked; the disks that aren't mounted are listed from DiskArbitration but
  their coming and going is told only as NSWorkspace tells mounts. The web has no volumes (`isAvailable` is false);
  Android mounts its own (no action is supported there). The Windows and macOS actions are compiled for their
  targets here but not yet tried on a real PC or Mac.
- Desktop popups and dialogs are layers of their window (not windows of their own): their `LocalWindowInfo` is the
  window's.

## Broadcast receivers

- Only receivers registered at run time (`registerReceiver`, `ContextCompat.registerReceiver`) while the app runs:
  no receiver declared in the manifest, no broadcast that starts the app, and no `goAsync()` (an answer is the one
  `onReceive` leaves as it returns). Sending broadcasts (`sendBroadcast`, `sendOrderedBroadcast`) isn't there.
- `onReceive` runs on the UI thread: a `Handler` given to `registerReceiver` must be the main looper's
  (`Handler(Looper.getMainLooper())`, the only `Looper` there is); a receiver registered off the UI thread isn't.
- A result's and an intent's extras are KompozR's `Bundle` (the saved state's values): a whole number crosses as an
  `Int` when it fits and a `Long` when not, a float as a `Double` (a `Float` Android gives comes as its decimal
  value), a `Char` as a `String`; a list of mixed types and a `Parcelable` other than a `Bundle` (a `Uri` comes as
  its text) aren't carried. An intent's `data` is its text (`dataString`); (stage 21) its type and component are
  read too (kompoz-intent's `Intent`), its clip data and selector aren't.
- Desktops and the web have no broadcasts: registering does nothing and no receiver is called. Tried on Android only
  in the emulator (CI's broadcast check: an ordered broadcast from `am broadcast`, its priorities, permissions and
  result extras, the receiver gone once the app pauses); not yet with Konrul on a real phone.

## HTTP (the core HTTP layer)

- (stage 20) Every platform's requests go through its own client — libcurl (Linux), WinHTTP (Windows),
  `NSURLSession` (macOS), Cronet's `HttpEngine` (Android 14, or an older Android whose system extensions are of S's
  7th version on) or `HttpURLConnection` (the other Androids) — with KompozR's own rules on top: redirects are
  followed by them on every client (at most 20; HTTPS only unless the request allows plain HTTP, redirects included;
  `Authorization`, `Proxy-Authorization` and `Cookie` dropped where the origin changes; a 303, and a POST's 301 or
  302, followed with a GET). The image loader and the media modules allow plain HTTP (an image's or a media's URL is
  the app's, as Coil and Media3 take it); on Android plain HTTP also needs the app's cleartext permission, without it
  the request fails as insecure.
- No client keeps cookies (cookies are kompoz-http's). On Android `HttpURLConnection` would use a cookie handler the
  app set for the whole process (`CookieHandler.setDefault`): that is the app's choice and then applies.
- A body is decoded (gzip and deflate; Brotli too on `HttpEngine`) where the request didn't ask for an encoding
  itself; its length is then unknown. `NSURLSession` and `HttpEngine` decode what they know whatever the request asked
  for. WinHTTP decodes from Windows 8.1 and speaks HTTP/2 from Windows 10 1607.
- `HttpURLConnection` has no PATCH and no method of the app's own (`PROPFIND`…): such a request fails before anything
  is sent (`platformHttpFeatures()` tells which client there is); nor HTTP/2.
- `HttpEngine` has no timeouts of a request: KompozR keeps them (no answer within the connect timeout, nothing within
  the socket timeout); its upload progress counts the bytes handed to it.
- macOS: a response's headers are `NSURLSession`'s dictionary (a header repeated comes once, its values joined with
  commas; `Set-Cookie`'s are split back into their cookies), its version is told as HTTP/1.1 whatever was spoken,
  and the connect timeout is measured as no answer and no upload progress in that time (the session has no timeout of
  the connection alone). The status line's reason
  isn't given (the code's standard one stands, as in Ktor's Darwin engine); a server that answers nothing within the
  socket timeout fails with it, connected or not. Where a server doesn't say a body's type for sure (no
  `Content-Type`, or one the system sniffs), `NSURLSession` holds the head and the first 512 bytes back to sniff it,
  as a browser does: a slow stream's first bytes come late. The session tells how much of a body it sent only now
  and then: the upload progress ends at the whole body when the answer's head comes (where all of it was handed over
  and the status is under 400; a refusal's progress is the session's own count).
- A body streamed from the app can't be sent again: a 307 or 308 redirect of such a request fails.
- Tried on Linux (libcurl) and under Wine (WinHTTP); Windows on CI; macOS compiled only (CI runs its tests); Android's
  two clients not yet on a phone.

## WebSockets (the core's `ws_connect`)

- (stage 20) Every platform's WebSocket is its own client's: libcurl's WebSocket API where the system's libcurl has it
  (7.86 on, built with it), else KompozR's own framing over libcurl's raw connection (its proxy's tunnel and TLS);
  WinHTTP's WebSocket (Windows); `NSURLSessionWebSocketTask` (macOS); on Android KompozR's own framing over the
  system's `SSLSocket` (the proxy `ProxySelector` gives: an HTTP proxy's `CONNECT` tunnel, or SOCKS; the app's network
  security config's trust; a `ws://` only where that config permits cleartext).
- `wss://` only unless the request allows `ws://`. No redirect is followed. No extension is offered (no
  `permessage-deflate`), but on macOS `NSURLSessionWebSocketTask` offers its own, which it runs itself where the
  server takes it; a subprotocol the server chose must be one the request offered.
- A message is received whole (its fragments joined; none bigger than the request's limit) and sent whole, as one
  frame.
- Pings: with a ping interval KompozR sends them and fails the connection when a pong doesn't come within the pong
  timeout (15 s unless set). WinHTTP sends its own keep-alive pings at that interval (at least 15 s) and has no pong
  timeout.
- Windows: WinHTTP checks the server's frames itself (a text's UTF-8 among them); a server breaking them fails the
  connection with `WsError::Protocol`, its close frame a protocol error's (1002) where one still goes.
- macOS: the 101's headers are `NSURLSession`'s dictionary (as an HTTP response's); a server breaking the protocol is
  told as the connection lost (the session doesn't say what it broke). The app's close ends the connection as its close
  frame goes (`cancelWithCloseCode:reason:` ends the task), not once the server's answer has come.
- Wine's WinHTTP (not Windows'): a ping among a message's fragments, or a ping with a payload, fails the connection,
  its pongs are empty, and the upgrade's answer is waited for on the calling thread (no cancel meanwhile; its timeout
  the socket's own); the tests run around these under Wine.
- Tried on Linux (libcurl's WebSocket API and the raw connection) and under Wine (WinHTTP); Windows on CI; macOS
  compiled only (CI runs its tests); Android compiled only, not yet on a phone.

## HTTP client (kompoz-http)

- (stage 20) Ktor's client API: its requests go through the core HTTP layer (above) natively and `fetch` on the web,
  so that layer's limits are its own (on Android without `HttpEngine`, no PATCH and no method of the app's own: Ktor's
  `UnsupportedOperationException`). HTTPS only unless the client sets `allowInsecureHttp` (Ktor has no such switch:
  its engines allow http).
- No engine of Ktor's (CIO, OkHttp, Darwin, Java): the platform's, the web's and `MockEngine`; an app's own engine
  implements `HttpClientEngine`. No HTTP/2 server push, no `HttpCache`, no `Resources` (typed URLs), no
  `BodyProgress` other than `onDownload`/`onUpload`.
- The web: an upload is the whole body at once (`fetch` streams no uploads in every browser): `onUpload` is told once,
  at the end. CORS and the cookies are the browser's: `HttpCookies` can't read an answer's `Set-Cookie` (the browser
  hides it) and sends only what its storage has where the browser lets a script set the header; a request carries the
  browser's own cookies by `credentials` (`same-origin` unless the client says `include`).
- Cookies (RFC 6265) have no public suffix list, as Ktor's storages haven't: a `Domain` of one label (`com`) is
  refused unless it is the request's host, but a registry's suffix of more labels (`co.uk`) isn't known as one. A
  cookie's `SameSite` is kept and not enforced (a client makes no cross-site requests). `PersistentCookiesStorage`
  needs the umbrella's `datastore` (kompoz-http's feature `persistent-cookies`); session cookies stay in memory.
- WebSockets on the web: no request headers but the subprotocols (the browser's `WebSocket` takes none), its own
  pings (unseen, `pingIntervalMillis` not used), close codes 1000 and 3000–4999 only, and no backpressure (the
  browser buffers what is sent). No client offers `permessage-deflate` but macOS's (the core's limit).
- Server-sent events: of `HttpTimeout`, only the connect timeout applies to the stream (a request or socket timeout
  would end a quiet stream); `maxReconnectionAttempts` counts reconnections in a row, the count starting again at each
  event received.
- Tried against `MockEngine`, and on Linux the platform's engine against a server of the tests' own on 127.0.0.1
  (libcurl's WebSocket API and its raw connection too); the other platforms' engines are the core layer's (above),
  their tests CI's; the web's engine and Android's not yet in a browser or on a phone.

## App updates (kompoz-updater)

- (stage 20) An app updates itself from its GitHub releases only (no other host, no GitHub token: 60 checks an hour
  for an address, a 304 to the last ETag not counted). It checks while it runs, never in the background; a store's
  copy (Google Play, F-Droid, an MSIX) is its store's: a store flavor is built without the `updater` feature (Google
  Play restricts `REQUEST_INSTALL_PACKAGES`, F-Droid forbids self-updates).
- A whole file is downloaded each time: no zsync delta for the AppImage yet (its `.zsync` is in the release for
  AppImageUpdate and the like), no download resumed after a cancel. A version trusts only the key it was built with:
  a new key ships in a release signed by the old one.
- The release must have the file for the install's kind and architecture by the packager's names: KompozR's own
  release workflow attaches no `.pkg.tar.zst` (no makepkg on its runner), so a pacman copy of such a release gets the
  release page.
- Linux: deb, rpm, pacman and a tar under a prefix the user can't write go through pkexec (polkit's own generic
  prompt; no authentication agent: the release page). A Flatpak installed from a bundle (no remote) is handed to the
  software center: the card says so and the state stays there until the app quits. A Flatpak with a remote updates
  through the portal and restarts through `Spawn`.
- Windows: a file of the old version that the new one lacks stays in the folder; a folder that needs elevation asks
  UAC once for the swap. macOS: a translocated app (run from a downloaded disk image or quarantine) and one in a folder
  the user can't write get the release page; the new bundle must be signed as the running one is (the same team, or
  both ad hoc).
- Restarts are the app's (`restart()`): after a desktop install the running copy is the old one until then; a normal
  quit is fine too. The web has no updater (`isSupported` false, the card shows nothing).
- The card's texts are English and Turkish only (other languages fall back to English).
- Tried on Linux (the installs' command lines with stub `pkexec`/package managers, the AppImage and tar swaps, the
  Flatpak portal on a test bus); Windows' and macOS' installs' tests on CI; not yet by hand: an APK update on
  a phone, a real polkit prompt, UAC on a Windows PC, a Flatpak from a test remote, a signed release end to end.

## JSON

- kotlinx.serialization.json's element API, and its typed serialization for a Rust app's own types
  (`#[derive(Serializable)]`, `Json.encodeToString(value)`, `Json.decodeFromString<T>(text)`: the
  [typed JSON reference](reference/en/json-serialization.md)). Not there: `SerializersModule` (contextual
  serializers, open polymorphism: a sealed enum is the polymorphism, `#[default_deserializer]` its default),
  `JsonTransformingSerializer`, `JsonContentPolymorphicSerializer`, other formats than JSON, tuples. `Json { … }` has `prettyPrint`, `prettyPrintIndent`, `allowSpecialFloatingPointValues`,
  `encodeDefaults`, `explicitNulls`, `ignoreUnknownKeys`, `classDiscriminator`, `coerceInputValues`,
  `useAlternativeNames` and `decodeEnumsCaseInsensitive`; `isLenient`, `allowComments`, `allowTrailingComma`,
  `allowStructuredMapKeys`, `useArrayPolymorphism`, `classDiscriminatorMode` and the naming strategies (a type's
  `#[serial_names]` instead) aren't, nor `JsonUnquotedLiteral` and the streams' `decodeFromStream` /
  `encodeToStream`.
- The Kotlin syntax's `@Serializable` classes are the typed JSON's (guide part 14), but not one with: a property of
  its body with a backing field (kotlinx writes it; a `@Transient` one is fine), a base class with state (`sealed
  class Msg(val id: Int)`, an `init` block), type parameters (`Page<T>`), a property of its own serializer
  (`@Serializable(with = …)`) or `@Contextual`; nor an open or abstract class (open polymorphism needs a
  `SerializersModule`, which kompoz-json lacks: a module in `Json { serializersModule = … }`, its subclasses'
  serializers by serial name and Rust type, and a `Serializable` of a Kotlin interface's or open class's shared
  object that looks its class up there), nor a sealed class's case that is itself sealed. `X.serializer()` is
  savedstate's `Saver`: `Json.encodeToString(X.serializer(), x)` and `ListSerializer(…)` aren't the typed path (the
  reified `Json.encodeToString(x)` is). A default value is read without the constructor's other parameters (`val b:
  Int = a * 2` doesn't build).
- A Rust type's float is written as serde_json writes it (`1e+16`, `0.1`), a Kotlin-syntax class's
  (`#[kotlin_floats]`) and an element's made from a `Double` as Kotlin writes it (`1.0E16`); a list of floats encoded
  as it is (`Json.encodeToString(listOf(1e16))`) is serde_json's text. A `NaN` is refused (serde_json writes
  `null`).
- Reading is strict RFC 8259 always. A document may nest 512 arrays and objects deep; a deeper one is refused (a
  `SerializationException`), where kotlinx goes on until the stack runs out. A key twice in an object keeps its
  first place and its last value, as kotlinx's map does.
- `put(key, null)` with a bare `null` is ambiguous in Rust: write `JsonNull` (`put(key, JsonNull)`), or a typed
  null (`null as String?`).
- An error's message is kotlinx's form (`Unexpected JSON token at offset …: … at path: …`) with the line and
  column added; its wording isn't always kotlinx's word for word.

## Another app's content provider (ContentResolver)

- Only `ContentResolver.call` (by URI and by authority): a provider's `query`, `insert`, `update`, `delete`,
  `openInputStream` / `openOutputStream`, `getType`, observers (`registerContentObserver`) and
  `acquireContentProviderClient` aren't there (a `content://` URI's bytes are read by the image and asset loaders
  through Android's own). Declaring a content provider of the app's own isn't there either.
- What crosses in the call's `extras` and answer is KompozR's `Bundle`, as broadcasts carry it: a whole number as an
  `Int` or `Long`, a float as a `Double`; a list of mixed types isn't carried, a `Parcelable` other than a `Bundle`
  in an answer (a `Uri`, a `PendingIntent`, a file descriptor) comes as its text, and a `Binder` is left out.
- The call blocks the thread it is made on until the provider answers; KompozR doesn't move it off the UI thread for
  the app, nor time it out (Android's binder call doesn't either). An exception of the provider other than a
  `SecurityException` or `IllegalArgumentException` comes as its class's simple name and message (a Kotlin
  `catch (e: Exception)` takes it), not as its own class.
- Desktops and the web have no content providers: the call throws `UnsupportedOperationException`. A local API there
  is a Unix socket or a named pipe, reached with Rust's standard library; KompozR has no line-protocol client of its
  own for them, nor a Kotlin syntax for `java.net`'s sockets. Tried with the test's fake and the JVM unit test of
  the bytes that cross JNI; not yet with Konrul on a real phone.

## Smooth scaling

- Live resizing has been measured only on Linux: in a nested KWin (Wayland and its Xwayland, 230 resizes 16 ms apart)
  every frame came at the size the window was given (none stretched or cut), 12–14 ms after it was asked for (median).
  Windows and macOS compile (their cross targets) but haven't been dragged by hand yet; GNOME's Mutter and other X11
  window managers that don't honour `_NET_WM_SYNC_REQUEST` keep showing the old frame until the next one, as before.
- The window's least size is worked out from the screen shown: its width as the min intrinsic width with labels on one
  line, its height as the min intrinsic height, nothing in a scroller (vertical or sideways, lazy or not, nested or
  not) needing any of the axis it scrolls along — a screen that scrolls can be made as short as what is around it
  allows, its content scrolls (across that axis its content still needs what it needs: a wide row in a vertical
  scroller its width). A `NavigationSuiteScaffold` under it answers for its navigation's narrowest form (its content's
  need with the bar's room), whatever form it shows, so the least size is that form's. The height is the one needed at
  the window's current width (a narrower window can need more, which is given as the width shrinks: the window's least
  height follows its width as it is dragged). The least size is found for the screen shown: another screen of the app
  finds its own when it is shown, smaller as well as larger.
- The least size follows a change of the content once it has settled, whatever the window's size (a window grown to
  a screen's least size, by the window manager or by hand, can be made smaller again once another screen needs
  less): a node it asked asking to be measured again (an animation, a lazy list scrolling, another screen shown) has
  it worked out again 200 ms (of frame time) later, at most five times a second, never at every frame; a window made
  smaller has it at once. The content's intrinsics are asked then, each node once (its cost grows
  with the screen's node count; not yet measured in a release build).
- The content's intrinsics asked for the least size change nothing: what a layout writes as it measures for one (a
  tab row's positions, a slider's width) is discarded, in a snapshot never applied. A layout with other side effects
  in its measure (a coroutine launched, a cache of its own) must leave them to the real measure
  (`MeasureScope.isIntrinsic`), as Material 3's tab rows, sliders and text fields do. Where the content may wrap (the
  layout's least size, what a window smaller than it scrolls by), a default minimum size (`defaultMinSize`: a text
  field's 280 dp) counts for nothing, as it yields to its parent; the window's least width keeps it.
- The least size is Compose's intrinsics where they tell what a content needs, KompozR's own where they overstate
  it: a column asks its children's widths with all the height they want (a flow row's items wrap), a picture (a
  bitmap, Coil's images) needs no room of its own as it scales (an icon keeps its size), a text field none for its
  text (it scrolls it), a text's stretch longer than a word (more than 24 characters with no break opportunity in it:
  a file's name, a link) none (it breaks inside wherever it doesn't fit, as Compose's does, and a text holding one
  is no label kept whole), a Vico chart none (it fits its width), a button group its overflow indicator's, a chip text
  field its widest chip's, a required size (`requiredWidth`) its content's (it overflows a narrower parent, as in its
  layout), and an "at least" bound (`widthIn(min = …)`) nothing where words may wrap. A layout of an app's own that
  answers its intrinsics with more than it needs (one taking all of an unbounded width, a custom flow) makes the
  least size larger: a window under it is laid out at it and scrolls sideways. What really
  needs more than a narrow phone has (four segmented buttons with their check mark) does the same.
- What belongs to the window stays in it as the content scrolls sideways or down under it: a `Scaffold`'s bars,
  button and snackbar and a `NavigationSuiteScaffold`'s bar or rail and primary action are laid out at most as large
  as the window and placed in the part of it shown (`LocalShownArea`). Only layouts larger than the window move so,
  as if they started where the scrolled content does (a scaffold under a `SmoothScaling`, anywhere at its start); an
  app's own bars elsewhere scroll with the content.
- A floating window under its new least size is grown to it (Wayland, X11, Windows, macOS). Android has no least
  window size an app can set (a window there is the system's, split-screen and freeform included): the content
  scrolls when the window is smaller. The browser has none either: the canvas fills the page and the content scrolls.
- The navigation's change of form glides only in `NavigationSuiteScaffold` under a `SmoothScaling`; Material 3's
  `NavigationBar`, `NavigationRail` and the drawers switched by an app's own `if` change at once (wrap the change in
  `Modifier.smoothReflow()` for their content to glide). `smoothNavigationSuiteType` knows a navigation suite's own
  sizes (a 64 dp bar, a 96 dp collapsed and a 220 dp expanded rail); its labels may make an expanded rail wider.
- `smoothReflow` tells a layout's own move from the window's resizing by the container sizes of the last 50 ms: an
  instant resize followed within 50 ms by a toggle of the layout is taken as part of the resize and not animated.
- `AdaptiveRow` has no weights (`Modifier.weight`); its `Overflow.Menu` composes the hidden items again inside the
  menu, so state they keep themselves (not hoisted) starts anew there. The menu uses Material 3's `DropdownMenu`,
  `IconButton` and the `MoreVert` icon, with the "More options" text of `LocalStrings`.

## Desktop services: folders watched, the user's folders, files shown, full screen

- Folders watched: Linux and Android by inotify, Windows by `ReadDirectoryChangesW`, macOS by FSEvents; not on the
  web (`FolderWatchError.Unsupported`). inotify's watches are a user's limit (`fs.inotify.max_user_watches`): a
  recursive watch of a large tree past it tells `Overflowed` and watches what it could. A rename across the watched
  folder's edge is a removal or a creation. FSEvents always watches a whole tree (a watch that isn't recursive leaves
  the rest out) and joins what happened to a path between two batches: a file made and removed quickly may come as
  one event, or none. Over a network share Windows may tell nothing. The Windows and macOS watchers ran under wine
  and on CI only.
- The user's folders: Linux reads `user-dirs.dirs` itself (`xdg-user-dirs-update` writes it: names in the user's
  language); Android's are the shared storage's public folders, which an app reads with the storage permissions or
  the media store (none for the desktop, templates or public); macOS has no templates folder; the web has none.
- Show in folder: Linux asks the file manager over D-Bus (`org.freedesktop.FileManager1`; Dolphin, Nautilus, Nemo,
  Thunar, Caja, PCManFM-Qt have it), else opens the parent folder (`xdg-open`); Android and the web can't
  (`ShellError.Unsupported`). Explorer and Finder were not tried by hand.
- `openUriForResult` tells whether something opened the link: on Linux `xdg-open`'s answer (a portal's chooser is
  its own), on the web only whether the browser let the tab open (not whether the page loaded). Android opens a
  local file through KompozR's `KompozFileProvider` (a `content://` URI granted to the app that opens it).
- (stage 20) `openApp(packageName)` opens another app by its package name on Android alone; the desktops and the web
  answer `OpenAppResult.Unsupported` (their apps have no package names to start them by). On Android 11+ it finds
  only the packages the app names in `[package.metadata.kompoz.android.queries]` (`NotFound` otherwise), and
  Android's limits on starting activities from the background hold (call it while the app is in front). Checked on a
  phone by `cargo xtask android open-app-check`.
- Full screen from content: a desktop window and the web (the Fullscreen API: from a press, as the browser asks;
  a page leaves it by Esc itself); on Android the system bars hidden (swiped back in for a moment). The phone and
  Windows were not tried by hand. Headless a window full screen or maximized fills the headless screen
  (`KOMPOZ_HEADLESS_SCREEN`, 1920x1080 by default; it has no panels) and has its size back as it floats again; no
  key does it there by itself (F11 is the app's, as on a desktop: a script's `key F11` reaches the app's handling).

## Intents (kompoz-intent)

- (stage 21) Another app's activity is started and resolved on Android alone: the desktops and the web have no apps
  by intent, so `startActivity` answers `StartActivityResult.Unsupported`, `resolveActivity` `IntentResolution.None`
  and `queryIntentActivities` an empty list (`isStartActivityAvailable()` is false there).
- An activity is started for no result: `startActivityForResult` and the Activity Result API's contracts aren't
  there; neither are `Intent.createChooser` (the system's chooser comes by itself where several apps take an intent
  and none is the default), `ClipData`, a selector, an extra's `Parcelable` other than a `Bundle` (a `Uri` goes as
  its text), nor starting a service or sending a broadcast with it.
- Every start is in a task of its own (`FLAG_ACTIVITY_NEW_TASK` added, as `openApp` and `openUri` start theirs);
  Android's limits on starting activities from the background hold (start one while the app is in front). A `file:`
  URI as its data goes as a `content:` URI of KompozR's file provider with read permission; its extras' file URIs
  aren't changed.
- From Android 11 on `resolveActivity` and `queryIntentActivities` see only the apps the app's
  `[package.metadata.kompoz.android.queries]` names (`intents`, `packages`, `providers`; never `QUERY_ALL_PACKAGES`).
  A queried intent's `<data>` is one scheme, host and type: an intent filter's paths and ports aren't keys of it.
- Tried on Android's JVM tests (the wire's records) and headless with a test's apps; not yet on a phone or in the
  emulator (no device check of its own yet).

## Open with (kompoz-open-with)

- Make default: Linux alone writes it (the user's `mimeapps.list`, as GLib's `set_as_default_for_type`). Windows
  guards its defaults (the UserChoice hash: an app may only open the Settings page) and Android lets no app set
  another's, so both answer `SetDefault` unavailable; macOS asks the system (`setDefaultApplicationAtURL`, macOS 12+),
  which may show its own confirmation.
- Icons: Linux gives an icon theme's name (`AppIcon.Named`) or an image file as the `.desktop` file has it; looking
  the name up in the icon theme is the app's (a theme lookup is a separate item of the plan). Windows, macOS and
  Android give pixels (Windows the large shell icon, macOS 128 px, Android 192 px).
- The system's chooser has no parent window: the portal's is asked with no parent, Windows' `SHOpenWithDialog`
  without an owner, macOS's open panel runs app-modal; it isn't attached to the app's window as a sheet.
- macOS has no "open with" dialog of its own: its chooser is an open panel of the Applications folder, the chosen
  app opening the file. Android's chooser (`Intent.createChooser`) answers as soon as it is shown: whether the user
  picked an app isn't told (`chooseAppFor` gives success).
- Sandboxed on Linux (Flatpak, Snap): the desktop's apps aren't visible, so `AppsFor`, `OpenWith` and `SetDefault`
  are unavailable and the portal's OpenURI chooser (`ask`, the file passed as a descriptor) is all there is; it needs
  a portal of version 3 or later.
- Linux starts an app from its `Exec` line itself (field codes, `TryExec`, `Path`, `Terminal` through the first
  terminal found: `xdg-terminal-exec`, `$TERMINAL`, Konsole, GNOME Terminal, Ptyxis, Xfce's, xterm) or over D-Bus
  (`DBusActivatable`); no startup notification or activation token is passed, so a Wayland compositor may not raise
  the app's window.
- Android: several files open through `ClipData` (`ACTION_SEND_MULTIPLE` isn't used: "open" stays `ACTION_VIEW`);
  apps that only take one get the first. An app sees only the apps its manifest's queries allow (the library declares
  viewing any type). Run on a phone: not yet; the Kotlin side was compiled by CI only.
- Windows, macOS and Android were compiled here (cross clippy) and not run by hand; the Linux backend ran on a desktop
  of the tests' own (XDG folders of a temporary directory, a D-Bus of the test's, a portal of the test's).
- The web has none of it (`isOpenWithAvailable` false for every feature).

## Sharing (kompoz-share)

- Linux has no share sheet common to its desktops (KDE's Purpose and GNOME's portals differ, and the XDG portal has
  none), so `isShareAvailable()` is false there; nor do the web (`navigator.share` isn't wired) and the headless
  platform have one.
- The sheet's answer is that it was shown: which app or device the user chose, or whether they closed it, isn't told
  (Android's chooser says nothing to the app, Windows and macOS are not asked).
- Folders aren't shared (`ShareError.NotFound`); a file is sent as a copy the target reads, never moved. Android gives
  each file as a URI of KompozR's own file provider (`${applicationId}.kompozr.files`, kompoz-platform's) with read
  permission; a `content://` document is passed as it is, so its own provider's permission is what the target gets.
  `ACTION_SEND_MULTIPLE` carries the files' common type (`image/*` for a PNG and a JPEG, `*/*` for unrelated ones).
- Windows: the sheet belongs to the window (`IDataTransferManagerInterop`, Windows 10 and later); with no window of the
  app's it is the active window's. Files are given as `StorageFile`s found on a thread of their own (20 s at most).
- macOS: the picker is shown at the pointer when it is over the app's view, else in its middle; NSSharingServicePicker
  is deprecated since macOS 13 in favour of SwiftUI's ShareLink, but still works and is the AppKit way.
- Only the wire between Rust and Kotlin (JUnit) and a sheet of the tests' were run here; Android's chooser, Windows'
  sheet and macOS's picker were compiled (cross clippy, Gradle) and not run by hand.

## Files' operations (kompoz-filekit)

- Android's providers differ: `copyDocument`, `moveDocument` and `renameDocument` are used where the document says it
  supports them (`FLAG_SUPPORTS_COPY`, `_MOVE`, `_RENAME`), both on the same provider; elsewhere the bytes are streamed
  and the original deleted. A provider's own copy or move tells no progress (only its end).
- A rename by a provider may give the document another name than asked (a provider that keeps extensions): the file
  given back is what the provider says.
- The media scanner is told of paths only (`MediaScannerConnection.scanFile`); a document of a provider is that
  provider's to announce. `FileKit.scanFiles` waits at most 60 s for the scanner.
- The real providers and the media scanner run only on a device; here a provider and a scanner of the tests' were.

## The trash (kompoz-trash)

- Linux follows the freedesktop.org Trash specification 1.0 as Raf's file manager does: a file of the home's disk goes
  to the home trash, one of another disk to that disk's (`$topdir/.Trash/$uid` when `.Trash` is a sticky folder and
  not a link, else `$topdir/.Trash-$uid`, made with mode 0700); a disk where neither can be made has no trash
  (`TrashError.NoTrash`), nor are the trashes of disks unmounted meanwhile listed. A sandboxed app (Flatpak, Snap)
  isn't sent through the Trash portal: inside a Flatpak its home trash is the sandbox's own
  (`$XDG_DATA_HOME/Trash`, `~/.var/app/<id>/data/Trash`), which the desktop doesn't show.
- Linux keeps folders' sizes in `directorysizes` (written when a folder is trashed and when the trash is listed); the
  size of a folder trashed by another app without that cache is counted when it is listed, the first time.
- Windows: a file too big for the Recycle Bin (or on a disk without one) makes the shell ask whether to delete it for
  good; "no" gives `TrashError.NoTrash`, "yes" deletes it. The bin's items are read from their `$I` files (the
  original path, the deletion time, the size), so a bin of a disk the shell doesn't show isn't listed.
- macOS has no "put back" for apps: `Restore` is unavailable (`restoreFromTrashTo` moves an item where the app says),
  and an item's `originalPath` is unknown. Only the home's `~/.Trash` is listed (not the `.Trashes` of other volumes),
  and reading it needs Full Disk Access on macOS 10.15 and later (else `trashedItems` fails with the system's words).
- Android has a trash for media alone (MediaStore, Android 11 and later; unavailable before): a file that isn't a
  photo, a video or a sound has none (`TrashError.NoTrash`). Each move, restore and delete asks the user in the
  system's dialog (`Cancelled` if they say no); an item goes back only to its own place (`RestoreTo` unavailable), its
  deletion time is the system's expiry less 30 days.
- Windows, macOS and Android were compiled here (cross clippy) and not run; the Kotlin of the Android side was
  compiled by CI only. The Linux backend ran in the tests on temporary homes and on a second disk (the build folder's)
  with its own topdir trash, never on the desktop's own trash.
- The web has none (`isTrashAvailable` false for every feature).

## The desktop's file manager, terminal, wallpaper, wake lock (kompoz-file-manager-service, kompoz-terminal, kompoz-wallpaper, kompoz-wake-lock)

- File manager service: Linux alone (`org.freedesktop.FileManager1` is the freedesktop desktops'; Windows' Explorer,
  macOS' Finder and Android's Files have no name another app may serve). The first app to own the name serves it;
  `replaceExisting` takes it only from a manager that allows it (KDE's Dolphin and GNOME's Nautilus own it while they
  run). A Flatpak can't export the name (outside its app id), so a sandboxed app serves it while it runs (the kompoz
  tool's Flatpak asks for `--own-name=org.freedesktop.FileManager1`) and isn't started for it; an AppImage has no
  service file (no fixed path for the bus to start). The bus's service file comes from the app's packages
  (`linux.dbus_services` in the manifest standard: `kompoz package linux` writes it into the .deb, the .rpm, the AUR
  package and the .tar.gz). `ShowItems` passes the caller's startup id as `activationToken`; raising the window
  with it is the app's.
- Terminal: Linux looks only where the desktops keep their choice (xdg-terminal-exec, `$TERMINAL`, KDE's
  `kdeglobals`, GNOME's, Cinnamon's and MATE's GSettings through `gsettings`, COSMIC's `system_actions`, Xfce's
  `helpers.rc`, `x-terminal-emulator`), each desktop's own terminal where its setting names none; another desktop
  with none of these finds no terminal. The folder is the terminal's working directory and, for the terminals known
  (Konsole, GNOME Terminal, Ptyxis, Console, Xfce's, MATE's, Tilix, Terminator, LXTerminal, foot, Alacritty, kitty,
  QTerminal, WezTerm), its own flag; another terminal that is a server (it opens its windows in a running process)
  may open in its own folder. Sandboxed (Flatpak) the host's terminals aren't visible: none is found. Windows
  Terminal through its alias `wt.exe`; macOS Terminal.app only (another terminal app the user prefers isn't asked).
- Wallpaper: the lock screen alone only on KDE Plasma, Windows and Android; GNOME, Cinnamon, MATE, COSMIC and macOS
  have none of their own (`Both` sets the desktop's). Plasma's desktop goes through `plasmashell`'s scripting (every
  desktop's image plugin set), its lock screen through `kwriteconfig6`/`kwriteconfig5` (`kscreenlockerrc`). Windows'
  lock screen: `UserProfilePersonalizationSettings` where supported, else `LockScreen.SetImageFileAsync`; an
  unpackaged app may be refused (Windows' error is passed on) and Group Policy may lock it. macOS sets every screen's
  desktop (each keeps its own scaling options); a Space other than the current one keeps its own picture. The portal
  (sandboxed apps, and desktops not named above) may show its own preview and ask; `Cancelled` if refused.
  Android: `SET_WALLPAPER` (normal permission, granted at install); a device or work profile that forbids it is
  `isWallpaperTargetSupported` false.
- Wake lock: Linux blocks sleep through logind (`Inhibit("sleep", …, "block")`; the lock held is logind's file
  descriptor), a sandboxed app through the portal's `Inhibit` (suspend); it doesn't keep the screen on, nor stop an
  idle lock. Windows uses a power request (`PowerSetRequest(PowerRequestSystemRequired)`, its reason shown by
  `powercfg /requests`) instead of `SetThreadExecutionState`, which is a thread's and would end with it; macOS an IOKit
  assertion (`PreventUserIdleSystemSleep`). Android's `PARTIAL_WAKE_LOCK` needs `WAKE_LOCK` (normal, granted at
  install); Doze still stops the app's network, and a job running for long belongs in a foreground service.
- Windows, macOS and Android were compiled here (cross clippy) and not run; the Kotlin side of the Android modules was
  compiled by CI only. The Linux backends ran against fakes of the tests' own: a D-Bus of the test's (logind, the
  portal, Plasma's shell, a caller of the file manager, the bus starting the app by its service file), `kwriteconfig6`
  and `gsettings` (the keyfile backend) in folders of the test's, terminals of the test's; never the desktop's own.
- The web has none of them (each availability query false).

## Recent files (kompoz-recent-files)

- Linux: the list is `recently-used.xbel` (GTK's, which GNOME, KDE, Xfce and the file dialogs read), written as GLib
  writes it (bookmark times in microseconds, the applications' exec lines quoted as GLib quotes them) under the file's
  exclusive lock, renamed into place whole; other apps' entries, metadata and comments are kept byte for byte where
  they weren't changed. A list that doesn't parse, or larger than 32 MiB, isn't written over (`Failed`). At most 1000
  files are kept (the least recently used go); a writer that holds the lock longer than 30 s fails the change. GTK's own
  writers don't take the lock, so a change made by one at the very moment of ours may be lost (theirs or ours).
- Windows: `SHAddToRecentDocs` decides itself what it keeps (a file of a type no app is registered for may be left
  out of jump lists); the list is read from the Recent folder's `.lnk` shortcuts, so a file's MIME type is guessed
  from its name, its times are the shortcut's, and it has no groups or applications. A file is taken out by deleting
  its shortcuts; `clearRecentFiles` clears the whole list (every app's), as Windows has no per-app list here. Jump
  lists' own categories (`ICustomDestinationList`) aren't written.
- macOS: the list is the app's own (`NSDocumentController`'s "Open Recent" and Dock menu, as many files as the user's
  setting keeps): other apps and the Finder's Recents don't see it, and one file can't be taken out
  (`isRecentFilesAvailable(Remove)` is false), only all. Times aren't kept; MIME types are guessed
  from the files.
- Android has no system list: the list is the app's own, an XBEL file in its private files, as Linux's.
- The web and the headless platform have none.
- Linux's list, its locking and its sharing with other processes (several writers at once) were tested here on lists
  of the tests' own, checked against GLib's `GBookmarkFile`; Windows' under wine (its Recent folder only, not
  Explorer's jump lists); macOS's and Android's were compiled (cross clippy) and not run.

## Files' modes and owners (kompoz-file-permissions)

- Windows has no Unix mode: `setMode` and a tree's mode change set the read-only attribute (by the owner's write bit),
  `permissionsOf` gives `0o444`/`0o666` (`0o111` added for a folder); ACLs aren't read or changed. The owner is the
  security descriptor's; it is changed only by account name (`Account.Id` is `Unsupported`), and only by a process
  with the restore or take-ownership privilege (an elevated administrator's); `isPermissionsAvailable(ChangeOwner)`
  says whether this process has it. Windows has no file group to change (`ChangeGroup` is false).
- Linux and macOS: another user is given a file by root only; a group by its owner when they are in it. Names are
  looked up through the system's account database (`getpwnam_r` and friends: NSS, LDAP included) and kept for the
  process's life.
- Android: modes are set in the app's own storage (the shared storage's FUSE ignores them); owners can't be changed.
- A tree's change doesn't follow links and doesn't change their modes (Linux has none), only their owner (`lchown`);
  hard links are changed once per path. The progress counts entries once the tree's listing is known; a folder that
  can't be read is changed itself, what it holds
  isn't seen (nor counted).
- Linux's were tested here on the tests' own folders (root's owner names read, not changed); Windows' under wine;
  macOS's and Android's compiled only.

## Links and shortcuts (kompoz-file-links)

- Windows makes symbolic links for an administrator or with Developer Mode on (Windows 10 1703 and later); without
  them `NeedsDeveloperMode`. Whether it may is asked of Developer Mode's setting and the process's privilege, then
  tried once in the temporary folder. A link's target is written as given (a relative one stays relative).
- Junctions: Windows only, to a folder on a local drive given by an absolute path (no network shares, no files).
- Shortcuts: Windows' `.lnk` files through `IShellLinkW`; a target's path is kept as given (environment variables
  aren't expanded when read). A `.lnk` file is a plain file elsewhere: `linkKind` says `Shortcut` for one by its name
  only, and reading it is `Unsupported`. Freedesktop `.desktop` launchers and macOS aliases aren't made or read.
- Android's shared storage doesn't keep symbolic links (its FUSE refuses them); the app's own storage does.
- Linux's were tested here on temporary folders; Windows' links, junctions and shortcuts under wine; macOS's and
  Android's compiled only.

## Thumbnails, icon themes, privileged helpers, shortcuts, APKs, content requests (kompoz-thumbnails, kompoz-icon-theme, kompoz-privileged, kompoz-shortcuts, kompoz-installer, kompoz-apk, kompoz-content-picker)

- Thumbnails: Linux alone (freedesktop.org's cache; Windows' thumbcache and macOS's QuickLook cache are the system's
  and no app writes them). A thumbnail is valid while its `Thumb::MTime` (seconds) and `Thumb::Size` are the file's;
  one without `Thumb::Size` is taken on its time alone, as the standard allows. Only `file://` URIs: a file of a
  remote mount (gvfs, kio) is looked up by its local path, not the URI another app used for it. A removable disk's
  shared thumbnails (`.sh_thumbnails`) are read, never written. The images are written as 8-bit RGBA PNGs (no palette
  or interlace) through a file of their own then renamed; another app writing the same thumbnail at once wins or loses
  whole. The app makes the thumbnails: KompozR runs no thumbnailer (none of the desktop's `.thumbnailer` programs, no
  D-Bus thumbnailer service).
- Icon themes: named icons on Linux only; the theme is read from KDE's `kdeglobals`, XSETTINGS (X11), the desktop
  portal's GNOME setting and GTK's `settings.ini`, so another desktop that keeps it elsewhere gets `hicolor`. Changes
  are seen at `reloadIconThemes()` (or once a theme's directory changed), not by watching. SVG and XPM icons are given
  as files: drawing them is the app's (kompoz-ui draws SVGs). Windows' file type icons are the system image list's
  (16, 32, 48 or 256 pixels, the nearest); macOS's are drawn at the size asked. A file's own icon (an `.exe`'s, a
  `.desktop` file's) isn't read on Linux: its type's is given.
- Privileged helpers: Linux with polkit and pkexec only, outside a sandbox. pkexec is looked for in the system's
  folders (`/usr/bin`, `/bin`, `/usr/local/bin`, `/usr/sbin`), never the user's `PATH`. The helper gets a clean
  environment (pkexec's: no `DISPLAY`, no `HOME` of the user's) and runs as root: what it does with its arguments is
  the app's to make safe. Exit codes 126 (not authorized, or the dialog dismissed) and 127 (no authentication agent)
  are read as pkexec's, so a helper shouldn't exit with them. The polkit policy and the helper are installed by the
  app's packages (`kompoz package linux`: the .deb's and .rpm's `/usr/libexec/<id>/`, the AUR package's
  `/usr/lib/<id>/`, the .tar.gz's `libexec/<id>/` with its policy made for `/usr/local`, which its user copies into
  `/usr/share/polkit-1/actions`); the Flatpak and the AppImage have none (polkit reads no policy from inside an
  AppImage). An interactive check waits for the user up to 30 minutes. Tested against a pkexec and a polkit of the
  tests' own (a script and a D-Bus of the test's), never the system's polkit; no desktop's agent was shown, and no
  package's helper was run through the system's pkexec (its files are checked in the packages).
- In a Flatpak the recent files, the thumbnails and the home trash are the sandbox's own: the libraries read
  `$XDG_DATA_HOME` and `$XDG_CACHE_HOME`, which a Flatpak points into `~/.var/app/<id>`, so the desktop's list,
  cache and trash aren't seen or changed (no permission of the kompoz tool's Flatpak changes it); KDE's icon theme
  (`kdeglobals`) is read from the sandbox's own configuration too (GNOME's comes through the settings portal).
- Shortcuts: Android where the launcher supports pinning (`isRequestPinShortcutSupported`); the launcher shows its own
  confirmation, and the call returns once it was asked, not once the user added it. A removed shortcut is disabled,
  not taken off the home screen (Android lets only the user do that). Its icon is the PNG given (decoded whole: keep
  it small) or the app's own. Linux writes `<app id>.<id>.desktop` in the XDG Desktop folder: KDE Plasma's and Xfce's
  desktops show it; GNOME shows a Desktop folder's launchers only with a desktop-icons extension, which may ask the
  user to trust it first. Windows writes `<label>.lnk` on the Desktop, its id kept in `%APPDATA%\<app
  id>\kompoz-shortcuts.txt`; its icon is an `.ico` given, else the program's. The link is passed to the app as its
  command line's last argument (Linux, Windows) or a VIEW intent's data (Android): the app's own deep link handling
  opens it. macOS and the web have none.
- Package installer: Android 10 and later (the framework's minimum). An install without the user's confirmation
  (`requireUserAction = false`) only works for the installer of record updating its own app, Android 12 and later;
  elsewhere the system asks anyway. `REQUEST_INSTALL_PACKAGES` comes with the library: Google Play limits it to apps
  whose main purpose needs it. Splits and bundles (`.apks`, `.xapk`) aren't installed: one APK per session.
- APK files: what PackageManager's `getPackageArchiveInfo` reads (the APK isn't verified: its signature is checked
  only when it is installed). The label and icon are the APK's own resources, in the device's language.
- Content requests: Android only. The picker opens in its own process (`:kompozr_picker`), so its state isn't the
  app's main window's (a DataStore or files are shared; memory isn't). The files given back are shared through
  KompozR's file provider (the app's own files and those it can read); a document provider of the app's own (for
  `OPEN_DOCUMENT` in the system's Files) isn't made. An app that wants only `GET_CONTENT` still answers both.
- Android, Windows and macOS were compiled here (cross clippy) and the Windows desktop links were run under Wine; the
  Kotlin side of the Android modules was compiled here with Gradle offline and not run on a device (pinning,
  installing, a real APK read and another app's request are CI's or a device's).

## Window backdrops

`Window(backdrop = …)` is KompozR's own (Compose for Desktop has none). It needs a `transparent` window; an opaque
one's backdrop is left out (logged once). `LocalWindowBackdrop.current.isBlurred` says whether the system blurs now.
(stage 20) A decorated window's blur covers its content (the client area), the system's frame round it; an undecorated
window's is the window's own shape, its `cornerRadius` (`WindowFrameStyle`'s or the parameter), never the room kept
for its shadow, and square while it is maximized or full screen.

- Wayland: ext-background-effect-v1 (`set_blur_region`) where the compositor offers it with its blur capability (KWin
  6.5 on), else KDE's `org_kde_kwin_blur` (older KWin); the region is the window's rounded rectangle as rectangles a
  row at a time (the corners stepped by whole logical pixels), inside the shadow's room (the window geometry); a
  decorated window's (KWin's server-side decorations through xdg-decoration) is its whole surface, KWin's frame
  outside it. Both are checked by the real display tests on a nested KWin (the regions' rows in the protocol's
  traffic, the decorated window's translucent content and the compositor's frame in screenshots). The material is not the compositor's to choose: every
  material is the compositor's one blur, its strength the user's (KWin's blur effect settings). GNOME's Mutter, Weston
  and wlroots compositors offer neither protocol (as of this writing): the window stays just transparent. Tried by
  hand on KWin 6.8 (ext-background-effect); KDE's own protocol only with KWin's virtual session, which no longer
  offers it.
- X11: KWin's `_KDE_NET_WM_BLUR_BEHIND_REGION` on the client window (its rounded region in rectangles, inside the
  shadow's room; a decorated window's whole client area, the window manager's frame being its own), read while KWin's
  blur effect is loaded (it announces the property on the root window; KompozR follows it coming and going). Other
  window managers and compositors (picom's own rules aside) ignore it. Tried by hand on KWin's Xwayland; the region
  of an undecorated and a decorated window (`_NET_FRAME_EXTENTS` round the latter) checked by the X11 display tests.
- Windows 11 22H2 on: DWM's system backdrop (`DWMWA_SYSTEMBACKDROP_TYPE`: Mica, Acrylic, Mica Alt; `Blur` and macOS's
  materials map to the nearest), behind the DirectComposition content of a transparent window, DWM's frame extended
  over the client area (a thin border and DWM's shadow come with it). A decorated window keeps the standard caption,
  its buttons and its resizing borders (the material under the caption as well, DWM's corners its default) when it
  opens with a backdrop (its frame is chosen as it opens: one given its backdrop later keeps KompozR's title bar, as
  any transparent window, the material under it); Windows' own menu bar isn't shown on it (the app draws its menus); an
  undecorated window's corners are DWM's (round, small or square by `cornerRadius`: under 2 dp square, under 6 dp
  small), not the exact radius, and a window opened with a backdrop has DWM's shadow, no room of KompozR's for
  `shadow`. Acrylic shows only while the window is
  active (DWM fills an inactive one plainly); with the transparency effects off or in high contrast DWM fills it
  plainly too (`isBlurred` false). The glass is the window's: the pointer isn't let through it as through a
  transparent window's empty parts. Windows 10, wine and a layered window (where DirectComposition can't be had): just
  transparent. Tried only on CI's Windows (and wine, which refuses the attribute).
- macOS: an NSVisualEffectView under the app's view (behind-window blending, kept active), its material the
  backdrop's (`Blur` is `underWindowBackground`, `Acrylic` `hudWindow`, `Mica` `windowBackground`, `MicaAlt`
  `underPageBackground`), an undecorated window's corners rounded by its layer (its `cornerRadius`); a titled window's
  view fills its content under AppKit's title bar. With Reduce transparency on AppKit draws a plain color
  (`isBlurred` false). Tried only on CI's macOS (an undecorated and a titled window). `WindowFrameStyle(resizeBand =
  false)` keeps KompozR's band away, but AppKit still resizes a resizable window from its edges.
- The web and Android: nothing (the window, the page or the activity stays as it is).

## A window's own frame (Yurt)

`Window(ownFrame = true)`, `WindowTitleBar` and `LocalWindowFrame` are KompozR's own (Compose for Desktop has none;
Jewel's `DecoratedWindow` is the nearest). The frame is drawn only where `XDG_CURRENT_DESKTOP` names `Yurt`, or where
`KOMPOZ_OWN_FRAME=1` forces it (`0` forces it off); elsewhere nothing changes. Not yet tried on a real compositor:
the unit and headless tests check the decision, the bar's layout, its buttons and gestures and the content laid out
below it; a nested cosmic-comp with `XDG_CURRENT_DESKTOP=Yurt` (and KDE unchanged) is still to be tried by hand.

- The bar has no ground of its own: it is the window's glass (its backdrop) with a faint shade
  (`WindowTitleBarDefaults.LightTint`, black at 4%; `DarkTint`, 10%, where the content color is light), the content
  starting below it. Its colors are the app's theme's without the app doing anything: the window's outermost
  `MaterialTheme` tells the frame its `onSurface` and `surface` (kompoz-ui's `WindowFrameTheme`, which a theme of
  the app's own can call too), from the window's first frame on; with no theme that tells them (no Material 3
  theme) the bar takes the system theme's colors (light or dark, the system's palette). The thin light line along
  the window's edge is KompozR's, drawn inside the window's shape (a hairline, one device pixel), not the
  compositor's. A script's `shot` holds the window's own pixels: the bar there is see-through (its shade alone,
  black at 10% in a dark theme), what the compositor shows behind the glass (the blur, the desktop) being the
  compositor's; a viewer shows it over its own ground (a light grey over white).
- `singleWindowApplication` has no `ownFrame` parameter: a `Window` in `application { }` has.
- The frame is the window-frame library's (feature `window-frame` of `kompoz`): without it an app draws none, its `Window(ownFrame = true)` keeping the frame its other parameters say (told once on the standard error where the desktop wants one).
- Wayland: Minimize and Maximize are hidden by the compositor only where it sends `xdg_toplevel.wm_capabilities`
  (xdg-shell version 5 on), by the window where it takes them out (`minimizable`, `maximizable`); the window menu is the compositor's `show_window_menu` (nothing where it ignores it). A
  double click does what the desktop says a title bar's double click does (KDE's, GNOME's setting; maximizing or
  restoring where nothing says). cosmic-comp still draws its focus outline round the active window.
- X11: Minimize and Maximize are shown unless the window takes them out (`_NET_WM_ALLOWED_ACTIONS` is not read); the window menu is
  `_GTK_SHOW_WINDOW_MENU`, nothing where the window manager doesn't take it; the shadow and rounded corners need a
  compositing manager (as for any undecorated window). Not tried by hand.
- Windows (forced only): the existing undecorated pieces — DWM's corners (round or small round, not the exact
  12 dp), a window opened with a backdrop having DWM's shadow, the buttons told to Windows as the caption's (Windows
  11's snap layouts over Maximize), the system menu on the secondary button. Not tried by hand.
- macOS (forced only): no window menu (macOS has none); the shadow is macOS's own; no traffic lights (the window is
  undecorated). Not tried by hand.
- The web and Android: no windows of the app's own; the option has nothing to do there.

## A portal's windows: a foreign parent, Close alone, no window open

`ForeignParent`, `Window(foreignParent)`, `Window(minimizable, maximizable)` are KompozR's own (Compose for Desktop
has none: its windows are AWT's, and AWT has no parent of another process's). Tried on a real compositor: Wayland on
a nested KWin (the dialog imported and parented before it shows, kept by the compositor; without the importer and
with a handle it doesn't know, opened unparented; Close alone in KompozR's title bar, its double click maximizing
nothing) and X11 on its Xwayland (`WM_TRANSIENT_FOR`, the Motif hints); Windows and macOS are compiled and their
tests run in CI, not tried by hand.

- A foreign parent is read from a portal's `parent_window` only: `wayland:<handle>` and `x11:<hex id>`
  (`ForeignParent.parse`; anything else, and an X11 id of 0, is no parent). Where it can't be had the window opens
  unparented and the standard error says why once (KompozR's log has no levels): another windowing system's handle
  (`x11:` on Wayland, `wayland:` on X11), a compositor without `zxdg_importer_v2` (xdg-foreign-unstable-v2; v1 isn't
  used), a handle the compositor doesn't know or whose window has gone (its `destroyed` event: the window stays
  open, unparented). An X11 id isn't checked: a window manager ignores one that names no window.
- The parent makes the window its child (stacked above it, placed over it by the compositor), not modal: the parent
  stays usable (xdg-dialog-v1's `set_modal`, X11's `_NET_WM_STATE_MODAL` aren't set), and on X11 the window's type
  stays `_NET_WM_WINDOW_TYPE_NORMAL`.
- Windows, macOS, Android and the web: `foreignParent` does nothing (the desktop portals are Linux's; another
  process's window as a parent isn't done there).
- Wayland: the buttons go only from title bars KompozR draws (its own frame, its title bar where the compositor
  draws none); a frame the compositor draws (KDE's server-side decorations) keeps its own Minimize and Maximize, as
  xdg-shell can't take them out. A minimize or maximize of the user's that reaches the app (a title bar's double
  click, its buttons) does nothing; the compositor's own (its shortcuts, its frame's buttons) isn't the app's to
  refuse.
- X11: the Motif hints take Minimize and Maximize out of the function and decoration hints (Mutter, xfwm4 and
  Openbox follow both); KWin reads only their move, resize and close functions and keeps both in its own frame and
  `_NET_WM_ALLOWED_ACTIONS`.
- macOS: Minimize goes (the window isn't miniaturizable) and the zoom button is disabled, the user's zoom refused
  (`windowShouldZoom:toFrame:`); the app's own `WindowState.placement` still zooms it.
- `application { }` ends once no window is open and no effect's coroutine is running (Compose Desktop's active
  composition: `LaunchedEffect`'s, and those launched from `rememberCoroutineScope`'s scope while they run).
  Compose also counts a `rememberCoroutineScope` with nothing running (its job is active while the composition
  holds it); KompozR doesn't: such a scope keeps nothing running. `singleWindowApplication` and `App::run` end with
  their window, as before.

## The platform's own context menus

`Modifier.platformContextMenu`, `PlatformContextMenu` and `PlatformContextMenuRepresentation` are KompozR's own
(Compose has none).

- Linux and the web have no menu of the platform's own to show: `show` says no and the modifier calls its
  `fallback` (a desktop portal or a toolkit's menu would draw a look of its own, not the desktop's; the app's own
  menu is the honest one there). The headless platform shows them only when `KOMPOZ_HEADLESS_CONTEXT_MENUS` says so.
- Nested menus: the innermost opens. Which handler acts on a press's long press is KompozR's own rule
  (`PointerInputChange.claimLongPress`/`claimLongPressForMenu`, Compose has none), claimed as the press goes down
  without consuming it (consuming it would take a parent's click with it): a menu opens on it only if no menu or
  long-press handler inside took it (a long click, `detectTapGestures`' `onLongPress`, a drag after a long press, a
  text's selection); those handlers leave it only to a menu inside them, and act on it together otherwise, as in
  Compose. A tooltip's long press (Material's) only shows its tooltip and claims none: a menu around a tooltip's
  anchor opens with it.
- Windows: a popup menu of the window's (`TrackPopupMenuEx`), modal as Windows' menus are (the app goes on stepping
  on a timer while it shows); its dark theme follows the app's (its night mode applied) through uxtheme's
  undocumented `SetPreferredAppMode`/`FlushMenuThemes` (Windows 10 1903 on; earlier ones light). Radio items show Windows' bullet,
  icons are bitmaps at the small icon size of the window's DPI. Shown and closed by CI's Windows test; not tried by
  hand.
- macOS: an `NSMenu` popped up in the view (`popUpMenuPositioningItem:atLocation:inView:`), modal (the app stepped by
  a timer in the menu's tracking mode). Checked by CI's macOS display test (shown, the app stepping, closed by the
  app); an item picked by hand only.
- Android: the floating toolbar (a floating `ActionMode`, Android 6 on). It has no submenus: the toolbar lists a
  submenu's items in its place, among the others; it shows no checks (a checkbox or radio item is a plain item there)
  and leaves disabled items out. Icons show only beside the texts of its overflow panel, the toolbar's row showing
  texts (Android shows icons for its text assist group alone, which items with an icon are put in; the row shows only
  its own smart action's). Its place is over the anchor, as Android places it (above, or below where there is no
  room). As a menu it closes when the screen is touched elsewhere (that touch left out) or back is pressed; the text
  selection's toolbar stays. Tried only through the compile checks; the lead's device steps check it on a phone.
- Other apps' text actions (`PlatformContextMenu.processTextActions`, Android 6 on: `ACTION_PROCESS_TEXT` activities
  the app may start, as Compose lists them) follow a selection container's and a text field's items, while
  `KompozFoundationFlags.isSmartSelectionEnabled` is on (Compose's flag, read as the menu is built), not for a
  password field (as Android's text views). A read-only text's action is started as Compose starts it; an editable
  text's for its result from a transparent activity of KompozR's, the text it gives back put in place of the
  selection as Android's text views do (Compose drops it), as one step in the undo history. Compose sends
  `EXTRA_PROCESS_TEXT_READONLY` as the text's being editable; KompozR sends it as Android's text views do (true for a
  read-only text). The other platforms offer none (macOS's Services menu isn't added). Tried only through the compile
  checks and a fake platform; the lead's device steps check it on a phone.
- Shortcuts' texts show in Windows' and macOS's menus (as key equivalents there), not in Android's toolbar;
  mnemonics only in Windows' menu.

## The app's night mode

`set_default_night_mode` and `NightMode` are KompozR's own (Compose has none; AndroidX AppCompat's
`setDefaultNightMode` is their model, without its `MODE_NIGHT_AUTO_BATTERY` and the deprecated `MODE_NIGHT_AUTO_TIME`).

- It isn't set from the app's `MaterialTheme`: a theme's colors can't tell "dark because the system is" from "dark by
  the app's choice". The app sets it from its own setting.
- The night mode is the UI thread's (every host of it); set on another thread it is that thread's alone.
- Android 12 and later: `UiModeManager.setApplicationNightMode`, which the system keeps for the app across launches —
  an app that stops setting it stays in its last mode until it sets `NightMode::FollowSystem`. The configuration
  change reaches the activity as `onConfigurationChanged` only with `uiMode` in its manifest's `configChanges` (as
  KompozR's examples have it); without it the activity is made again (the app kept, as for any such change). Android
  10 and 11: the activity's own configuration (AppCompat's way); KompozR's other activities (the permission request,
  another app's text action) and what other processes draw (the system's pickers, the share sheet, the keyboard,
  notifications) follow the system there. The floating toolbars take their theme from the activity's
  `android:isLightTheme`, which KompozR makes the app's over the manifest's theme. Compile-checked only; the lead's
  device steps check it on a phone.
- Windows: the popup menus' dark mode is uxtheme's undocumented preferred app mode (Windows 10 1903 on), which is the
  process's: Windows has no documented way to make one menu or one window's menus dark in a light system
  (`AllowDarkModeForWindow` only lets a window follow the system's dark mode). The menu bar's strip itself stays as
  Windows draws it (light: a dark one would need the bar drawn by the app). The system's file dialogs and message
  boxes follow the system. Compile-checked here; the Windows tests run on CI.
- macOS: the app's appearance covers its windows, menus, alerts and panels; what other processes draw (notifications,
  a sandboxed app's open and save panels) isn't covered by it. Compile-checked here; the macOS tests run on CI.
- Linux: no menu of the platform's own (the app draws its own, with `is_system_in_dark_theme`). On X11 the window's
  frame follows where the window manager reads `_GTK_THEME_VARIANT` (Mutter, xfwm4; KWin reads a color scheme file of
  its own instead, not set). On Wayland a server-side frame (KWin's, by xdg-decoration) has no per-window theme in the
  protocol: it stays the desktop's (GNOME has no server-side frames: KompozR's own title bar follows). The portal's
  dialogs (file chooser) and the tray's menus (drawn by the shell) follow the desktop.
- The web: the page's `color-scheme` changes what the browser draws (scroll bars, form controls); the page's own CSS
  media queries (`prefers-color-scheme`) still answer the system's.

## Tools and editors

- JetBrains: the plugin is built and checked by `verifyPlugin` (RustRover, CLion), but `runIde` has never run;
  its notifications and preview pane have not been seen in a running IDE. (stage 20) Its one server for each Cargo
  workspace and its lookup from a LightEdit file's own directory are tested by its unit tests and the verifier
  only, not yet tried in a running IDE. Installed from disk without a restart (RustRover 2026.3), `.kr`
  highlighting came back but kompoz-lsp didn't start for the files already open (after a restart all worked); the
  plugin now starts it for them as it is loaded and stops its servers before it is unloaded: installed so again in
  RustRover 2026.3 (2026-12-25), the open `.kr` file got its full highlighting, completion and errors without a
  restart, the server found by itself (no path set). Unloading has been tested by its unit tests only.
- VS Code: the extension is tested with its unit tests; its highlighting, completion (shared names with their
  packages, imports added) and quick fixes were used in a running VS Code (2026-12-25); its notifications have not
  been seen there.
- Kate: `kompoz-lsp --kate`'s highlighting of `.kr` files and the server's completion were used in a running Kate
  (2026-12-25). (stage 20) The calls completion writes reach Kate as snippets when its "add parentheses" option
  is on, and Kate inserts them without their stops: read from Kate 26.08's language client, not yet tried there.
- VS Code: (stage 20) one `kompoz-lsp` serves the window, found for the file that starts it: a second Cargo
  workspace's files opened in the same window (a checkout nested in the folder) are served by that one too.
- kompoz-lsp: (stage 20) completion gives the 150 best matches of what is typed and has the editor ask again as
  more is typed (`isIncomplete`). It doesn't offer the prelude's types that have no function or constructor of
  their name: `MutableState`, `State`, `SnapshotStateList`, `SnapshotStateMap` (written out, they work, and need no
  import).
- kompoz-lsp: (stage 20) hovers and completion show an item's documentation translated from its Rust docs by rule:
  a parameter is listed alone only where the docs give it a sentence of its own (466 parameters of KompozR's), the
  others are described in the description's text; examples written in Rust are left out (each composable's sample, written in a `.kr` file of its crate's `samples/`, is shown instead:
  a resolved call's overload's own, each marked with its overload where the name has several, found by translating
  the sample under a wildcard import of the item's package, not its file's imports — a sample whose call that leaves
  unresolved is shown for every overload);
  a default Kotlin shows other than the Rust one's translation comes from the item's `Kotlin:` doc line (882
  parameters, the foundation's lazy lists, grids and pagers among them), the others are the Rust defaults
  translated. Signature help opened after a call's completion runs in VS Code and, as Parameter Info, in RustRover
  and CLion (tested by unit tests and the verifier only, not yet in a running IDE); Kate gets no command (it shows
  signature help inside its completion list itself), nor does any client that doesn't say it runs one.
- (stage 20) The test runner (`kompoz::test::run_tests`, `tests!`) ends the whole program when a test passes its
  deadline: the tests after it don't run. It says where every thread stood on Linux, Android and macOS only (on
  Windows the test and its last step alone), and a test program built for the web has no deadline (no thread to
  watch from).
- Hot restart and previews: file watchers on Windows and macOS are compiled but have not run on those systems.
- The `kompoz` tool is installed from its Git repository until it is published on crates.io, and a new app takes
  KompozR from Git at a release tag until KompozR is published there (`kompoz new --framework` names another source).

## Packaging and release

- Windows and macOS packages are built and checked on CI only (the release workflow); Linux and web packages are
  also checked locally, and (stage 20) so are Android's: the showcase's APK built without Gradle was installed on one
  phone (Xiaomi 14 Ultra; its resources checked, its media page played).
- (stage 20) Android without Gradle is for an app with no Kotlin or Java of its own (its activities extending
  KompozActivity with nothing in them): any other app is built with Gradle. The prebuilt bridges must be of the
  KompozR the app links, and the published ones (`kompozr-android-bridges`) are a release's (0.6.0's): an app on
  another KompozR (a path, a Git revision after it) is built with Gradle, or with bridges made from that KompozR's
  checkout (`cargo xtask android bridges`, which needs Gradle and a JDK).
- (stage 20) The prebuilt packages there are: GStreamer 1.28 in five packages and WPE WebKit 2.54 for Linux on
  x86_64, aarch64 and ARMv7; libmpv 0.42 for Linux on x86_64 and aarch64 and for Windows on x86_64 and ARM64; Mesa's
  lavapipe and the Vulkan loader for Windows on x86_64; the Android bridges. There are none for macOS (its engines
  are the system's; libmpv is Homebrew's), no libmpv for ARMv7 Linux, no lavapipe for Windows on ARM. The Linux ones
  are built on Debian 12 (glibc 2.36 or later) and leave GLib, the GPU's and the display's libraries, the sound
  servers', fonts and the C++ runtime to the system. They are shipped in the .tar.gz, the AppImage and the Flatpak
  only where they are installed in the tool's store as the package is made (else the package says so and the app
  uses the system's); the .deb, the .rpm and the AUR's package always ask the system. What the GStreamer packages
  leave out: "Video player".
- The .deb, .rpm and AUR packages are built where dpkg-deb, rpmbuild and makepkg are (CI builds the .deb and .rpm;
  the AUR's package is built on Arch only, its PKGBUILD written everywhere) and checked by unpacking them and running
  the program, not by installing them with apt, dnf or pacman. Their dependencies are Debian's, RPM's library names
  and Arch's: other distributions' package names differ. The AUR's PKGBUILD names the .tar.gz beside it: put it where
  its `source` says (a release's URL) before publishing.
- An app that plays with libmpv ships it in its AppImage and Flatpak: (stage 20) the tool's prebuilt `libmpv`
  package where it is installed (in the .tar.gz too), else the system's libmpv with what it needs that a desktop
  doesn't have (a hundred megabytes or more); of the system's, a library its build names by path (Arch's mujs) can't
  be shipped and must be the system's. The AppImage with libmpv was built on CI only (appimagetool isn't run on the
  development machine). (stage 20) `mpv = { codecs_left_out = […] }` is followed only in the AppImage and the
  Flatpak, by the tool's libmpv built without those codecs (`libmpv-no-hevc-vvc`: a set it has no package of is
  refused); the .deb, the .rpm and the AUR's package still depend on the system's libmpv, whose codecs are the
  distribution's.
- (stage 20) An AppImage's update information (`appimage_update`) and its `.zsync` are written and checked as the
  AppImage is made (its `.upd_info` section, the `.zsync`'s name and length, with `--check` its SHA-1), but no update
  from one release to the next has been run through AppImageUpdate yet (0.6.0 is the first release with them).
  An app without the updater library doesn't look for or apply its updates: AppImageUpdate or the AppImage launcher
  does. One with it (kompoz-updater) updates its AppImage itself from its GitHub releases, downloading the whole file
  (no zsync delta yet: "App updates").
- The .deb recommends WPE WebKit as `libwpewebkit-2.0-1` (the name checked in Debian's package index, 2026-12-26: its
  `libWPEWebKit-2.0.so.1` holds the WPE Platform API, `wpe-platform-2.0` in its -dev package). Only Debian forky and
  sid have one new enough (2.54); trixie's is 2.48 (no WPE Platform API: the WebView says so at run time) and
  bookworm has none. Not installed on a Debian machine.
- `scripts/install.ps1` has been reviewed but not run (no PowerShell on the development machine).
- See Distribution and signing for signing and publishing.
