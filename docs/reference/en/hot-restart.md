# Hot restart: `kompoz dev`

`kompoz dev`, a command of the [`kompoz` tool](https://github.com/kasimtmc/kompoz-tool), watches your app's sources and, each time you save, rebuilds the app and starts the new build in place of the old one. What the app saved is kept across the restart, and its window stays where it was, so you see your change where you were.

```bash
kompoz dev                                 # in the app's folder, on this computer (the default: desktop)
kompoz dev web                             # in the browser: http://127.0.0.1:8765/
kompoz dev android                         # on a device or an emulator (adb)
kompoz dev -p counter                      # a package of the workspace you are in (KompozR's checkout: its examples)
kompoz dev --manifest-path ../my-app/Cargo.toml
```

## What is kept

A restart is not a hot reload of code into a running process: Rust has no stable way to replace functions in a running program. It is a fresh process with the old one's state, the way Android brings an app back after a process death. So what survives a restart is what survives a process death:

- `remember_saveable` (Kotlin: `rememberSaveable`) values, and `#[derive(Saveable)]` types;
- a ViewModel's `SavedStateHandle`;
- the navigation back stack (`NavHost`, Navigation 3's `rememberNavBackStack`);
- `remember_window_state()` (Kotlin: `rememberWindowState()`), and on the desktop the place and size of every window, by its title.

Plain `remember` state starts over, as it does after a process death. If something is lost at a restart, it would be lost when Android stops the app in the background too: make it saveable.

## Options

| Option | |
| --- | --- |
| `-p <package>` | The app's package, one of the workspace the tool runs in. |
| `--manifest-path <Cargo.toml>` | The app by its manifest, anywhere, built in its own workspace. Without this or `-p`, the current folder's Cargo.toml. |
| `--bin <name>` | Which of its binaries, when it has several. |
| `--release` | A release build. |
| `--headless` | Desktop: the app on the headless platform (`KOMPOZ_HEADLESS=1`), for scripts and CI. |
| `--port <n>` | Web: the server's port (8765). |
| `--threads` | Web: the page served cross-origin isolated, with the threaded decoding module built beside it at each build ([software video decoders](software-video-decoders.md#in-the-video-player)). |
| `--serial <device>` | Android: which device (`adb -s`). |
| `--gradle`, `--no-gradle` | Android: build with Gradle, or without it (from KompozR's prebuilt Android bridges); without either, the tool chooses at each install (below). |
| `--bridges <dir>` | Android: the prebuilt Android bridges to build without Gradle from. |
| `--polling` | Look at the files twice a second instead of using the system's file events. |
| `-- <args>…` | Desktop: the app's own arguments (a deep link, say). |

## How it works

**Watching.** The directories of the app's workspace's packages are watched (KompozR's for its own packages, the app's own workspace for one made elsewhere), with the system's own file events: inotify on Linux, `ReadDirectoryChangesW` on Windows, FSEvents on macOS; anywhere else, or where the system refuses (too many inotify watches), the files are looked at twice a second. Build output and tools' directories (`target`, `build`, `out`, `dist`, `node_modules`, `.git` and other hidden ones) and editors' scratch files (`~` backups, `.swp`, `#…#`) are left out. A burst of changes (an editor's save, a `git checkout`) waits until it has been quiet for 300 ms, then makes one rebuild. Rust sources, the Kotlin syntax's `.kr` files, manifests and resources all count: a `.kr` file read by `kompoz_file!` is a source of the crate that reads it.

**A failed build** shows cargo's errors in the terminal, and the app goes on running as it was. Fix the error and save again.

**Desktop.** The app is started with three variables:

- `KOMPOZ_STATE_FILE`: the saved state is written there when the app ends and read when it starts (the same file a script or a test can use).
- `KOMPOZ_WINDOW_FILE`: each window's position (where the platform lets an app place its windows: not on Wayland, where the compositor places them), size and placement, by title, written when the app ends and used when a window of that title opens.
- `KOMPOZ_DEV_CONTROL=stdin`: the tool asks the app to end with a `quit` line on its standard input. The app ends the way it does when its user closes it, so its state and its windows are written. If its input closes (the tool was stopped), the app ends too.

Both files are in `target/kompoz-dev/<package>/`, emptied when `dev` starts: a session starts fresh, its restarts keep the state. On Windows a copy of the program runs, so that the next build can replace the program. If the app doesn't end within 10 seconds, it is killed, and its state isn't saved.

If you close the app yourself, `dev` waits: the next change starts it again. Ctrl+C ends `dev` and the app.

**Web.** The app is built for the web (as `kompoz web build` does) and served. The served page asks the server for the next build and reloads when there is one; the web platform keeps the app's state in the tab's `sessionStorage` across the reload, as it does across any reload. A failed build leaves the page as it was and says so in its console.

**Android.** The app is its own Gradle project's, the `android/` folder beside its manifest that `kompoz new --android` makes, or for an app without one, a project the tool makes for it from the same template in its target directory (`target/kompoz/android/<package>/`): its application id is its `[package.metadata.kompoz]` id, its activity that id's `MainActivity`. It is built for the device's ABI and installed first: without Gradle or a JDK (the way `kompoz package android` builds it, from KompozR's prebuilt Android bridges) when the app has no Kotlin of its own beyond its empty activity and the bridges fit its KompozR, else with Gradle, the tool saying why; `--gradle` and `--no-gradle` choose, `--bridges <dir>` names the bridges. The way is chosen again at each install. After that, a change of the Rust (or of a `.kr` file of the Kotlin syntax) rebuilds the library alone with cargo-ndk, the way the Gradle build does, pushes it into the app's private files (`run-as`, so a debug build), and brings the app back through a process death: HOME (Android saves the activity's state), `am kill`, `am start`. `KompozActivity` loads the pushed library before the APK's one in a debuggable app; a release build never looks for it. A change of the app's Android project's own files (its Kotlin, manifest or resources) builds and installs the APK again, the same way; an install ends the app, so its state starts over then.

## In your own app

Nothing to add: `App::run`, `application` and `single_window_application` read these variables. The same variables work without `kompoz dev`: run your app with `KOMPOZ_STATE_FILE=state.bin` to keep its saved state across runs.
