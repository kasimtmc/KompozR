# Changelog

All notable changes to KompozR are recorded here, one entry per release, newest first. This project follows
[semantic versioning](https://semver.org/); dates are written in ISO form (YYYY-MM-DD).

## [Unreleased]

## [0.7.0] - 2026-12-31

### kompoz-file-icons: a disk image keeps its kind where the desktop's MIME database names it otherwise

- With kompoz-mime's `shared-mime-info` on, a type the desktop's database names otherwise than KompozR's table
  (shared MIME info 2.4's `application/vnd.efi.iso` for `application/x-iso9660-image`, `vnd.efi.img` for raw disk
  images) was `FileType::Unknown`: the table's names are now compared by their main names too.

### kompoz-archive builds on the web and 32-bit targets; `yield()` suspends again in Kotlin's syntax

- kompoz-archive's zstd decoder read a literals section's five-byte header (literals of 16 KiB and more) into a
  `usize` shifted by 32, which doesn't build where `usize` is 32 bits (wasm32: every web build with an archive
  library); it is read as a `u64` now. Its xxHash's stripe loop is the lanes' iterator (clippy's
  `needless_range_loop` on Rust 1.101).
- The Kotlin index left kotlinx's `yield()` (`kompoz_coroutines::r#yield`) out since it was cut to what a path from
  outside a crate reaches: a re-export of a raw identifier (`pub use executor::r#yield`) wasn't matched with its
  definition, so `yield()` in a coroutine was a plain call to a future never awaited. Raw identifiers are now read
  by their names in every `use`, and the index has `yield` again.
- `Cargo.lock` lists the codec libraries kompoz-media links (CI builds `--locked`); `xtask/api-breaks.txt`
  acknowledges the breaks cargo-semver-checks finds against 0.6.0 (fields, variants, a trait method, `Copy` and a
  discriminant) and drops the lines that acknowledged nothing.

### Windows paths in the thumbnail cache, the recent files list and the open-with lists (stage 21)

- kompoz-thumbnails' `file_uri` writes a Windows path as GLib does there (`C:\a b.png` is `file:///C:/a%20b.png`,
  its backslashes slashes): a thumbnail cache used on Windows names its thumbnails as GLib's apps would. It wrote
  `file://C:%5Ca%20b.png` before.
- kompoz-recent-files' XBEL list reads a Windows file URI back as its path (`file:///C:/a` is `C:\a`), where it gave
  `/C:/a`.
- kompoz-open-with names a desktop file in a subfolder by its path's parts, whatever the separator (`kde/kate.desktop`
  is `kde-kate.desktop` in its tests on Windows too).
- `read_shortcut` says that a shortcut's target, there when it was saved, comes back in its long names (the shell
  keeps it so: `RUNNER~1` comes back as `runneradmin`), and its Windows test expects that.
- The tests that assumed Linux's paths or a slow machine no longer do: filekit's path test reads Windows' separators,
  and its copy's progress is no longer expected to be told twice (a fast disk copies 3 MiB before the coroutine runs
  again; a unit test now shows deterministically that progress is told while the work goes on); the guide's file
  links example test reads a long line drawn wrapped; the composition player test plays until ten pictures are
  drawn, not for half a second.

### kompoz-media on Linux no longer panics when the ALAC or WavPack decoder is linked

- With `media-codecs-alac` or `media-codecs-wavpack` added, the Linux player panicked as GStreamer started ("index out
  of bounds" in its own sound elements' registration): their table had grown to six codecs while two of its lists kept
  four. Each element (sound and video) is now one entry holding its codec, names and caps, so the lists can't drift
  apart; the engine tests link every codec library, so each element's registration runs.

### The kompoz tool packages privileged helpers, D-Bus services and the queries' intents (stage 21)

- The kompoz tool (at the revision `xtask/kompoz-tool.toml` names) now writes `linux.privileged_helpers` and
  `linux.dbus_services` into its Linux packages: the helpers and one polkit policy in the .deb and .rpm
  (`/usr/libexec/<id>/`), the AUR package (`/usr/lib/<id>/`, Arch having no libexec) and the .tar.gz (`libexec/<id>/`,
  its policy made for `/usr/local`); the D-Bus service files in the same four, the Flatpak's of its own id's names
  (others owned with `--own-name`); none of either in the AppImage, and no helper in the Flatpak (said as they are
  made). Its `kompoz new --android` settings template has the showcase's `<queries>` block with `intents` and
  `providers`, and `package android --check` compares them too. Its Flatpak also asks for the sound server (`audio`,
  `media`, `mpv`), UDisks2 and `/run/media`, `/media` (`storage-volumes`) and the file manager's name
  (`file-manager-service`).
- kompoz-privileged's `helper_path` finds the program's prefix from `<prefix>/bin/<program>` and from the tool's
  `<prefix>/lib/<package>/<program>` (the program a link's target there), and the helper at
  `<prefix>/libexec/<id>/<name>` or, where only it is there, `<prefix>/lib/<id>/<name>`. kompoz-api-index's
  `App::polkit_policy_in(dir)` makes the policy for helpers in a folder of a distribution's own
  (`App::polkit_policy(prefix)` is it with `<prefix>/libexec/<id>`).
- Docs: the manifest reference, the guide's parts 10 and 13 and the limits say what each package gets and what is
  refused; the limits say that in a Flatpak the recent files, thumbnails and home trash are the sandbox's own and KDE's
  icon theme is read from the sandbox's configuration.
- Tests: `helper_path` at both prefixes and both folders, the policy at Arch's folder; the tool's own (package
  contents in temporary folders).

### Linux: input times and double click times a desktop gets wrong aren't followed (stage 21, upd-dblclick)

- Raf on Yurt in QEMU opened a folder on the third click: the host's touchpad taps reach the guest through QEMU's
  `virtio-tablet` timed as they arrive, the first tap's release (held back by the host's libinput) right before the
  second press, under Compose's 40 ms double tap minimum time. That time is lost before the guest's compositor, so
  it stays a limit (docs/limits.md, Linux); a mouse, a touchpad's physical click or a touchpad given to the guest
  are double clicks. Checked with Raf itself, headless on the Yurt desktop's settings (its own frame, no portal):
  its double clicks open folders.
- The Wayland and X11 platforms' clock for the window system's times (`EventClock`) no longer follows a clock that
  doesn't keep up: an event timed 0 (a compositor's for one it made up), or timed as the last one but read 50 ms
  or more after it (a clock that doesn't move: a double click's clicks at one time), is at the time it was read; one
  read a second or more later than the smallest delay seen (a clock gone back, or ahead once) places the rest from
  it, instead of every later event being held at one time.
- A desktop's double click time under 100 ms (no desktop's setting goes lower: a value misread) is taken as none
  told — the next source's (XSETTINGS, GSettings through the portal), else 400 ms; over 5 s it is 5 s.
- Tests: the clock's zero, stuck and jumping times; the pointer's buttons on the test's own compositor at its times
  or as read; the Yurt desktop's settings (not KDE, GSettings', a 4 ms value left out); a double click handed over
  late through the app core; a row composed again as it is pressed and selected (new callbacks each time) keeping
  its double click.

### A zip's MS-DOS times are local times (stage 21, s21-zipdostime)

- kompoz-archive's zip reader read an entry's MS-DOS date and time as UTC; APPNOTE keeps it in local time, so a zip
  with nothing else (Python's `zipfile`, most Windows zips) was unpacked with its times shifted by the local offset
  (Raf: written at 15:18 in Istanbul, unpacked at 18:18). Such a time is now read in this machine's local time of
  that date, summer time included (localtime_r's zone on Linux, Android and macOS; Windows' dynamic zone and its
  yearly rules; UTC on the web): a time the clocks showed twice is the earlier instant, one they skipped is moved
  later by the gap, as `java.time` resolves them. A UTC extra field is taken first: NTFS's, the extended timestamp
  (`UT`), and now Info-ZIP's older Unix field (`UX`, 0x5855); NTFS's modification time is found among its other
  attributes too.
- `create` writes a zip's MS-DOS times in local time beside the extended timestamp's UTC time (Info-ZIP's and
  7-Zip's way), so Python's `zipfile` and Windows' Explorer show the files' local time and the readers of `UT` the
  exact instant. The kompoz tool's reproducible `write::zip` now writes `UT` too; its MS-DOS fields keep the UTC
  calendar time, so its bytes stay the same on every host.
- Tests: Python-made zips read and unpacked in Europe/Istanbul and America/New_York (a child process per `TZ`,
  2015's and 2025's summer-time changes, the hour skipped and the one repeated), `UT`, NTFS and `UX` fields read as
  UTC, `create`'s zips read back by Python's `zipfile` and `zipinfo -T` with their local time.

### The Kotlin index: only what a path from outside a crate reaches is its API (stage 21, upd-ktunreach)

- `cargo xtask kotlin-index` no longer writes a private module's `pub` items that nothing re-exports (a platform
  backend's, a test module's) as names of the API: no free function, value, trait, type, constructor or package name
  of them is a candidate of the Kotlin syntax's names. kompoz-trash's private `recycle_info::parse` had made a bare
  `parse("# Notes…")` call it instead of kompoz-markdown's `parser::parse` (rustc's "cannot find function `parse`").
  What a crate exports is read from its sources (`pub use`s by name, renamed or by a glob, re-exported modules,
  through any chain of `use`s); a value of a type nothing names (a future a public function gives) keeps its
  members. The umbrella's table lost the picks and lines only those items had needed (`Effect`, `Layout`,
  `LocalFuture`, `MAX_SIZE`, `Sealed`, `Element`, `Kind`).

### Thumbnails, icon themes, privileged helpers, shortcuts, APKs and content requests (stage 21, s21-low)

- Seven new libraries, each its own feature of the umbrella and each with an availability query:
  `kompoz-thumbnails` (`thumbnails`): the freedesktop.org shared thumbnail cache on Linux — `find_thumbnail`
  (checked against the file's time and size; a removable disk's `.sh_thumbnails` too), `save_thumbnail` (a PNG with
  the standard's keys, written then renamed, mode 0600), `record_thumbnail_failure` and `has_thumbnail_failed`,
  `move_thumbnails`, `delete_thumbnails`, `set_thumbnail_cache`; `freedesktop::ThumbnailCache` over any folder.
- `kompoz-icon-theme` (`icon-theme`): the freedesktop.org Icon Theme Specification on Linux — `lookup_icon`,
  `lookup_first_icon`, `current_icon_theme` (KDE's `kdeglobals`, XSETTINGS, GNOME's setting through the portal,
  GTK's `settings.ini`), `installed_icon_themes`, `reload_icon_themes`; `file_type_icon` and `mime_type_icon` on
  Linux (by the shared MIME database's type), Windows (`SHGetFileInfo`) and macOS (NSWorkspace). With `open-with`,
  `AppIcon::resolved`. kompoz-platform-sys keeps the X11 desktop's XSETTINGS (`linux::xsettings`), read by
  kompoz-platform's X11 backend.
- `kompoz-privileged` (`privileged`): a helper of the app's run as root through polkit on Linux —
  `run_privileged_helper` (the helper at `helper_path`), `run_privileged`, `check_privileged_authorization`
  (CheckAuthorization on the system bus), `helper_action_id`; none inside a sandbox.
- `kompoz-shortcuts` (`shortcuts`): `request_pin_shortcut(ShortcutInfo)` and `remove_shortcut` — Android's
  ShortcutManager (a VIEW intent of the link to the launcher activity), a desktop entry on the Linux Desktop (the
  AppImage's or Flatpak's start where the app is one), a `.lnk` on the Windows Desktop (kompoz-file-links'
  `create_shortcut`); none on macOS.
- `kompoz-installer` (`installer`): `install_package(apk, InstallOptions, on_state)` through
  Android's PackageInstaller session (the install permission asked first, the system's confirmation, its statuses as
  `InstallState`s and `InstallError`s), `can_request_package_installs`. kompoz-updater's APK install is this library's
  now (its API unchanged; `REQUEST_INSTALL_PACKAGES` and the session's receiver moved with it).
- `kompoz-apk` (`apk`): `apk_info(path, icon_size)` — an APK's package name, label, version, SDK
  levels, permissions and icon (PackageManager's `getPackageArchiveInfo`) — and, with `installer` too, `install_apk`.
- `kompoz-content-picker` (`content-picker`): the app answering other apps' `GET_CONTENT` and `OPEN_DOCUMENT` on
  Android in an activity of its own process — `content_request()`, `finish_content_request(files)` (content URIs of
  KompozR's file provider granted to the asking app), `cancel_content_request()`.
- The manifest standard (kompoz-api-index): `linux.privileged_helpers` (`name`, `message`, `allow`), checked, with
  `App::linux_privileged_helpers`, `App::polkit_action_id` and `App::polkit_policy` (the polkit policy file).

### Gapless playlists, crossfades, Android's media session without AndroidX (stage 21, s21-gapless)

- A playlist's sound items join sample-exactly, each file's encoder delay and padding left out (LAME's and Xing's
  headers, MP4's edit lists and iTunSMPB, Ogg's pre-skip and last granule): on KompozR's own engine for every format
  its demuxers read (its sound feed goes on into the next item queued ahead; tested on FLAC, WAV, MP3, Ogg Vorbis,
  Opus, MP4 and Matroska files cut at samples no frame lines up with), on Android's MediaCodec engine for local
  items in one AAudio stream (MediaExtractor's `encoder-delay` and `encoder-padding`, dropped by KompozR rather than
  the decoder), and on Linux in GStreamer's playbin3 (`about-to-finish`; the item transition at its stream start).
  `GstEngine::new`'s audio sink may be a pipeline's description.
- `MediaPlaybackState.crossfade` (Kotlin's `crossfade`): `MediaCrossfade { duration_ms, curve }` (Kotlin's
  `MediaCrossfade(durationMs, curve = CrossfadeCurve.EQUAL_POWER)`), `CrossfadeCurve::EQUAL_POWER` and `LINEAR`,
  `MAX_CROSSFADE_MS`; off by default (gapless). KompozR's own engine mixes the two items' samples along the curve;
  elsewhere the player overlaps two sessions, their volumes faded. `PlaybackSession::set_crossfade` tells an engine.
- Android's media session without AndroidX: kompoz-media-session's own `:kompoz-media-session` module is now the
  framework's `android.media.session.MediaSession` with a `Notification.MediaStyle` notification, a `mediaPlayback`
  foreground service, headsets' and Bluetooth's buttons, the lock screen, metadata and artwork. Media3's session and
  browsable library move to `kompoz-media-session-media3` (`:kompoz-media-session-media3`), the `media3` feature of
  kompoz-media-session (the umbrella's `media-session-media3`; `media-exoplayer` turns it on with `media-control`).
  `is_media_session_available()` and `is_media_library_available()` say what the platform shows.
- Breaking: an app with `media-control` and without `media-exoplayer` gets the framework's session on Android, with
  no browsable library (Android Auto, Wear OS): it adds `media-session-media3` to keep Media3's. `PlaybackSession`
  gains `set_crossfade` (with a default).

### Output devices: listed, chosen, their changes heard; hi-res and bit-perfect output (stage 21, s21-audiodev)

- kompoz-audio: Android's `AudioManager` (`getDevices(GET_DEVICES_OUTPUTS)`, `registerAudioDeviceCallback` /
  `unregisterAudioDeviceCallback` with an `AudioDeviceCallback` — `onAudioDevicesAdded`, `onAudioDevicesRemoved`,
  KompozR's `onDefaultAudioDeviceChanged` —, `getAudioDevicesForAttributes`), `AudioDeviceInfo` (id, product name,
  type, address, rates, channel counts, encodings, KompozR's `isDefault`), `LocalAudioManager`,
  `rememberAudioOutputDevices()`, `listen_audio_devices`, `audio_device_changes`, `FakeAudioDevices` for tests.
- A track's output: `AudioTrack.setPreferredDevice`, `getPreferredDevice`, `getRoutedDevice`, KompozR's
  `output_format()` (the device's rate, the samples' encoding, exclusive, bit-perfect); `OutputConfig.device`,
  `encoding`, `device_rate`, `exclusive`, `bit_perfect`; `encode_samples`.
- Hi-res and bit-perfect output as Android 14 has it: `AudioMixerAttributes` (`MIXER_BEHAVIOR_DEFAULT`,
  `MIXER_BEHAVIOR_BIT_PERFECT`, `AudioMixerAttributes.Builder`), `AudioManager.getSupportedMixerAttributes`,
  `setPreferredMixerAttributes`, `getPreferredMixerAttributes`, `clearPreferredMixerAttributes` (a rate left
  unspecified: each stream's own). The availability query `AudioManager.supports(AudioOutputFeature)`: `DeviceList`,
  `DeviceSelection`, `DeviceChanges`, `NativeSampleRate`, `HighBitDepth`, `ExclusiveMode`, `BitPerfect`,
  `OutputPicker` (and `selectAudioOutput`, the web's picker).
- Each platform: Linux's sinks and their changes (PulseAudio's subscription, PipeWire's pulse server), a stream on a
  sink by name, PipeWire's `node.rate` asked for; Windows' render endpoints and `IMMNotificationClient`, an endpoint
  by id, exclusive (bit-perfect) streams of 16, 24 or 32-bit integers; macOS's devices and their property listeners,
  a HAL output unit on a chosen device, its nominal rate, hog mode and integer physical format; Android's devices
  (KompozAudioDevices, the new `:kompoz-audio` Gradle module), AAudio's `setDeviceId`, 16/24/32-bit and float
  streams, exclusive sharing, Android 14's mixer attributes; the web's `enumerateDevices`, `devicechange`,
  `AudioContext.setSinkId` and `selectAudioOutput`.
- The media players: `MediaPlaybackState.setPreferredAudioDevice` / `preferredAudioDevice` (Media3's names) and
  KompozR's `isAudioDeviceRouted`, `AudioPlayer`'s too: KompozR's own engine, GStreamer (its own `pulsesink`, moved),
  AVPlayer (`audioOutputDeviceUniqueID`), Android's MediaCodec engine (AAudio's device), ExoPlayer
  (`setPreferredAudioDevice`), the web's media element and context (`setSinkId`); Windows' Media Foundation player
  can't (a limit). `PlaybackSession::set_preferred_audio_device`; `SoundFeed::device`, `SoftwareSound::set_preferred_device`.
- With s21-gapless: a gapless playlist's next item plays on the preferred device (KompozR's own engine's feed, the
  MediaCodec engine's one AAudio stream, playbin3's pulsesink), a crossfade the player does itself opens the next
  item's session on it and moves both items, and a device chosen mid-playlist keeps the item queued and its join.
- Tests: the unit tests with `FakeAudioDevices`, `tests/audio_devices.rs` on a private PipeWire (`KOMPOZ_PRIVATE_PULSE=1`:
  listed, watched, a track moved to a sink, the graph at a 96 kHz stream's rate), the player contract's device test;
  the guide's "Output devices and hi-res output" (en, tr) and the limits.

### The desktop's file manager, "open terminal here", "set as wallpaper", the device kept awake (stage 21, s21-shell)

- Four new libraries, each its own feature of the umbrella and each with an availability query:
  `kompoz-file-manager-service` (`file-manager-service`): `FileManagerService(on_request)` (Kotlin's
  `FileManagerService(onRequest = …)`) and `serve_file_manager` serve `org.freedesktop.FileManager1` (`ShowFolders`,
  `ShowItems`, `ShowItemProperties`, Introspect, Ping) on the session bus, the requests heard on the UI thread as
  `FileManagerRequest`s; the name shared fairly (`replace_existing`, the service ending as another takes it); the
  D-Bus service file the bus starts the app by (`dbus_service_file`). Linux only.
- `kompoz-terminal` (`terminal`): `open_terminal(dir)`, `default_terminal()`, `is_terminal_available()`: Linux's
  xdg-terminal-exec, `$TERMINAL`, KDE's, GNOME's, Cinnamon's, MATE's, COSMIC's and Xfce's choice,
  `x-terminal-emulator`; Windows Terminal (`wt -d`) else the console; macOS Terminal.app.
- `kompoz-wallpaper` (`wallpaper`): `set_wallpaper(path, WallpaperTarget)` (`Desktop`, `LockScreen`, `Both`) and
  `is_wallpaper_target_supported(target)`: the desktop portal's `SetWallpaperFile`, Plasma's shell scripting and
  `kscreenlockerrc`, GSettings (GNOME, Cinnamon, MATE), COSMIC's configuration; IDesktopWallpaper and the lock
  screen's personalization settings on Windows; NSWorkspace on macOS; WallpaperManager on Android (`SET_WALLPAPER`).
- `kompoz-wake-lock` (`wake-lock`): `acquire_wake_lock(reason)` gives a `WakeLock` (released by `release()` or as it
  is dropped; a clone is the same lock), `is_wake_lock_available()`: logind's `Inhibit("sleep")` or the portal's
  `Inhibit`, a Windows power request, an IOKit assertion, Android's `PARTIAL_WAKE_LOCK` (`WAKE_LOCK`).
- The manifest standard (kompoz-api-index): `linux.dbus_services`, the D-Bus names the bus starts an app for, checked
  as bus names, `App::linux_dbus_services` and `manifest::dbus_service_file`.

### Our own lossless and DSD sound: ALAC, WavPack, Monkey's Audio, DSD; AIFF, CAF and their tags (stage 21, s21-decoders)

- KompozR's own decoders, in Rust, each a library of its own: `kompoz-alac` (16 to 32 bits, 1 to 8 channels),
  `kompoz-wavpack` (WavPack 4 and 5: every lossless mode, floats, a hybrid file's lossy part), `kompoz-ape` (Monkey's
  Audio 3.95 to 3.99, every level, 8 to 24 bits) and `kompoz-dsd` (DSD64 to DSD512 to PCM of 176.4/192 kHz or
  88.2/96 kHz through a linear-phase Kaiser-windowed multistage FIR of 120 dB, flat to ±0.001 dB); their codec
  libraries `kompoz-media-codec-alac`, `-wavpack`, `-ape`, `-dsd` (umbrella features `media-codecs-alac`,
  `-wavpack`, `-ape`, `-dsd`, in `media-codecs`). The lossless ones are bit-exact against ffmpeg's and `wvunpack`'s
  decodes.
- `SoundCodec::Alac`, `WavPack`, `Ape` and `Dsd`; KompozR's demuxer reads AIFF and AIFF-C (PCM, `sowt`, floats,
  μ-law, A-law), CAF (PCM, ALAC), WavPack's `.wv`, Monkey's Audio's `.ape`, DSF and DSDIFF files, ALAC in MP4 and
  Matroska, WavPack in Matroska (`Container::Aiff`, `Caf`, `WavPack`, `Ape`, `Dsf`, `Dff`;
  `demux::sound_container`). They play on KompozR's own engine wherever the platform's can't: Linux (its sound on
  kompoz-audio's PulseAudio output; ALAC and WavPack also as GStreamer elements), Windows, macOS, Android, the web.
- `kompoz-audio-tags` reads and writes WavPack's and Monkey's Audio's APEv2 tags, DSF's ID3v2 tag and DSDIFF's `ID3 `
  chunk (its `DIIN` title and artist read), and reads CAF's `info` chunk (`AudioFormat::WavPack`, `MonkeysAudio`,
  `Dsf`, `Dff`, `Caf`; `TagFormat::CafInfo`), with each format's length, rate, bits, channels and bitrate.
- Fuzz targets `alac`, `wavpack`, `ape` and `dsd` in the weekly `codecs` group.

### The composition player: a multitrack edit previewed as it is exported (stage 20, s21 multitrack part 2)

- `CompositionPlayer` (Media3's, with its `Builder`, `set_composition` / `set_composition_from`, `prepare`,
  `seek_to_millis`, `set_scrubbing_mode_enabled`, `experimental_redraw_last_frame`, `release`) plays a
  `Composition` through the export's own pipeline — its placement, layers, transitions, effects and sound mixing,
  the platform's decoders — and is a `VideoPlayerState` that `VideoPlayerSurface` shows;
  `remember_composition_player` keeps one for a composable. Android, Linux (GStreamer), Windows and macOS.
- A composition set again after an edit keeps the position and every decoder of the items that are the same media
  and clipping: effects, speed, volume, placement or transitions changed reopen none, and a colour change only
  draws the paused frame again. The sound is mixed again from the position where it changed.
- Pictures at most 720 high by default (`set_max_height`) at 30 fps (`set_frame_rate`, 15 on weak devices), always
  SDR; scrubbing shows key frames, its end the exact frame; the paused frame stays shown. Dropped pictures are
  counted in `stats()` and told by `CompositionPlayerListener::on_dropped_video_frames`; a media whose decoder can't
  be opened is left out and told by `on_media_left_out`, the preview going on.
- kompoz-media-engine: `SessionListener::on_media_info_changed` (`SessionEvent::MediaInfoChanged`) tells a state an
  open media's length or size changed, its position kept.
- Breaking: `FrameRenderer` gains `render_rgba` (a picture as RGBA, for the preview) and `Picture` a `scale` (drawn
  smaller than its layout); `SessionEvent` gains `MediaInfoChanged`.

### Recent files, files' modes and owners, links and shortcuts (stage 21, s21-fileextras)

- kompoz-recent-files, a new library (the umbrella's `recent-files`): `add_recent_file(path)` /
  `add_recent_file_with(path, RecentFileOptions)` (Kotlin's `addRecentFile`: MIME type, app name and exec, groups,
  private), `recent_files()` (`RecentFile`: path, MIME type, added/modified/visited, applications, groups),
  `remove_recent_file`, `clear_recent_files`, `is_recent_files_available(RecentFilesFeature)`; a
  `RecentFilesBackend` for `set_recent_files_backend`, `XbelFile` one. Linux: freedesktop.org's
  `recently-used.xbel`, written as GLib writes it, under the file's lock and renamed whole, other apps' data kept,
  at most 1000 files. Windows: `SHAddToRecentDocs` and the Recent folder. macOS: `NSDocumentController`'s list (the
  app's own). Android: the app's own XBEL list.
- kompoz-file-permissions, a new library (`file-permissions`): `permissions_of`, `owner_of` (names and ids; Windows'
  SIDs), `set_mode`, `set_read_only`, `set_owner(path, user, group)` by `Account::Id` or `Account::Name`,
  `user_name` / `group_name` / `user_id` / `group_id`, `mode_to_string`; `ModeEdit::parse` reads chmod's octal modes
  and symbolic clauses (`go-w`, `a+rX`); `change_permissions(path, PermissionChange, on_progress)` changes a file or
  a folder's tree on a background thread with its progress and a cancel, links not followed, a `ChangeReport` of
  what couldn't be. Windows: the read-only attribute for the mode, the security descriptor's owner.
- kompoz-file-links, a new library (`file-links`): `create_symbolic_link`, `read_link`, `link_kind` everywhere
  (Windows' unprivileged links under Developer Mode, `LinkError::NeedsDeveloperMode` without), Windows' junctions
  (`create_junction`) and `.lnk` shortcuts (`create_shortcut`, `read_shortcut`: target, arguments, working folder,
  icon, description), `is_link_available(LinkFeature)`.
- The prelude takes kompoz-file-permissions' `ModeEdit` and kompoz-file-links' `Shortcut` over Material's icons of
  those names (theirs are `Icons.Filled.ModeEdit`, `Icons.Filled.Shortcut`).

### kompoz-share: files and texts handed to the system's share sheet (stage 21, s21-share)

- A new library (the umbrella's `share`): `share(items, title)` (Kotlin's `share(items: List<ShareItem>, title:
  String? = null): Result<Unit>`) shares `ShareItem::File`s and `ShareItem::Text`s in their order, `share_files` and
  `share_text` its short forms, `is_share_available()` whether the platform has a sheet; `ShareError::{Unsupported,
  NotFound, Failed}`. A `ShareBackend` given to `set_share_backend` answers them on a platform of one's own or a test.
- Android: `ACTION_SEND` / `ACTION_SEND_MULTIPLE` through the system's chooser, each file a URI of KompozR's file
  provider (kompoz-platform's, no second one) with read permission and in the intent's `ClipData`, the files' common
  type. Windows: the window's `DataTransferManager` sheet (texts, files as `StorageFile`s, the request deferred).
  macOS: `NSSharingServicePicker` where the pointer is. Linux, the web and headless have none.

### kompoz-filekit: files as streams, copies with their progress, moves, renames and the media scanner (stage 21, s21-share)

- `PlatformFile::copy_to_with_progress` (Kotlin's `copyTo(destination, onProgress)`), `move_to`,
  `move_to_with_progress` and `rename` suspend, done on a worker thread; folders are copied and moved with what they
  hold. `copy_to` and `write` stream the bytes instead of reading them all into memory; `source()` and `sink(append)`
  read and write a file as a stream (`std::io::Read` / `Write`).
- Android: documents opened by their file descriptors (`openFileDescriptor`), and copied, moved and renamed by their
  provider where it supports it (`DocumentsContract.copyDocument`, `moveDocument`, `renameDocument`), streamed
  otherwise. What changes at a path is told to the media scanner (`MediaScannerConnection.scanFile`);
  `FileKit::scan_files` (Kotlin's `FileKit.scanFiles`) and `FileKit::is_media_scanner_available` for files written
  otherwise.
- Breaking: `ContentFiles` gains the `open`, `rename`, `copy`, `move_to` and `parent` hooks (and `Default`).
- xtask: `@Sample` names an object's function as Kotlin does (`FileKit.scanFiles`).

### kompoz-trash: the trash — files moved there, listed, restored, deleted for good; files cut on the clipboard (stage 21, s21-trash)

- A new library (the umbrella's `trash`): `move_to_trash(paths)`, `trashed_items()` (each a `TrashItem`: name,
  original path, deletion time, size, whether a folder), `restore_from_trash(item)` (`TrashError::AlreadyExists` where
  the place is taken, the item kept), `restore_from_trash_to(item, path)`, `delete_permanently(items)`,
  `empty_trash()`; Kotlin's `moveToTrash`, `trashedItems`, `restoreFromTrash`, `restoreFromTrashTo`,
  `deletePermanently`, `emptyTrash`. `is_trash_available(TrashFeature)` says which this platform does. Each suspends
  on a thread of its own and gives a `Result` of `TrashError`; a `TrashBackend` of an app's own (or a test's) answers
  them instead.
- Linux: the freedesktop.org Trash specification, as Raf's file manager has it: the home trash, a disk's
  `$topdir/.Trash/$uid` (its sticky bit and no link checked) or `$topdir/.Trash-$uid`, the percent-encoded
  `.trashinfo`, the `directorysizes` cache; public as `trash::freedesktop` (`FreedesktopTrash`, `trashes`,
  `move_to_trash`, `list`, `restore`, `restore_to`, `erase`, `empty`, `mount_points`). Windows: the Recycle Bin
  (`IFileOperation` with `FOFX_RECYCLEONDELETE`, the bin's folder and its `$I` files, `SHEmptyRecycleBinW`). macOS:
  `NSFileManager.trashItemAtURL` and `~/.Trash` (no "put back": `Restore` unavailable). Android: MediaStore's trashed
  media (Android 11 and later), each change confirmed by the user.
- Clipboard (kompoz-ui, kompoz-platform): files cut or copied — `ClipEntry::with_cut(true)` / Kotlin's
  `withCut(true)` marks an entry's files cut, `is_cut()` / `isCut` reads the app's or another app's mark: GNOME's
  `x-special/gnome-copied-files` `cut` and KDE's `application/x-kde-cutselection` on Linux, the Explorer's
  `Preferred DropEffect` on Windows (`GNOME_COPIED_FILES`, `KDE_CUT_SELECTION`, `PREFERRED_DROP_EFFECT`). macOS and
  Android have no such mark.
- kompoz-platform: `transfer::gnome_files(uris, cut)`, GNOME's list of files cut or copied (`gnome_copied_files`
  the copied one, as before).

### kompoz-intent: another app's activity started by an intent, or resolved without starting it (stage 21, s21-intent)

- A new library (the umbrella's `intent`; `broadcast` now brings it): Android's `Intent` moved here from
  kompoz-broadcast, which re-exports it with `IntentFilter` (its API kept: `kompoz_broadcast::Intent` is this one).
  The intent gains its data's type (`set_type`, `get_type`, `set_data_and_type`; `set_data_string` and `set_type`
  clear each other as Android's do), its component (`ComponentName`: `new`, `flatten_to_short_string`,
  `unflatten_from_string`; `set_component`, `set_class_name`, `for_component`), `Intent(action, uri)`
  (`with_action_and_data`), `add_flags` / `remove_flags`, `remove_category`, `put_extra(name, value)` of a string,
  `Int`, `Long`, `Boolean`, `Double`, an array of strings or a bundle (`IntentExtra`), and Android's common
  `ACTION_*`, `CATEGORY_*`, `EXTRA_*` and `FLAG_ACTIVITY_*` / `FLAG_GRANT_*` constants. `IntentFilter` gains data types
  (`add_data_type`, `has_data_type`, `count_data_types`), matched as Android's `IntentFilter.match` does.
- `start_activity(intent)` (and `context.start_activity(intent)`: `ContextActivities`) answers `StartActivityResult`
  (`Started`, `NoActivity`, `Unsupported`, `Failed`); `resolve_activity(intent)` answers `IntentResolution`
  (`Package(ComponentName)`, `Chooser`, `None`); `query_intent_activities(intent)` lists the `ResolvedActivity`s
  (component, label, default first); `is_start_activity_available()` is false on the desktops and the web. Android:
  `Context.startActivity` with `FLAG_ACTIVITY_NEW_TASK` (as `openUri` does), a `file:` URI given as a
  `KompozFileProvider` URI with read permission; `PackageManager.resolveActivity` / `queryIntentActivities` with
  `MATCH_DEFAULT_ONLY`, the chooser told from the default by whether the resolved activity is among those listed.
  The `:kompoz-intent` Gradle module (KompozIntents, KompozIntentWire) carries the intent's and the filter's records;
  `:kompoz-broadcast` builds on it, its intents now crossing with their type and component and its filters with
  their types. A test installs apps with `FakeActivities` / `FakeActivity`.
- The manifest standard's `[package.metadata.kompoz.android.queries]` gains `intents` (tables: `action` required,
  `scheme`, `host`, `mime_type`, `categories`) and `providers` (authorities), checked (`cargo xtask manifests
  --check`, `kompoz check`) and written by `manifest::App::android_manifest` into `<queries>` as `<intent>` and
  `<provider>` entries beside the `<package>`s; the showcase's Gradle settings write the same part with the same
  checks. The kompoz tool's own settings template (`kompoz new --android`) has the older block until its repository
  follows.
- Tests: the intent, its component and the filters' matching (unit), the wire against the Kotlin half's bytes
  (JUnit on the JVM, both modules), the guide's part 10 example ("Another app's screen started", Kotlin and Rust)
  over a test's apps, a Kotlin sample. Docs: the guide (EN, TR), the manifest reference, docs/limits.md (EN, TR).

### kompoz-open-with: "Open with" — the apps for a file, opening with one, the system's chooser, make default (stage 21, s21-openwith)

- A new library (the umbrella's `open-with`): `apps_for(path)` / `apps_for_mime_type(mime)` (Kotlin's `appsFor`,
  `appsForMimeType`) give the apps that open a file or a type as `AppInfo`s (id, name, `AppIcon`, `is_default`), the
  default first; `open_with(app_id, paths)` opens files with one, `choose_app_for(path)` shows the system's own
  chooser, `set_default_app(app_id, mime)` makes an app the default; `is_open_with_available(OpenWithFeature)` says
  which of the four this platform does. Each suspends on a thread of its own and gives a `Result` of `OpenWithError`.
- Linux: the `.desktop` files and `mimeapps.list` of every XDG location (the desktop's own lists, `Default`,
  `Added`, `Removed` associations, MIME parents and aliases through kompoz-mime's shared MIME database), entries
  hidden, `NoDisplay`, `OnlyShowIn` / `NotShowIn` and `TryExec` honoured, names localized; started from their `Exec`
  line (quoting, escapes, every field code), `Path` and `Terminal`, or over D-Bus where `DBusActivatable`; made default
  in the user's `mimeapps.list` as GLib does. Sandboxed (Flatpak, Snap): the portal's OpenURI `OpenFile` with `ask`.
  The `.desktop` reader and the associations are public (`desktop_entry`, `mimeapps`, `linux::DesktopApps`).
- Windows: `SHAssocEnumHandlers` (recommended handlers, their icons' pixels), `IAssocHandler::Invoke`,
  `SHOpenWithDialog`. macOS: NSWorkspace (`URLsForApplicationsToOpenURL`, `openURLs:withApplicationAtURL:`,
  `setDefaultApplicationAtURL:toOpenContentType:`) and an open panel of the apps. Android: `queryIntentActivities`
  of `ACTION_VIEW`, the chosen activity started with the file's `KompozFileProvider` URI and read permission (several
  through `ClipData`), `Intent.createChooser`.
- D-Bus (kompoz-platform-sys): file descriptors passed with messages (`NEGOTIATE_UNIX_FD`, `SCM_RIGHTS`):
  `Connection::passes_fds`, `send_with_fds`, `call_with_fds`, `take_fds`.

### kompoz-mime: the desktop's shared MIME database on Linux (stage 21, s21-openwith)

- The `shared-mime-info` feature (the umbrella's `mime-shared-mime-info`; Linux, no dependency, nothing on the
  other platforms): the XDG data directories' shared MIME info answers first — each one's `mime.cache`, else its
  `globs2` (weights, case-sensitive globs), `globs`, `magic` (priorities, ranges, masks, host-order words, nested
  matchlets), `aliases` and `subclasses`, merged with a higher directory's `__NOGLOBS__` / `__NOMAGIC__` taking a
  lower one's away —, read once. `guess_content_type_from_name` follows the database's globs (literal names, the
  longest suffix, the other patterns; weight, then length), `guess_content_type_from_bytes` its magic,
  `guess_content_type_from_file` GIO's `g_content_type_guess` (the bytes decide among a name's several types, a
  magic of priority 80 or more wins, devices, FIFOs and sockets their `inode/…` types); `canonical_mime_type`,
  `compare_mime_types` and `MimeTypeMap` take its other names and extensions. The table answers for the rest.
- New on every platform: `mime_type_parents`, `is_mime_type_a` (transitive, a pattern taken, the specification's
  `text/plain` and `application/octet-stream` rules where there is no database) and `uses_shared_mime_info`.

### Archives: listed like a folder, unpacked by a selection, made from files; xz and KompozR's own Zstandard (stage 21, s21-archive)

- kompoz-archive's formats are features of their own, off by default: `zip`, `tar`, `gz`, `xz`, `zst`, and `write`
  the writers; the umbrella's library `archive` (`archive-zip`, `archive-tar`, `archive-gz`, `archive-xz`,
  `archive-zst`, `archive-write`). `Format::is_available` / `can_create` say what a build reads and writes. The updater
  builds `tar` and `gz` on Linux, `zip` on Windows and macOS, nothing else.
- `Archive::open` opens a zip, a tar, a `.tar.gz` / `.tar.xz` / `.tar.zst` or a single `.gz` / `.xz` / `.zst` by its
  first bytes; `entries`, `list(folder)` (the folders its paths imply added), `entry`, `size_of`, `read_file`,
  `copy_file`. `extract(selection, into, options, observer)` unpacks one entry, a selection or all of it: a selected
  entry under its own name (or its whole path), each name taken asked about (`Replace`, `Skip`, `KeepBoth` under a
  free "name (2)", `Merge`, for one or for all), each entry's error answered `Retry`, `Skip` or `Abort`, progress
  told and cancelling asked between pieces, a file written under a hidden part name and renamed when whole.
- `create(sources, target, format, options, observer)` makes a zip (Unix modes, links, Info-ZIP's times, zip64 where
  needed), a tar (ustar, pax), a `.tar.gz` / `.tar.xz` / `.tar.zst` or a single compressed file from files and
  folders, the same way: part file, free name where the target was taken, retry/skip/abort on a file that can't be
  read. The `ops` types (`Progress`, `Conflict`, `Answer`, `Decision`, `ErrorAnswer`, `Observer`, `Failure`,
  `Report`, `free_name`, `part_name`) are Raf's.
- xz: KompozR's own container (checks, index, padding, a dictionary limit) over lzma-rust2's LZMA2, delta and BCJ
  filters (pure Rust); its SHA-256 kompoz-crypto's. Zstandard: KompozR's own decoder and encoder (RFC 8878), its
  levels 1 to 9 within about 6 % of the reference zstd at 1 and 3 and smaller than `zstd -9` at 9. Both have fuzz
  targets (`cargo xtask fuzz run --group archive`).
- Safety: the zip reader reads from the file (positional reads) and refuses entries that share their data; `Limits`
  holds the size unpacked, the entries and the window or dictionary; a link is checked where it lands when a
  selection is unpacked.
- Breaking: `kompoz-archive` has no format without its feature (a dependent names `zip`, `tar`, `gz`…); `ZipReader`
  reads from its file (`ZipReader::open`), `ZipReader::reader` streams an entry. Kotlin: `import dev.kompozr.archive.*`.

### Storage volumes: mount, unmount, eject and unlock (stage 21, s21-udisks)

- `StorageManager` (kompoz-storage-volumes) mounts, unmounts, ejects and unlocks: `mount(volume)` gives where its
  files are, `unmount(volume)`, `eject(volume)` ("safely remove": every volume on the drive unmounted, an encrypted
  one locked, then the medium ejected or the drive powered off) and `unlock(volume, passphrase)` giving the volume
  it opens; suspend functions, each on a thread of its own (the user's authentication may take a while). Their
  `StorageVolumeError` tells the failures apart: `Busy` with its `StorageVolumeProcess`es (pid, name, command line),
  `NotAuthorized`, `Cancelled`, `NotSupported`, `Locked`, `WrongPassphrase`, `NotFound`, `Failed`. A volume's
  `actions` (`can(StorageVolumeAction)`) say what can be done to it now, `supports(action)` what the platform can do;
  `StorageVolumeState::Locked` is an encrypted volume not unlocked. `FakeStorageVolumes` does the actions as a
  platform would (`set_passphrase`, `fail_next`, `actions_done`).
- Linux: through UDisks2 on the system bus (`Filesystem.Mount`/`Unmount`, `Encrypted.Unlock`/`Lock`,
  `Drive.Eject`/`PowerOff`, polkit's interactive authentication allowed: the message's flag and
  `auth.no_user_interaction` false); the drives not mounted and the locked encrypted volumes are listed, UDisks2's
  signals heard as changes; a busy volume's processes read from `/proc` as GIO does; a mounted volume without a UUID
  is named by its device (as UDisks2's unmounted one is). The core's D-Bus client has the system bus
  (`system_bus_address`, `Connection::system`; kompoz-authentication uses it). Tested against a UDisks2 of the
  test's own on a private dbus-daemon.
- Windows: a removable drive's volume unmounted (locked, dismounted, its medium ejected) and its device ejected
  (`CM_Request_Device_EjectW`, its veto told apart); a disc's tray ejected. macOS: unmount and eject through
  NSFileManager (the dissenting process named), mount of the disks DiskArbitration has that aren't mounted. Android:
  not supported (the system mounts). Compiled for both targets here, not tried on a real PC or Mac.
- Breaking: `StorageVolume` has the field `actions`, `StorageVolumeState` the variant `Locked`.

### The media transformer: several video tracks, gaps, transitions and fades (stage 20, s21 multitrack part 1)

- Every video sequence of a `Composition` is a layer of the exported picture: sequence 0 on top, as Media3's
  `DefaultVideoCompositor` draws them. `Composition::Builder::set_video_compositor_settings` takes Media3's
  `VideoCompositorSettings` (`output_size`, `overlay_settings` giving a `StaticOverlaySettings`), the default
  Media3's; KompozR's `TrackLayout` / `TrackPlacement` place each track in a rectangle of the picture (fit or crop,
  clipped, an alpha, hidden). `input_id` counts the video sequences only; a hidden track opens no video decoder.
  Each item's decoder is opened only while the item is on screen.
- Gaps (`EditedMediaItemSequence::Builder::add_gap`, Media3's), `EditedMediaItemSequence::from_timeline` (starts in
  the output's time, about one frame of tolerance), transitions (`EditedMediaItem::Builder::set_transition_in` /
  `set_transition_out`: crossfade, fade to black, slides left and right; between the items of a track, or against
  the layers under one after a gap), the sound crossfaded with equal power.
- `Composition::Builder::set_frame_rate`: several tracks, a gap or a transition are drawn on the composition's
  clock (by default the first video's rate, 60 at most); one plain video sequence keeps its source's frames and
  times as before. The composition's effects are drawn once over the composited picture.
- Audio: Media3's `GainProcessor` with `DefaultGainProvider` (`addFadeAt`, the linear and equal-power fades, an
  app's `FadeProvider`), `AudioProcessor.StreamMetadata` and `flush(streamMetadata)`;
  `EditedMediaItemSequence::Builder::set_audio_fade_out_at_end` fades a looping sequence out at the composition's
  end. `SingleColorLut::from_values` makes a LUT from its colours; a LUT's clones share one table and one texture.
- Breaking: the export's `FrameRenderer::render` takes a `Picture` (its layers, the composition's effects) instead
  of one frame; `GpuFrames::render_frame` draws one frame as `render` did.

### The Kotlin syntax: nested classes' names by Kotlin's scopes (stage 20, updater ktscope)

- A nested class's own name hides every other type of that name in its outer class and in what that holds, as
  Kotlin's scopes order them (a type parameter, then the class's nested classes and its supertypes', then each outer
  class's, before the file's top level and every import): `interface Filter { fun keep(e: Entry): Boolean }` in
  `class Catalog { data class Entry(…) }` takes a `Catalog.Entry` though kompoz-archive's index has an `Entry`.
  The names of signatures are bound where they are written, so an object expression's override and a subclass
  elsewhere in the file read them the same (`object : Catalog.Filter { override fun keep(e: Catalog.Entry) … }`
  no longer met the library's `Entry` in the interface's signature and failed to compile). The innermost class's
  nested name is the one taken: two classes nesting an `Entry` each see their own, in types and in calls
  (`Entry(n)`), no longer whichever was declared first. Outside its classes `Entry` is the imported library's, by
  its path (`::kompoz::archive::Entry`), no longer the bare name a nested class of the file held back.
  kompoz-kotlin's `ast::TypeSegment` has the nested class a name is bound to (`nested`, `TypeSegment::new`).

### `cargo xtask tool install` offline (stage 20, updater toolinst)

- `cargo xtask tool install | test` take the pinned kompoz tool from a local clone of its repository with no
  network: `--from <checkout>`, or offline (`--offline`, cargo's `CARGO_NET_OFFLINE=true`) the tool's source
  checkout (`KOMPOZ_TOOL_SOURCE`, else `kompoz-tool` beside KompozR's main checkout). The pinned revision is fetched
  from it into `target/kompoz-tool-source`, the clone's working tree left alone, and installed (`cargo install
  --path`) or tested from there. Offline with no clone, or one without the revision, is an error saying what to
  give; online without `--from` both work as before.

### Small fixes: macOS's upload progress, Java hex floats, alignments' biases, the semantics sort (stage 20, updater small2)

- kompoz-net on macOS: a body's upload progress ends at the whole body when the answer's head comes, as on the other
  systems. `NSURLSession` tells what it sent only now and then (a fast local upload could end with no progress at
  all, the flake of `streamed_bodies_and_progress`); a body handed over in full whose answer isn't a refusal (a
  status under 400) is told as sent.
- Java's hexadecimal floats (`toDouble()`, `toFloat()`, NavType's float and double, read since stage 20): an exponent
  past a double's range that the digits bring back (`0x0.000…1p1200004`) reads as Java reads it, no longer capped
  at 2^20 before the digits moved it.
- The other alignments written as Compose writes them, as `Alignment`'s already were (`Horizontal(bias=-1.0)`): a
  spaced arrangement is `Arrangement#spacedAligned(8.0.dp, Horizontal(bias=-1.0))` (its space as Kotlin writes a
  `Dp`, `null` for no alignment), no longer `8.dp` and `Some(Horizontal(…))`; `LineHeightStyle` and its
  `Alignment`, `Trim` and `Mode` are Compose's `toString()` (`LineHeightStyle.Alignment(topPercentage = 0.25)`,
  `LineHeightStyle.Mode.Fixed`), both as `Debug` and as the Kotlin syntax's text (`"$mode"`).

### Linux: stable file-watch tests (stage 20, updater linux)

- kompoz-platform's library tests no longer flake under load: the time zone's and kdeglobals' watch tests wait on
  the change they are told of (a channel, bounded at a minute) instead of polling for 5 s, and every test that
  writes files has a directory of its own, unique within a run and across runs and removed when it ends, also when
  it fails (pid-named directories are gone).
- Wayland: a stylus (and a tablet's mouse or finger) moves a window by KompozR's title bar, and the resizes and the
  window menu the window asks for go by it too: its touch's serial (tablet-v2's down) is the press
  `xdg_toplevel.move` goes by, as the pointer's button's and a finger's are, and the app is told it was lifted as
  the window manager takes it. Tested on
  a fake compositor of the test's own (the protocol's tablet events, the move's request read back); the limit is
  gone.
- The Kotlin Counter (examples/counter-kotlin) has an X11 display test, as the Rust Counter's: in a real window
  (Xvfb in CI), clicked, resized and quit by the script, no validation errors, its shots before and after the click
  the Rust Counter's drawn headless on the same device, pixel for pixel.
- A window hidden to the tray and shown again (`Window(visible = …)` driven by a kompoz-tray icon's menu) is tested
  on real X11 and Wayland displays: the test plays the desktop's tray on a D-Bus of its own (the
  StatusNotifierWatcher, and the host clicking the menu's items over dbusmenu) and hides and shows the window three
  times — its X window or Wayland toplevel gone, then back with a frame of it presented (green on the screen where
  ImageMagick's `import` can read it back), its content's state kept — and ends the app from the menu.

### The Kotlin syntax's `@Serializable` classes on kompoz-json's typed JSON (stage 20, updater serial)

- A `@Serializable` data class, plain final class or value class, an `object` or `data object`, a sealed class or
  interface, and every enum class are kompoz-json's `Serializable`, written as kotlinx writes them: `Json.encodeToString
  (value)`, `Json.decodeFromString<T>(text)`, `Json { … }`'s settings and Ktor's `body<T>()` give kotlinx's text byte
  for byte (each property under its Kotlin name or `@SerialName`, defaults left out unless `encodeDefaults` or
  `@EncodeDefault`, `@Transient` not written, `@JsonNames`, `@JsonIgnoreUnknownKeys`, a sealed case's discriminator
  its `@SerialName` or qualified name, `@JsonClassDiscriminator`, floats as Kotlin writes them), and a value read back
  is made by its constructor. A class is written through a hidden class of its constructor's properties in the
  umbrella crate's `__kotlin_json!` (nothing without `json`); an enum and a sealed class derive it on their enum.
  The data classes' derive of K1 (fields' attributes on the struct itself) is gone. `Saveable` stays what
  `rememberSaveable` and the typed routes take; a `@Transient` property isn't saved either
  (`#[saveable(skip, default = …)]` reads it as its default). A data class whose properties a route's argument can't
  be (a map, a set, an enum class, a class of the crate's, a `var`, a base class's part) is `Saveable` without a typed
  route, as a plain class with a default value is a route's value only; a sealed interface is `Saveable` as a sealed
  class is, a plain class is read back through its constructor with every property given, and kompoz-runtime's
  `KtSet` and `KtMap` are `Saveable` (in their order).
- kompoz-json: `#[kotlin_floats]` on a type writes its value's floats as Kotlin does (`1.0E16`); Kotlin's `KtSet`,
  `KtMap`, `MutableList`, `MutableSet` and `MutableMap` are `Serializable` (in their order).
- `Json.decodeFromString<User>(text)` is kompoz-json's method, no longer typed as kompoz-webview's function of that
  name.
- Tested with a Kotlin file compiled and run (`kotlin_serializable`), each text the one kotlinx.serialization-json
  1.11.0 writes for the same file on the JVM, and a golden (`serializable.file`). The limits keep what isn't there:
  `SerializersModule` (open polymorphism, contextual serializers), a body's stored properties, a base class with
  state, generic classes, `X.serializer()` as a JSON serializer.

### Small fixes from the 0.6.0 docs sweep and CI (stage 20, updater)

- A library's or a tool's manifest without `core` is told to declare the core it works with as the current core's
  version (kompoz-api-index's own, the workspace's), no longer a fixed "0.3.0".
- kompoz-av1 decodes on threads in the web's threaded decoding module (`kompoz web build --threads`, a cross-origin
  isolated page), as the guide and the limits said it does: `Av1DecoderSettings::threads` was held to 1 on every
  wasm32 build, and is now only in the app's own module (no shared memory, no threads).
- kompoz-coroutines: `Channel::CONFLATED`, and the factory `Channel(capacity, on_buffer_overflow)` (and
  `Channel::new`) as kotlinx's: `CONFLATED` is the latest element alone (with `SUSPEND` only: another overflow panics
  as kotlinx's requirement), a rendezvous channel that doesn't suspend buffers one. The capacities (`RENDEZVOUS`,
  `BUFFERED`, `UNLIMITED`, `CONFLATED`) are the companion's, of no element type: `Channel::BUFFERED`, as Kotlin's
  `Channel.BUFFERED` (Kotlin's syntax names them so; `Channel::<T>::BUFFERED` is no longer written). The Kotlin
  syntax's snackbar samples have `ScaffoldWithCoroutinesSnackbar` whole (`Channel<Int>(Channel.CONFLATED)`), and the
  limit is gone.
- KompozWebSocket out of kompoz-net's Gradle module: an Android app that fetches without WebSockets (network images,
  the media libraries) no longer ships it. It is the module of a core crate of its own, kompoz-net-websocket
  (`:kompoz-net-websocket`, package `dev.kompozr.net.websocket`, no Rust), which kompoz-net's `websocket` feature
  brings on Android (kompoz-http has it); an app's Gradle settings and the kompoz tool include it as they include any
  crate's module, from the app's graph.

### Hyphenation patterns: paragraphs laid out with them tested (stage 20, updater hyphenation)

- `kompoz-hyphenation-patterns` tests a paragraph laid out with its own linked patterns, as an app's text is:
  `Hyphens.Auto` breaks American English and Turkish words at their TeX points with a hyphen drawn there, with the
  simple and the paragraph strategies; `Hyphens.None`, Hungarian (left out of the crate) and a tag of no language
  break between words only; each language's fewest letters before and after a point are kept (two and three in
  American English, two and two in Turkish). No behaviour changed.

### `retain { }` per Navigation 3 entry (stage 20, updater retain)

- kompoz-navigation3: `RetainedValuesStoreNavEntryDecorator(registry)` and
  `rememberRetainedValuesStoreNavEntryDecorator(registry = retainRetainedValuesStoreRegistry())` (Rust:
  `remember_retained_values_store_nav_entry_decorator`), the decorator of Navigation 3's documented retain recipe,
  come with KompozR: each entry's content in its registry's store of its content key, so what it `retain`s is kept
  while another entry is above it and given back, the same object, when it is shown again; the store cleared (its
  values retired) when the entry is popped, so an entry pushed again retains new values, and every store retired with
  the registry when the display goes for good. Sample `RetainedValuesStoreNavEntryDecoratorSample` in
  `samples/nav_display.kr`; the guide's state and navigation chapters say it. Navigation 2's `NavHost` installs no
  store (as in Compose), and no platform a root store: KompozR's Android activity keeps its composition across
  configuration changes and recreations (limits, "Runtime", now said on purpose).

### `kompoz` versioned apart from the core, as Compose's BOM, and the deprecation process enforced (stage 20, updater versioning)

- The umbrella `kompoz` is the tested set: its version is the set's number and the release's tag (`v<kompoz's
  version>`), no longer the core's. The core's crates keep one shared version and move together, each library keeps
  its own; a library's breaking change moves that library, what depends on it and `kompoz`, not the core nor the
  other libraries. `kompoz`'s manifest says `part = "umbrella"` (kompoz-api-index's `compat::Part::Umbrella`) and has
  its own version; it declares no `core`.
- `cargo xtask versions --propose` has `kompoz` as a unit of its own, taking the largest step of the release (the
  core no longer takes a patch for the set), and ends its table with the count of units per step: against v0.6.0 the
  unchanged libraries are no longer moved. `--set kompoz <version>` sets the set's number.
- The tested set's format 2 (`kompoz-set 2`: the umbrella's record has the part `umbrella`); format 1 (KompozR 0.3.0
  to 0.6.0) is still read, a newer one refused with "update the tool". The matrix has the umbrella's row of each set
  (its version with the set's core), how the tools tell the core of a `kompoz` version: kompoz-lsp's checks and quick
  fixes of an app's `Cargo.toml` take the core of the set `kompoz` asks for and set `kompoz` to the set of the core
  they raise to; `compat::graph` finds the registry's `kompoz-<version>` whose set is of the app's core, and no
  longer lists the umbrella as an undeclared library. The catalog's heading has the core's and the set's versions,
  the release's notes the core's from the set, and the release fails where its tag isn't the set's number.
- The deprecation process, as Compose's, enforced: `cargo xtask api` and `semver` allow a break (removed, gated or
  changed) of a path deprecated in the base release — counted as "deprecated in the release and removed or
  changed" —, and fail on any other unless `xtask/api-breaks.txt` acknowledges it with why; an acknowledgement's
  pattern names at least one segment (wildcards alone would let every break through). `--propose` counts the paths
  deprecated since the base as a minor step and says a deprecated path's removal as the breaking step it is.
  CONTRIBUTING ("Deprecation, then removal") and the guide's "Versions and compatibility" say the process.

### Each package's own version from 0.7.0, and CI by change (stage 20, updater versioning)

- A release gives a new version only to what changed since the last one, each by its own semantic step; the rest keep
  theirs (PLAN's versioning principle, applied from 0.7.0). `cargo xtask versions --propose [--base <tag>] [--write]`
  says which and how: each unit (the core, each library, each crate of no library, kompoz-lsp) changed since the last
  `v*` tag — its files (not its tests, benches and examples), what it reads of another package's folder, the
  workspace keys it inherits —, its step from `cargo xtask api`'s and `semver`'s comparison (new public paths: minor;
  a break: major, Cargo's 0.x rule), the dependents of a break, the core's patch for the set, and the libraries whose
  `core` no longer takes the core's proposed version; `--write` sets the table through `--set`. A release's tag stays
  `v<the core's version>`, the set's number: each package's version is in `kompoz-set.txt`, in the catalog's new
  Version column and in the release's notes.
- CI runs a change's jobs on branches, pull requests and merges to main (a push to main against main before it, a run
  by hand by default; `selection=full` by hand before a release); the full CI runs then, on a weekly schedule
  (Saturday, with the platforms' packages and the JetBrains plugin), on a tag and when the toolchain changes. The
  toolchain is pinned: `ci.yml`'s `RUST_STABLE` (1.101.0) and `RUST_NIGHTLY` for every job, `release.yml` the same;
  `cargo xtask affected` runs everything when a pin changes and says so, `affected --check` holds every toolchain
  step to the pins and one nightly everywhere, and the `changes` job notes a newer stable Rust.

### The updater's work out of an app's default build; macOS's HTTP and the tests on every system (stage 20, updater CI)

- An app without the updater or kompoz-http builds no cryptography again (kompoz-crypto had come into every app's
  build, 107 crates for the counter): the core's WebSockets are a feature, `websocket` (now kompoz-net's, below;
  kompoz-http enables it), and kompoz-api-index's SHA-256 and signify (`bridges`, `manifest::signify_public_key`, the
  deprecated `sha256`) its feature `crypto` — the xtask's, the kompoz tool's, and the macros' where an app has the
  updater (kompoz-macros' `updates`, which the umbrella's `updater` and kompoz-updater turn on). kompoz-updater builds
  kompoz-archive only where it unpacks one (Linux, Windows, macOS).
- The core HTTP layer and the WebSockets are a core crate of their own, `kompoz-net`, which only an app that fetches
  builds and ships: they were in kompoz-platform-sys, where the image loader's default client linked all of them into
  every app (the Counter's Android APK carried 48 KB of their Rust and KompozHttp, KompozHttpEngine and
  KompozWebSocket, 50 KB of classes, over its budget with rustc 1.101's own growth: CI +3.07% and +3.17% against
  3%). `kompoz_net::http` (`http_execute`, `http_collect`, `platform_http_features`, the image loader's
  `platform_http_get`) and `kompoz_net::websocket` (feature `websocket`) over libcurl, WinHTTP, `NSURLSession` and,
  on Android, the module `:kompoz-net` (package `dev.kompozr.net`: KompozHttp, KompozHttpEngine, KompozWebSocket)
  out of the core's Gradle module; libcurl is kompoz-net's system library. kompoz-net registers itself as a library:
  it gives the image loader its client as the platform registers its libraries (kompoz-platform-sys's `http` keeps
  only that hook — `http_get`, `set_http_client` over the new `set_platform_http_client`, `stopping` — and an app's
  own client stands over kompoz-net's), and finds its classes in `JNI_OnLoad`. kompoz-http, kompoz-media and
  kompoz-media-session (Android) depend on it, and kompoz-coil brings it for its http(s) models (anchored with
  `link_libraries!`; not on the web, whose browser fetches); an app that fetches nothing has no http(s) image loading.
  The android-packages scheme names a core crate outside the umbrella's table as a library's (`dev.kompozr.net`).
  `kompoz_platform::{linux::curl, windows::http}` are gone with them.
- macOS: a response's reason is the code's standard one (`NSURLSession` gives none; it was the system's localized
  words, "no error" for a 200), a session's timeout is the socket timeout, connected or not, and `Set-Cookie`
  headers, which the session's dictionary joins with commas, are split back into one header per cookie;
  NSURLSession's sniff of a body's type, which holds the first 512 bytes back, its own `permessage-deflate` offer,
  and a WebSocket close that ends the connection as its close frame goes are in the limits. The WebSocket tests read
  what their servers saw once the server is done with the connection (no fixed waits).
- macOS: a request's upload progress is told (`didSendBodyData`, which `NSURLSession` tells only for an upload task):
  a request with a body is an upload task, of its bytes or streamed, its bound stream handed over when the session
  asks for it (`needNewBodyStream`); the progress is the task's count of bytes sent (`countOfBytesSent`, read as the
  exchange goes too: the session tells its delegate only now and then, and a small body sent fast may go without a
  word). The HTTP test's big download comes in paced parts, so that it shows a body handed over as it arrives.
  kompoz-http's web WebSocket and `fetch` code keeps its state in KompozR's own
  `thread_local!` (`kompoz_runtime::tls`), as all KompozR's code does.
- Windows: a WebSocket's close with no reason is sent (WinHTTP was given an empty reason by a dangling pointer, and
  a refused close now fails instead of waiting for an answer that can't come). A server breaking the frames, which
  WinHTTP checks itself (`ERROR_WINHTTP_INVALID_SERVER_RESPONSE`, a text's bad UTF-8 among them), fails the
  connection as a broken protocol (`WsError::Protocol`), not as a connection lost.
- kompoz-updater's tests run on Windows too: the restart's program is the test program itself (no `/bin/sh`), the
  Linux rows' paths are read as Linux's on any host. Clippy 1.101's `unnecessary_box_pin` in kompoz-http's tests.

### The Kotlin syntax: Ktor's fields, blocks' receivers and builders (stage 20, updater K4)

- A name several crates' types have means, for its members, the type the file's imports say (by name, then its
  wildcards, then the prelude's pick), as it already did for the type itself: kompoz-http's `Cookie` with `import
  io.ktor.http.*` reads its public fields `cookie.name` and `cookie.value` (and `cookies.map { it.name }`) as fields,
  where the web view's `Cookie` getters of those names were called before and didn't compile. A field the same
  type's getter shadows is that crate's own only.
- A public field of an API struct is written where it is a field of the object a block is lent mutably, which a write
  reaches as Kotlin's does: `maxRetries = 3` and `maxRetries += 2` in `install(HttpRequestRetry) { }`, `method = …`
  and `url.encodedPath = …` in a request's block, `host = …` in `defaultRequest { url { } }`; elsewhere it is still read
  only (a copied value). An integer of another type assigned to a place (`maxFrameSize = 1L shl 20`, a `u64`) is
  converted as a call's argument is.
- `cargo xtask kotlin-index` expands a file's own `macro_rules!` of several identifiers and literals
  (`string_values!(Parameters, ParametersBuilder, false)`): kompoz-http's `Parameters`, `Headers` and their builders
  have their members in the index, so `parameters { append("a", "1") }` and `headers { append(…) }` call the
  builder's (a `headers { }` inside `formData { }` appended to the form's builder before); Compose's
  `HorizontalRuler`/`VerticalRuler` members and two Vico models' supertypes, which macros make too, are indexed.
- A doc line's Kotlin function type says whether a lambda has a receiver where Rust's closure takes what the Kotlin
  lambda has: Ktor's `webSocket`, `ws`, `wss` and `sse` blocks have their session as their receiver (`send(…)`,
  `incoming`), `refreshTokens { }` its `RefreshTokensParams` (`oldTokens`), and `sendWithoutRequest { request -> … }`
  its request as a parameter; FlexBox's `alignItems { it… }` and `alignSelf { it… }` their `Measured` as a parameter
  too, as Compose's. kompoz-http's samples and the guide's HTTP examples (en, tr) write the session and the refresh's
  parameters as Ktor's receivers now, not as the blocks' parameters.
- An implicit receiver's public field is read as the field (`incoming` of a session, `oldTokens` of the refresh's
  parameters); a call of an implicit receiver's member throwing a Kotlin exception has its value's type, as the call on
  `this` written has (`typed<Price>(event).data` in an SSE block).
- An API enum's variant holding values is made by its enum's path, its values a call's arguments
  (`send(Frame.Text("hi"))`), and matched by it (`is Frame.Text`).
- kompoz-http: `defaultRequest { url { … } }` (Kotlin's `url(block)`), `install(SSE)` without a block (the plugin's
  configuration defaults to `{}`), `submitForm`'s `encodeInQuery` defaults to `false`.

### The Kotlin syntax: a file's imports are its own, in a module of several files (stage 20, updater K3)

- A type a file imports from another crate than the prelude's of its name (`import io.ktor.http.*`'s `ContentType`
  and `Cookie`, kompoz-http's; `import dev.kompozr.media.engine.RepeatMode`) is written by its path in the generated
  Rust (`::kompoz::http::ContentType`; by the public module the crate has it in, `::kompoz::http::plugins::cookies::
  Cookie`, which the crate's root doesn't have), not by a `use` of the file's: any number of `kompoz_file!`s in one Rust
  module may import the same names (two Ktor files of one module were "defined multiple times" before), and the
  import no longer changes what the name means in the module's other files. kompoz-http's samples compile in one
  module again, as `cargo xtask kotlin-index` writes `kotlin_samples.rs`.

### The updater's and kompoz-http's guide, limits and wiring; signed releases (stage 20, updater U7)

- The guide's parts 16 (HTTP: Ktor's client, its plugins, cookies and bearer tokens, WebSockets, server-sent events,
  the engines and `MockEngine` in tests) and 17 (app updates: the manifest's `[package.metadata.kompoz.updates]`,
  `appUpdates()`, the manager, each kind of install, the card, restarts, signed releases), in English and Turkish,
  each example in Kotlin's syntax and in Rust, compiled and run by the guide's tests against `MockEngine`.
- The Kotlin syntax calls the app crate's own macros through one table of the front end: `appUpdates()` is
  `app_updates!()`, `appId()` `app_id!()`, `appIcon()` `app_icon!()`; a name the file declares itself keeps its
  meaning. Ktor's `HttpClient(engine) { … }` is written in Kotlin (`HttpClient::with_shared_engine`), and the
  manager's `config` is public. A `when` whose subject isn't a local (`when (update.state)`) matches an API enum's
  variant by its `is` (`is AppUpdateState.Available`), as a local's `when` and `x is T` did.
- kompoz-http's Kotlin samples of its cookies and auth, WebSockets and SSE; the WebSocket and SSE session builders are
  awaited in Kotlin, and the configs' fields Kotlin writes have setters.
- kompoz-media-session's artwork provider downloads through the core HTTP layer (its own `HttpURLConnection` is gone).
- KompozR's release workflow signs `SHA256SUMS` with the release key (`kompoz release sign`, the repository's secret
  in that step's environment alone), verifies it and attaches `SHA256SUMS.sig`; a manual run is a dry run that keeps
  the sums and the signature as an artifact. The showcase updates itself from KompozR's releases (its manifest has
  the release key's public half) and shows `AppUpdateCard` in its about dialog.
- docs/limits.md: kompoz-http's limits (the web's uploads, cookies and WebSockets, no public suffix list, the SSE
  timeouts), the updater's (no zsync delta yet, what each kind needs, the by-hand checks still to do) and the Kotlin
  syntax's gaps around Ktor's blocks.

### The Kotlin syntax: Ktor's imports say which item a name is, and so do wildcards (stage 20, updater K2)

- Ktor's own packages (`io.ktor.client`, `io.ktor.http`, `io.ktor.websocket`, `io.ktor.sse`, `io.ktor.serialization`,
  `io.ktor.utils.io`, `io.ktor.util` and the packages under them) are kompoz-http's, accepted as written: a wildcard
  (`import io.ktor.client.statement.*`) or an import by name (`import io.ktor.client.statement.HttpResponse`, an
  error before) makes a name another library has too kompoz-http's. `HttpResponse` with the media engine (its own
  HTTP answer) no longer fails kompoz-http's samples with every library on; `Cookie` and `ContentType` are Ktor's
  with `import io.ktor.http.*`, the prelude's (compose-webview-multiplatform's, the UI's autofill type) without it.
- A wildcard of a KompozR package says which of several items outside the prelude a name is, where nothing else
  does (`import dev.kompozr.media.engine.*`: its `MediaInfo`); it doesn't override the prelude's choice. An import
  by name comes first, as in Kotlin. A name imported by its crate's package whose item is in a module
  (`import dev.kompozr.media.engine.HttpResponse`) is written by that path.
- The original libraries' packages are one table with how each is read (KompozR's import named, or answered as
  written); kompoz-http's `transfers.kr` sample imports `io.ktor.client.plugins.*` (`onDownload`, `onUpload`).

### kompoz-updater: AppUpdateCard, the ready-made Settings card (stage 20, updater U6)

- `AppUpdateCard()` (the umbrella's `updater` with `material3`): the app's name and version, the state in words
  ("Raf is up to date", "Raf 0.2.0 is out", the download's bytes, verifying, installing, "restart to use it", each
  error's own text), its progress, the release notes (expandable), Check, then Update or the release page, Cancel,
  Restart, and the automatic checks' switch.
- Its holder, `remember_app_update_state()` (`AppUpdateCardState`: the state, `auto_check`, `busy`, `can_install`,
  `fraction`; `check()`, `update()`, `cancel()`, `restart()`, `set_auto_check()`, `open_release_page()`), for a card
  of the app's own; `app_update_status()` (with `resources`) gives the library's words for it.
- The texts are the library's string resources (`kompozResources/`) in English and Turkish, in the UI's language;
  others fall back to English.
- A Flatpak bundle handed to the software center has a state of its own (`InstallingBySystem`,
  `Installed::HandedToSystem`): the card says to finish the update there.
- Tests: every state headless against a fake manager, in English and Turkish, its accessibility and its recorded
  drawing; the `.kr` samples.

### kompoz-updater: the Windows zip's and the macOS app's installs (stage 20, updater U5)

- Windows: the zip checked against its digest again, unpacked into `<dir>\.update\`, each file swapped in (the old one
  renamed `.old` first, a running `.exe` too), every step undone where one fails, what was displaced removed at the
  next start. A folder that needs elevation re-runs the swap through UAC (`runas` of the running program with
  `--kompoz-update-apply`, handled by the library's register hook before any window); `restart()` starts the new
  `.exe` unelevated. A packaged copy (`store:msix`) is the store's.
- macOS: the `.app` from the zip (or the disk image where the release has no zip) staged beside the running bundle,
  its signature checked against the running app's (the same team's designated requirement, or both ad hoc), swapped
  in one step (`renamex_np`'s swap, two renames where the volume can't); `restart()` runs `open -n` once this process
  ends.
- The install job carries the file's verified SHA-256. Tests: the swaps and their undoing, the elevated step's
  arguments (UAC itself by hand), a real ad hoc–signed bundle on CI's macOS runner.

### kompoz-updater: the Android install (stage 20, updater U4)

- The library's Android module (`:kompoz-updater`, `dev.kompozr.updater.KompozUpdater`), merged into an app only
  when it has the library: `REQUEST_INSTALL_PACKAGES`, `UPDATE_PACKAGES_WITHOUT_USER_ACTION` and PackageInstaller's
  receiver.
- The verified APK installed through a PackageInstaller session (silent where the app is the installer of record on
  Android 12 and later); "install unknown apps" asked for on its system page and looked at again as the activity
  resumes; the receiver's statuses mapped to the states and errors (`Aborted`, `ConflictingSignature`,
  `Incompatible`, `Storage`, `Blocked`, `Invalid`). The installer of record and `Build.SUPPORTED_ABIS` read through
  it: a store's copy opens its store's page instead of the release page.
- The installs' test helpers are shared by every platform; the APK update itself is checked by hand on a phone.

### kompoz-updater: the Linux installs (stage 20, updater U3)

- The AppImage replaced atomically with its path kept; pacman, deb and rpm through `pkexec` of a fixed argv (126 is
  `NotAuthorized`, 127 `NoPolkit`); the tar unpacked with kompoz-archive and swapped by the library's fixed script
  (through pkexec where the prefix isn't the user's), rolled back where it fails, the old list's paths pruned.
- The Flatpak through the portal's `UpdateMonitor.Update()` and `Spawn(LATEST_VERSION)`, the restart waiting on a
  lock file across the sandboxes (`KOMPOZ_UPDATE_WAIT_LOCK`); a bundle with no remote opened with the software
  center.
- Tests: the command lines with stub `pkexec` and package managers on `PATH`, the tar script run unprivileged, the
  AppImage and tar swaps, the Flatpak portal faked on a test bus.

### kompoz-http: WebSockets, Ktor's API over each platform's own client (stage 20, updater H4)

- The `WebSockets` plugin (`ping_interval_millis`, `max_frame_size`, `content_converter`) and its calls:
  `web_socket(url, |session| …)` (the session closed after the block), `web_socket_with` (the request changed
  first: a header, a subprotocol offered), `ws`, `wss` and `web_socket_session(url)` (the session itself). The upgrade
  goes through the client's pipeline as its other requests do; `wss://` only unless `allow_insecure_http`.
- Ktor's session, `DefaultClientWebSocketSession`: `incoming` and `outgoing` (channels of the coroutines), `send`,
  `close(reason)`, `close_reason()`, `cancel()`, `send_serialized`/`receive_deserialized` through
  `KotlinxWebsocketSerializationConverter` (kompoz-json's `Json`), `Frame` (`Text`, `Binary`, `Close`, `Ping`,
  `Pong`) and `CloseReason` with its `Codes`; Ktor's exceptions (`WebSocketException` for a refused upgrade,
  `WebsocketConverterNotFoundException`, `WebsocketDeserializeException`, `ClosedSendChannelException`). The
  connection keeps the pings and the close handshake; a session dropped without a close is closed normally.
- Engines: the platform's (the core's `ws_connect` on threads of its own: libcurl's WebSocket API or KompozR's framing
  over libcurl's connection, WinHTTP, NSURLSession, Android's socket), the browser's `WebSocket` (http.js: no request
  headers but the subprotocols, its own pings, close codes 1000 and 3000–4999 only) and `MockEngine`'s WebSocket
  server (`MockEngine::web_socket(|request, server| …)`, KompozR's: Ktor's mock has none); an engine of the app's own
  implements `HttpClientEngine::web_socket`.
- Tests: against MockEngine (messages, the close handshake both ways, a session dropped or cancelled, the converter,
  the limits and the exceptions) and the platform's engine against a WebSocket server of the test's own on 127.0.0.1
  (a subprotocol, pings, closes both ways, a refused upgrade, a message over the limit, the client closed; on Linux
  through libcurl's WebSocket API and its raw connection).
### kompoz-http: server-sent events, Ktor's `SSE` (stage 20, updater H5)

- The `SSE` plugin (`reconnection_time`, `max_reconnection_attempts`, `show_comment_events`, `show_retry_events`) and
  its calls: `sse(url, |session| …)` and `sse_session(url)` (`ClientSSESession`: `incoming`, `typed::<T>(event)`
  through kompoz-json, `close()`), on the streaming body of any engine with `Accept: text/event-stream`.
- The WHATWG event-stream parser as the body arrives (`data`, `event`, `id`, `retry`, comments; CR, LF and CRLF; a
  BOM; an event split across reads); a dropped stream reconnects after the server's `retry` or the plugin's time with
  `Last-Event-ID`, the attempts counted in a row; a 204 or an answer that isn't `text/event-stream` is Ktor's
  `SSEClientException`.
- Tests: the parser's cases, reconnection against MockEngine on virtual time and the platform's engine against a
  server of the test's own on 127.0.0.1.

### kompoz-http: cookies and authentication (stage 20, updater H3)

- `HttpCookies`, Ktor's plugin: each answer's `Set-Cookie` kept and a request's `Cookie` made on every hop (while it
  is installed the client follows redirects itself, so a redirect's cookies are taken and sent on), a request's own
  `Cookie` header sent with them to its origin; `client.cookies(url)`. RFC 6265's rules: `Set-Cookie` read by its
  algorithm (its lenient dates, `Max-Age` over `Expires`, `SameSite` and the rest kept as extensions), host-only
  cookies, domains and paths matched, a `Domain` outside the host refused (and a single label's: no public suffix
  list, as Ktor's), `Secure` over https only, the `__Secure-`/`__Host-` prefixes, RFC 6265's least limits. Storages:
  `AcceptAllCookiesStorage` (the default), `ConstantCookiesStorage`, and KompozR's `PersistentCookiesStorage(name)`
  (the feature `persistent-cookies`, which the umbrella turns on with both `http` and `datastore`): the persistent
  cookies in a Preferences DataStore, the session ones in memory only, the expired dropped as it loads. On the web
  the browser keeps the cookies: a request's `credentials` (`RequestCredentials`, per request or the client's
  `DefaultRequest`) says whether they go with it.
- `Auth`, Ktor's plugin: `bearer` (`load_tokens`, cached until `clear_token()`; `refresh_tokens` after a 401, once
  while every request waiting on it waits, then each sent again with the new tokens; a request marked
  `mark_as_refresh_token_request()` is never refreshed itself), `basic` and `digest` (RFC 7616: MD5, SHA-256 and
  their `-sess` forms, `qop` `auth` or `auth-int`, `userhash`), each with `send_without_request` and a realm, and an
  app's own `AuthProvider`; the provider chosen by the challenge's scheme and realm; `client.auth_provider::<P>()`.
  Credentials go only over https, `allow_insecure_http` or not, unless the provider sets `allow_insecure`.
- Tests: RFC 6265's parsing, dates, domain, path, `Secure`, expiry and refusal cases; RFC 7616's and RFC 2617's
  digest examples; against MockEngine the cookies on each hop, the storages and the persistent one across a reopened
  DataStore, the refresh once for six waiting requests, no loop on the refresh's own 401, Basic's and Digest's headers
  and count, no credentials over http; against a local server the platforms' own jars shown off.
### kompoz-updater: an app updating itself from its GitHub releases, the core (stage 20, updater U2)

- A new KompozR library, the umbrella's feature `updater` (`kompoz::updater`, `kompoz::app_updates!()` at the top
  level and in the prelude; `extern crate self` so the macro works inside the crate too), with Play's in-app update
  API's names: `AppUpdateManager` (`AppUpdateManagerFactory::create`, `LocalAppUpdateManager`), its `state()` flow
  of `AppUpdateState` (`Checking`, `UpToDate`, `Available`, `Downloading` with its bytes, `Verifying`, `Downloaded`,
  `Installing`, `RestartRequired`, `Restarting`, `Installed` once on the new version's first start, `Failed`),
  `request_app_update_info()`, `request_update_flow()` (each version told once, kept), `check_for_update()`,
  `start_update()`, `complete_update()`, `update()`, `cancel()`, `restart()`, `open_release_page()`, `auto_check`
  kept in the library's DataStore. `AppUpdateConfig` has a `Default` (20 s to the first check, then every 12 h,
  none sooner than 12 h after the last, across launches).
- The release: GitHub's latest (`/releases/latest`, or the newest of `/releases` with `prereleases`) newer only by
  SemVer 2.0.0's precedence, asked with the last answer's ETag (a `304` is the release kept, across launches too),
  the rate limit told (`RateLimited` with its reset), answers capped at 4 MiB, a file only the repository's own
  download. `SHA256SUMS` required, read by the tool's rules (sha256sum's format, plain names, no name twice, 1 MiB);
  with `updates.public_key` its signify signature (`SHA256SUMS.sig`) required and checked over its exact bytes first.
  The download hashed as it comes on a worker, its length and digest compared, a `.part` that never outlives it.
- How the copy was installed (`InstallKind`, told on a worker through an `Environment`, a fake root's test for each
  row): Android (and its stores'), Flatpak, AppImage, pacman, deb, rpm (by their own records), the tar under
  `~/.local` or `/usr/local`, the Windows zip (a cargo build's and an MSIX's none), the macOS app (not translocated);
  `KOMPOZ_UPDATE_KIND` overrides it. The release's file picked by Raf's endings and the machine's architecture, two
  alike an error, never a guess.
- Restarts are the app's: an install ends in `RestartRequired`, never restarts by itself; `restart()` starts the new
  version with `KOMPOZ_UPDATE_WAIT=<pid>` and quits as the app always does, and the new one waits (at most 10 s) in
  the library's register hook — which the core runs before the app's single-instance claim, now checked by
  kompoz-platform's libraries test. The installs themselves (each kind's) plug into the crate's `Installer` seam
  (U3–U5); the card is U6's.
- kompoz-api-index: `updates.public_key` is read with kompoz-crypto's signify parser (its key a point of the curve);
  its own base64 decoder is gone.
### The Kotlin syntax writes Ktor's client: awaited builders, thrown exceptions, plugins' configs (stage 20, updater K1)

- A call giving a type Kotlin awaits is suspending: kompoz-http's `HttpRequestBuilder` (`IntoFuture`, doc-lined
  ``Kotlin: `suspend` ``), so `client.get(url)` in a coroutine sends and gives the `HttpResponse`, as Ktor's does.
  Other `IntoFuture`s (`Deferred`, the gesture detectors) keep their meaning.
- A `Result<T, E>` whose `E` is a Kotlin exception (it implements `kt::KtThrowable`: `HttpException`) is Kotlin's
  `T`, the error thrown (`client.get(url).body<Release>()`); a lambda whose Rust closure gives one gives `T`
  (`execute { response -> response.bodyAsBytes() }`); `catch (e: ClientRequestException)` takes the
  `HttpException`. Every other `Result` is Kotlin's `Result<T>` as before.
- `install(HttpTimeout) { requestTimeoutMillis = … }`: the block's receiver is the plugin's `Config` (a generic
  function's `P::Config`, the type the call gives `P`).
- The block after `get`/`post`/`request`/`prepareGet`/`submitForm…` (`client.get(url) { header(…) }`) is the
  builder's, written `.apply(…)` on the call's value before it is awaited.
- A `@Serializable` data class of `val`s that kompoz-json writes is its typed JSON too (`#[derive(Serializable)]`,
  its defaults and Kotlin names kept), with the `json` feature; `@Serializable`'s typed route is navigation's only
  with the `navigation` feature (an app without it no longer fails on `Route`).
- The index format 1.3: `exception`, `into-future` and `assoc-type` records (docs/reference/*/libraries.md);
  samples may show any item of a library (`@Sample(HttpClient.get)`), kompoz-http's `samples/` the first.
- `contentLength ?: 1L` of a `u64`: the literal of the integer's type; an API type outside the prelude by its path
  as a value (`HttpTimeout`) and a type's member (`HttpHeaders.Accept`, `ContentType.Application.Json`).

### kompoz-http: Ktor's client for KompozR apps (stage 20, updater H2)

- A new KompozR library, the umbrella's feature `http` (`kompoz::http`, `use kompoz::http::prelude::*`): Ktor's
  `HttpClient` and its config (`expect_success`, `follow_redirects`, and KompozR's `allow_insecure_http`: HTTPS only
  unless asked), `get` … `options` and `request` builders awaited to send (`client.get(url).await?`, the Kotlin
  block as `apply(|r| …)`), `HttpStatement` for streamed answers (`prepare_get(url).execute(|response| …)`),
  `HttpResponse` (its body as text in its charset, bytes, a `Serializable` type or a `ByteReadChannel`), forms and
  multipart byte for byte as Ktor writes them, `submit_form`, `onDownload`/`onUpload`, and Ktor's exceptions as
  `HttpException` (`ClientRequestException` … `HttpRequestTimeoutException`).
- The plugins with Ktor's names and configs: `HttpTimeout` (a request's own over the client's), `ContentNegotiation`
  (kompoz-json's `Json`), `UserAgent`, `DefaultRequest` (Ktor's URL resolution), `HttpRequestRetry` (Ktor's defaults:
  5xx answers and failures three times, exponential waits, `Retry-After`), `HttpRedirect` (installed by default),
  `Logging` (Ktor's lines, `Authorization` and cookies written `***`) and `HttpCallValidator`; the pipeline's hooks
  (`HttpClientPlugin`, `PluginInstaller`) are what the plugins to come — cookies, auth, WebSockets, SSE — and an
  app's own build on.
- Engines: the platform's own client through the core HTTP layer (a thread each exchange, the body through a bounded
  channel: the exchange waits while the reader is behind, stops as it is dropped or the call cancelled), the web's
  `fetch` (http.js, the library's part of the page's glue: the body read part by part as asked), and `MockEngine`.
  Retries' waits and the request timeout of an engine that doesn't keep it are the coroutines' clock (a test's
  virtual one).
- Tests: the client against MockEngine (builders, DefaultRequest, the exceptions' texts, ContentNegotiation both ways,
  forms and multipart against Ktor's bytes, retries and timeouts on virtual time, redirects, onDownload, Logging) and
  the platform's engine against a local server (bodies both ways, a 3 MB body through the channel, a body given up
  on, HTTPS only).

### The core HTTP layer: the platform's own client, any method, bodies both ways, KompozR's redirect rules (stage 20)

- kompoz-platform-sys's `http::http_execute`: any method, request headers, a body of bytes or streamed from the app,
  the head and the body handed over as they arrive, upload progress, connect, socket and whole-exchange timeouts and
  cancel, over the platform's own client — libcurl (Linux), WinHTTP in its asynchronous mode (Windows),
  `NSURLSession` (macOS), Cronet's `HttpEngine` where Android has it and `HttpURLConnection` where it doesn't
  (KompozHttp, Kotlin, in the core's Gradle module). `platform_http_features()` tells which client there is and what
  it can do (`HttpURLConnection` has no PATCH). The base of kompoz-http and the updater.
- Redirects are followed by KompozR's own rules on every client (no client follows them itself): at most 20, HTTPS
  only unless the request allows plain HTTP — redirects included —, credentials dropped where the origin changes, a
  303 and a POST's 301 or 302 followed with a GET. Each client's own cookie handling and cache are off.
- The image loader's `http_get` and the media modules' `MediaHttp` (`kompoz_media::downloads::PlatformHttp`, on
  Android too now) are built on it; their own clients are gone: kompoz-media's libcurl, WinHTTP and `NSURLSession`
  clients, KompozContent's `httpGet`, KompozMediaCodecSupport's `HttpURLConnection` reads. Both allow plain HTTP as
  before. Images load from http(s) URLs on macOS too.
- Tests: the layer's rules on every host (URLs, redirects, heads), a local server's methods, bodies, streamed
  uploads, redirects, timeouts and cancel through libcurl and WinHTTP (also under Wine); every image and media test as
  before. macOS is compiled here, its tests run on CI; Android's two clients are left for a phone.
- The limits (EN and TR) have a part for HTTP.

### The core's WebSockets: `ws_connect` over the platform's own client, RFC 6455's framing (stage 20, updater W1)

- kompoz-platform-sys's `websocket::ws_connect`: a WebSocket over the platform's own client — libcurl's WebSocket
  API, or KompozR's framing over libcurl's raw connection where the system's libcurl has no WebSocket API (Linux);
  WinHTTP's WebSocket in its asynchronous mode (Windows); `NSURLSessionWebSocketTask` (macOS); KompozR's framing over
  the system's `SSLSocket` with the system's proxy (an HTTP proxy's `CONNECT` tunnel, or SOCKS) on Android
  (KompozWebSocket, Kotlin, in the core's Gradle module). Whole text and binary messages, sent from any thread and
  received by one, the close handshake both ways, pings answered and (with a ping interval) sent with a pong timeout,
  a message size limit, a subprotocol, cancel while connecting and abort from any thread. `wss://` only unless the
  request allows `ws://`; no redirect followed, no extension offered.
- `websocket::frame` and `websocket::handshake`: RFC 6455's frame codec (masking, fragments, control frames, close
  codes, UTF-8 checked as the fragments come; each failure with its close code) and the upgrade's request and
  answer (Sec-WebSocket-Accept by kompoz-crypto's SHA-1).
- kompoz-crypto: `base64` is public, and the system's randomness (`random`) is a feature of its own (`sign` has it).
- Tests: the codec by RFC 6455's examples and Autobahn-like cases, the framing against an in-process server, and every
  client against a local WebSocket server — libcurl's WebSocket API and its raw-connection fallback on Linux, WinHTTP
  under Wine. macOS and Android are compiled here (KompozWebSocket by the Gradle build too); macOS's tests run on CI,
  Android's path is left for a phone.
- The limits (EN and TR) have a part for WebSockets.

### The kompoz tool's signed releases (stage 20, updater T1)

- The kompoz tool (branch `upd-t1`, pinned in xtask/kompoz-tool.toml at 7c03e8f5; KompozR's crates in it pinned at
  updater 6a7c31b2) writes `SHA256SUMS` with every `kompoz package` (merged into the output folder's: one list for
  several runs) and signs it into `SHA256SUMS.sig` (signify's Ed25519 format, by kompoz-crypto) with
  `KOMPOZ_SIGNING_KEY`, whose public half must be the manifest's `updates.public_key`. New commands: `kompoz release
  sign <dir>` (SHA256SUMS over a folder of collected files, signed; it fails without the key where the manifest has
  one), `kompoz release verify <dir> [--public-key …]` (the release checked as the updater checks it) and `kompoz
  keys generate <file>` (a key pair, the secret with mode 0600, the manifest's `public_key` line printed).
- The .tar.gz lists what it installs in `lib/<package>/kompoz-installed-files.txt`, which the updater replaces a tar
  install by. The AppImage's update information is derived from `updates.github` (`App::appimage_update`).
- The tool's zip and tar.gz writers are kompoz-archive's, its prebuilt packages' archives are unpacked by
  kompoz-archive's checked tar reader, and its SHA-256, SHA-1 and randomness are kompoz-crypto's.
- The guide's part 13 (EN and TR), Packaging, says how to sign a release.

### An app's updates in its manifest: `[package.metadata.kompoz.updates]` and `app_updates!()` (stage 20, updater U1)

- The manifest standard has an app's `[package.metadata.kompoz.updates]`: `github` (the repository of its
  releases, `owner/repo`, GitHub's names; required in the table), `prereleases` (default false) and `public_key`
  (signify's Ed25519 public key, its key file's second line: base64 of `Ed`, the key number and the key, checked as
  such), read into kompoz-api-index's `manifest::Updates` (`App::updates`) and checked by `cargo xtask manifests
  --check` and `kompoz check` (`manifest::github_repository`, `manifest::signify_public_key`).
- `App::appimage_update(package, arch)`: `linux.appimage_update` where given, else derived from `updates.github`
  (`gh-releases-zsync|<owner>|<repo>|latest|<package>-*-linux-<arch>.AppImage.zsync`, `latest-all` with
  `prereleases`), for the kompoz tool's packaging.
- kompoz-macros' `app_updates!()` reads the table at build time with the package's name and version and the app's
  name, expanding to the updater library's `AppUpdateConfig` (the other fields its defaults); a table the standard
  refuses fails the build. The umbrella re-exports it with the `updater` feature (the updater's own work package).
- The manifest reference (EN and TR) says it.

### kompoz-archive: zip, gzip and tar read and unpacked safely, the packages' writers beside them (stage 20, updater C2)

- A new core crate, `kompoz-archive` (one dependency, miniz_oxide), for an app's updater and KompozR's tools:
  `zip::ZipReader` (kompoz-api-index's `jar` reader moved and extended: zip64's records and extra fields, each
  entry's Unix mode and symbolic link, the `UT` and NTFS times, Info-ZIP's Unicode paths, every entry's CRC-32
  checked, an entry inflating past its size refused), `gzip` (RFC 1952, several members, each one's CRC-32 and
  length checked, a limit on what it decompresses to) and `tar::TarReader` (ustar's prefix, GNU's long names and
  links and base-256 sizes, pax `path`/`linkpath`/`size`/`mtime`, each header's checksum checked; GNU sparse files
  refused).
- Every entry's path is checked as an archive is opened: an absolute one, a `..` component, a backslash or a drive
  letter refuses the archive (`Error::UnsafePath`). Unpacking (`extract`) keeps everything under its folder: a
  link's target relative, its `..` only at its start and no deeper than the link's folder; nothing written under a
  link or a file, of the archive or already there; files created anew; hard links to an earlier file; device files,
  FIFOs and a path twice refused; setuid, setgid and sticky bits dropped.
- Its `write` feature has the zip and tar.gz writers of the kompoz tool's packages (from the tool's
  `package/archive.rs`, branch `appimage-update`: the same bytes on every host, `SOURCE_DATE_EPOCH`), which refuse
  what the readers would.
- kompoz-api-index's `jar::Jar` is a deprecated wrapper of `ZipReader` for one release, its `png::crc32` the
  crate's; the xtask reads its jars, AARs and the Android bridges' archives with `ZipReader`, and finds Compose's
  sources by its own `compose_sources` (`Jar::find` and `jar::missing`, deprecated, moved there).
- Tests: archives made by GNU tar (gnu and pax formats), bsdtar (tar.gz, zip, zip64), 7-Zip and Python's zipfile
  (zip64) read and unpacked; traversal and links leaving the folder refused (fixtures and made-up headers); the
  writers' round trips, the same bytes each time, and the system's `tar` and `unzip` reading them.

### A window's own frame where the desktop asks for one: `Window(ownFrame = true)`, the Yurt desktop's (stage 20)

- `Window` has a new `own_frame: bool` (Kotlin: `ownFrame = true`): the window draws its own frame and title bar where
  the session wants apps to (`XDG_CURRENT_DESKTOP`, a `:`-split list, naming `Yurt`), or wherever `KOMPOZ_OWN_FRAME=1`
  forces it (`0` forces it off); elsewhere it is exactly what its other parameters say. Drawn, the window is
  undecorated and transparent, rounded by 12 dp with a soft shadow (its own `cornerRadius`, `shadow`, `frameStyle`
  where they give one), its backdrop kept; square and without a shadow maximized, without a bar full screen; resized
  from its edges as before.
- KompozR draws a title bar 40 dp tall above the content: no name or icon, Minimize, Maximize/Restore and Close at its
  end (thin line glyphs; a faint overlay under the pointer, Close's a soft red; dimmed while the window isn't
  focused), part of the window's glass (no color or divider of its own, a faint shade: black at 4%, 10% in a dark
  theme); a thin light line along the window's edge, none maximized. Its colors are the app's theme's with nothing
  else changed in the app: the window's outermost `MaterialTheme` tells the frame its `on_surface` and `surface`
  (kompoz-ui's `WindowFrameTheme(content_color, background)`, for a theme of the app's own too; inner themes change
  nothing), the system theme's where no theme tells them; a window's first frame (and a script's `shot` of it) has
  them, and its corners and shadow, as the later ones do. A script's `shot` of a see-through window has the colors
  drawn there (its PNG's alpha straight, not premultiplied). Its empty part drags the window, a double
  click maximizes or restores it, the secondary button opens the compositor's window menu; Minimize and Maximize follow
  Wayland's `xdg_toplevel.wm_capabilities`; Close calls `on_close_request`; its buttons never take the keyboard's focus
  and are buttons with names to screen readers.
- The window-frame library's (`kompoz-window-frame`, feature `window-frame` of `kompoz`; a KompozR library giving
  the core its drawing as the platform starts) `WindowTitleBar(modifier, content_color, tint, content)` is that bar: placed by the content at its top
  (in the app's theme, its items from the bar's start where the app's padding puts them, empty glass without them) it
  is the window's bar and KompozR draws none above the content; it is nothing where the window has no frame of its
  own. `WindowTitleBarDefaults` (`Height`, `LightTint`, `DarkTint`, `tint`, `edge_color`) holds its defaults. `LocalWindowFrame` (`WindowFrameInfo`: `is_active`,
  `is_title_bar_shown`, `title_bar_height`, `is_maximized`, `can_minimize`, `can_maximize`,
  `is_title_bar_placed_by_content`) tells the content what it got. `own_frame_wanted`, `own_frame_wanted_here`,
  `own_frame_applied`, `OWN_FRAME_ENV`, `OWN_TITLE_BAR_HEIGHT`, `OWN_FRAME_CORNER_RADIUS` in kompoz-ui;
  `WindowProperties::own_frame`; kompoz_platform's `Platform::window_capabilities` (Wayland's from the compositor).
- The frame's drawing is the library's, not the core's: an app without it carries none of it (the Counter's
  Android APK had grown by about 150 KB with it in the core), and its `Window(own_frame = true)` keeps the frame its
  other parameters say, told once on the standard error where the desktop wants one.
- The guide's part 10 has the section "The desktop's own frame: Yurt"; `examples/window-frame` shows it in Rust and
  in Kotlin's syntax (`KOMPOZ_OWN_FRAME=1 cargo run -p window-frame`); docs/limits.md says what each platform does and
  what is still to be tried on a real compositor.

### A desktop portal's windows: a foreign parent, Close alone, `application { }` running with none open (stage 20)

- `ForeignParent` (kompoz-ui, in the prelude): `ForeignParent::parse(handle)` reads a portal's `parent_window`
  (`wayland:<handle>`, `x11:<hex id>`; anything else is `None`, never an error), `handle()` and `Display` write it back.
  `Window(foreign_parent = …)` (Kotlin: `foreignParent`) opens the window as that window's child: Wayland imports it
  through xdg-foreign (`zxdg_importer_v2`, bound where the compositor has it) and sets it as the parent before the
  window first shows, its `destroyed` leaving the window open and unparented; X11 sets `WM_TRANSIENT_FOR`. Another
  windowing system's handle, no importer, a handle the compositor doesn't know: the window opens unparented, the
  standard error saying why once. Nothing on Windows, macOS, Android and the web.
- `Window(minimizable = false, maximizable = false)`: Close alone. KompozR's own frame and its own title bar show
  Close only (`LocalWindowFrame`'s `can_minimize`, `can_maximize` are the window's wish and the window manager's
  capability); X11's Motif hints take both out; Windows drops `WS_MINIMIZEBOX`, `WS_MAXIMIZEBOX` and the system
  menu's items; macOS makes the window unminiaturizable, disables its zoom button and refuses the user's zoom. A title
  bar's double click, and any other minimize or maximize of the user's that reaches the app, does nothing then.
- `application { }` ends once no window is open and no effect's coroutine is running, as Compose Desktop's does: a
  `LaunchedEffect` serving requests keeps it running with no window, and windows open and close at run time as the
  composition has them. (Before, it ended with its last window, unless a tray icon held it.)
- `WindowProperties::{foreign_parent, minimizable, maximizable}`; kompoz_platform's `WindowSpec` fields of the same
  names, `Platform::set_foreign_parent`, `Platform::set_window_buttons`; the headless platform's windows record them
  and `HeadlessShared::take_window_actions` the window actions asked.
- Fixed: Wayland's and X11's windows besides the main one didn't forward the desktop's title-bar double-click setting
  nor the compositor's capabilities (their own frame showed every button, a double click always maximized).
- The guide's part 10 has the section "Dialogs over another app's window: a desktop portal" (a portal's file chooser,
  in Rust and in Kotlin's syntax); docs/limits.md says what each platform does.

### A desktop window starts in keyboard mode: no touch handles before a finger touches it (stage 20)

- Every window started in `InputMode::Touch`; on Linux, Windows, macOS and the web it now starts in
  `InputMode::Keyboard`, as Compose Desktop's (`DefaultInputModeManager`) does, Android and iOS keeping touch mode
  (Compose Android's). A text field the app focuses with a range selected no longer shows touch selection handles
  until the user types or moves the mouse; a finger (or a touching stylus) still puts the window in touch mode, a
  key in keyboard mode. `InputMode::platform_start()` and `InputModeManager::new(mode)` are new; headless hosts and
  tests start in the mode of the platform they are built for (keyboard mode on a desktop).

### A decoder's panic in `load_video_thumbnail` gives `None` (stage 20)

- A decoder panicking on a corrupt video in `load_video_thumbnail` (`loadVideoThumbnail`) took the app down through
  its caller; the decoding (the background decoder on Linux, Windows, macOS, Android and the headless platform, the
  web's loader as it is called and polled) is now guarded, the panic ending as `None` (the media can't be read) and
  logged as a warning with the URI and the panic's message. A panic inside a callback a platform library calls from C
  still aborts, as it can't unwind through C, and so does any panic in a `panic = "abort"` build.

### The wallpaper's colors and the dark theme as the Yurt desktop's settings (stage 20)

- On the Yurt desktop (`XDG_CURRENT_DESKTOP`, a `:`-split list, its case aside, naming `Yurt`) the dark theme and
  "use the wallpaper's colors" are system settings kept by Yurt's Kilim, the same for every app. Two queries tell an
  app to hide its own settings there: kompoz-ui's `is_dark_theme_system_setting()` (Kotlin
  `isDarkThemeSystemSetting()`, in the prelude; `desktop_keeps_dark_theme(desktops)`, `DARK_THEME_SETTING_DESKTOPS`)
  and kompoz-wallpaper-color-scheme's `is_wallpaper_color_system_setting()` (`isWallpaperColorSystemSetting()`;
  `desktop_keeps_wallpaper_color(desktops)`, `WALLPAPER_COLOR_SETTING_DESKTOPS`). Both are true on Yurt as Linux's
  Wayland or X11 platform starts, false on every other desktop and platform, the headless one included.
- `kompoz-wallpaper-color-scheme` takes Yurt's wallpaper palette from Kilim, a KompozR app that works it out with
  `palette_of` and writes it to `$XDG_CONFIG_HOME/yurt/kilim-palet.toml` (`linux::yurt_palette_file()`), followed by
  the same inotify watch as the other desktops' settings (its directory too where it is made after the app started);
  no picture is decoded on Yurt. The file is a small versioned TOML (`version = 1`) of the palette's five key colors,
  13 tones each as `#AARRGGBB` (any other color as `0x` and its 64-bit value: the palette read is the one written
  exactly), and where the palette comes from (`source = "wallpaper" | "default" | "chosen"`, `chosen = "#AARRGGBB"`).
  `palette::write_palette_file(path, Option<&WallpaperPalette>)` writes it whole (a file beside it renamed over it),
  `read_palette_file`, `palette_file_text`, `palette_from_file_text` and `PALETTE_FILE_VERSION` are the format; a file
  not there, unreadable, of another version, malformed or saying none is no palette.
- The Linux watch hears a settings file deleted or moved away as it hears one written (inotify's `IN_DELETE` and
  `IN_MOVED_FROM` beside `IN_CLOSE_WRITE`, `IN_MOVED_TO` and `IN_CREATE`): Kilim's palette file or KDE's config
  deleted is no palette within the same 300 ms as a write, not at the next 30-second look again. A settings directory
  (Yurt's, dconf's, Xfce's and the ones on the way to it) deleted or moved away and made again is watched again, before
  its files are read.
- Where a palette comes from: `PaletteSource` (`Wallpaper`, `Default`: KompozR's default, Google blue's
  `from_seed`; `Chosen(color)`: a color the user picked, `from_seed` of it), `WallpaperPalette { palette, source }`;
  `wallpaper_palette_source()` (Kotlin `wallpaperPaletteSource()`) beside `LocalWallpaperTonalPalette`, composed again
  as it changes, `current_wallpaper_palette()`, `WallpaperColorScheme::wallpaper_palette()` and
  `WallpaperSource::wallpaper_palette()` (defaulted: the wallpaper's). Every palette the library takes of a wallpaper
  itself is `Wallpaper`'s; Yurt tints its glass only with those.
- The guide's part 10 has the section "The desktop's own settings: Yurt's dark theme and wallpaper colours", with
  Kilim's side.

### Layer windows: `Window(layer = WindowLayer(…))`, panels and launchers (stage 21)

- A window can be a layer of the desktop: a panel along an edge that keeps the other windows out of its thickness, a
  launcher in the middle, an overlay. `Window` has a new `layer: Option<WindowLayer>` (Kotlin: `layer = WindowLayer(…)`,
  the same named type) of an `anchor` (`LayerAnchor`), a `level` (`LayerLevel`: `Background`, `Bottom`, `Top`,
  `Overlay`), a `keyboard` (`LayerKeyboard`: `None`, `OnDemand`, `Exclusive`), `reserve_space`, a `margin` and
  `close_on_escape` (Kotlin `closeOnEscape`). A window cannot be both a layer and a popup (`Window` panics given both);
  given, taken away or changed, either one opens the window again. Escape, unused in a layer that takes the keyboard,
  calls its `on_close_request` only with `close_on_escape` (a launcher's; off by default: a panel's Escape is its
  content's). A `Window` that isn't `focusable` takes no keyboard as a layer, whatever `keyboard` says, on every
  platform.
- The anchors are named in three sets, as Compose's `Alignment` and `AbsoluteAlignment` are: on no side (`Top`,
  `Bottom`, `Center`, `Fill`), relative to the layout direction (`Start`, `End`, `TopStart`, `TopEnd`, `BottomStart`,
  `BottomEnd`: flipped right to left), and physical (`Left`, `Right`, `TopLeft`, `TopRight`, `BottomLeft`,
  `BottomRight`: never flipped). The direction is the one at the `Window(…)` call; as it changes, the window moves
  without opening again. The `margin` applies from every edge the layer is anchored to (a top panel of 8 dp is 8 dp in
  from the top, left and right).
- Wayland: a wlr-layer-shell surface (a plain undecorated window where the compositor has none, GNOME's), its
  exclusive zone the thickness (the compositor adds the margin); a layer whose output goes (the compositor's `closed`)
  is opened again on the output the compositor picks, or as soon as one comes, its content kept and the app never
  closed by it; before layer-shell 4 an `OnDemand` layer takes no keyboard (rather than all of it). X11: a dock window
  on an edge (with `_NET_WM_STRUT_PARTIAL` where it reserves space, none on an edge between two monitors, which a strut
  counted from the screen's edge would take whole), a utility window in a corner, the middle or `Fill`, placed again
  as its size is asked anew and as `Xft.dpi` changes (its margin and size dp); Windows: a tool window, an AppBar where
  it reserves space (telling the shell of its activations and moves, removed as it is destroyed; `Background` and
  `Bottom` are both `HWND_BOTTOM`, `Overlay` only topmost, a reserving `Top` panel behind a full-screen app, the
  foreground given back as a layer that took it closes, never to a `None` layer); macOS: a window level on every space
  (`Top` above the app windows, below the Dock and the menu bar; `Overlay` above them), no space reserved. Only
  `Exclusive` takes the keyboard as the layer opens, and only Wayland's top and overlay layers keep it until it
  closes. The platforms' limits are in docs/limits.md; the guide's part 10 has
  the section "Layer windows: panels and launchers". `examples/layer-panel` is a panel and a launcher, Rust and
  Kotlin, set from the environment (README.md says how to try each case).
- An undecorated transparent layer window takes its `cornerRadius` and `shadow` as a floating window does: its content
  clipped, its backdrop's region rounded (Wayland's blur region, KWin's on X11, DWM's corners, macOS's effect view),
  its shadow drawn by KompozR in room round it on Wayland, X11 and Windows (macOS's own there; DWM's with a backdrop).
  The layer stays where its `margin` says (the compositor's margin less that room on its edges, the shadow cut to the
  margin there), reserves its own thickness alone, and the clicks on its shadow go to what is behind it. No new
  parameter. On Wayland the exclusive zone given is the thickness and the room on the reserved edge: the protocol's
  zone includes the margin, and the margin given is that room less, so thickness + margin is kept as before. On X11
  the dock's `_GTK_FRAME_EXTENTS` (the shadow's room) has not been tried on KWin or xfwm4 yet.
- `kompoz_platform`: `WindowSpec::layer` (`LayerSpec`, `PhysicalAnchor`, `resolve_anchor`), `Platform::place_layer`,
  `Event::ReopenRequest` (the platform's ask to open a window again on its core, its content kept: Wayland's layer
  taken away), `LayerSpec::of_focusable` and `WindowSpec::layer_shown` (no keyboard where the window isn't focusable),
  the headless window's `layer` and `layer_placed`, `HeadlessShared::opens`; `WindowSpec::corner_radius` and `shadow` given to a shaped layer
  (the headless window records them).
- Wayland, with the stylus's press (the updater branch's `Press::Tool`): a stylus pressed on a layer window (or on
  picture-in-picture's layer surface) and its drag area asking to move or resize it keeps the press the app's — no
  toplevel to move, the stylus not lifted for the app, picture-in-picture's own drag the pointer's alone — tested on a
  fake compositor's layer shell (`a_stylus_press_on_a_layer_window_stays_the_apps`).

## [0.6.0] - 2026-12-29

### AppImage updates: an app's update information in its manifest, its .zsync beside its AppImage (stage 20)

- The manifest standard has an app's `[package.metadata.kompoz.linux] appimage_update`: the AppImage
  specification's update information (`gh-releases-zsync|<owner>|<repo>|<release>|<file>.zsync`, `zsync|<URL>`,
  `pling-v1-zsync|<id>|<file>.zsync`), checked as it is read (kompoz-api-index's `manifest::appimage_update`: each
  form's fields, GitHub's names, a `.zsync` file, printable ASCII within the runtime's 1023 bytes; `cargo xtask
  manifests --check`). The kompoz tool (branch `appimage-update`, pinned in xtask/kompoz-tool.toml at a21f9b9e)
  embeds it with appimagetool and writes `<package>-<version>-linux-<arch>.AppImage.zsync` beside the AppImage
  (appimagetool's own zsyncmake), refuses a file pattern that doesn't match the AppImage's `.zsync` before the
  build, and checks the AppImage's `.upd_info` section and the `.zsync` (its name, length, with `--check` its
  SHA-1) after it — as Konrul's release does, for Raf's and Sergi's releases.
- The showcase sets it (`gh-releases-zsync|kasimtmc|KompozR|latest|showcase-*-linux-x86_64.AppImage.zsync`); the
  release attaches `dist/*.AppImage.zsync`, and CI's Linux package artifact carries it.
- The same tool revision writes the desktop entry's `Version` as the lowest its keys need (1.0), not 1.5, which
  Ubuntu 22.04's desktop-file-validate 0.26 refused ("not a known version"): `kompoz package linux` failed there.
- The manifest reference (EN and TR) and the guide's part 13 (packaging) say it.

## [0.5.0] - 2026-12-28

### An image decoder that panics fails its image alone; the image loader's tests one at a time with the fallback decoder

- A panic while an image decoded — ours, or the platform's fallback decoder (ImageIO, WIC, BitmapFactory) — ended
  the worker thread it ran on: an image loader worker (`kompoz-images-*`) or a background worker
  (`kompoz-background-*`, what `decode_image_async` and `image_stamp_async` run on). Its request's callback was
  dropped without being called, every later load waited for workers that were gone, and a panicking background work
  stayed counted in `background_work_in_flight` forever (what waits for the background never idle). The loader now
  catches a load's panic (logged; the request gets its failure, `None`, its file's stamp too), and a callback's
  panic; the background workers catch a work's panic, which no longer counts as in flight; each worker goes on with
  the next. Found by main's CI (run 52306970165, macOS): `a_changed_files_stamp_is_another` loaded a file no decoder
  of ours reads while another test's fallback decoder, which asserted on its size, was the process's. The image
  loader's tests that can reach the fallback decoder (setting it, or decoding through the loader, `decode` or
  `decode_image_async`) now all take it through one helper that holds the tests' lock and sets it back to none when
  the test ends, and each test's temporary directory is its own. Tests: kompoz-platform's
  `a_decoder_that_panics_fails_its_load_alone` and `a_stamped_load_whose_decoder_panics_gets_its_failure_and_stamp`,
  kompoz-coroutines' `a_background_work_that_panics_ends_alone`.

### A long file name no longer lays the whole screen out wider than the window under SmoothScaling (stage 20)

- Raf's phone grid (a 4-column `LazyVerticalGrid` of file cards under the phone's `SmoothScaling`, a name of 79
  characters with no space) was laid out about 1.4 times the window's width — the bars too — and scrolled sideways,
  its columns 145 px apart with only 3 shown; a name scrolled into view widened it, and it stayed wide after the name
  had gone. The cause wasn't a measured size left outside its constraints (every parent counts a child's measured
  size coerced into them, as Compose's `Placeable.width`, now pinned by tests in kompoz-ui and for Box, Row, Column
  and the lazy list and grid) but the content's needs that `SmoothScaling` lays its content out at least at: a
  text needed its longest stretch between line break opportunities whole — Compose's min intrinsic width, the whole
  name — and the lazy grid's needs keep every item it has had composed. A stretch of more than 24 characters
  (`kompoz_ui::layout::content_needs_word_limit`: past the longest words of the languages written with spaces, a
  file's name, a link, a hash) is now no word: it breaks inside wherever it doesn't fit, as it is laid out, and needs
  no room (kompoz-text's `min_intrinsic_width_of_words`, `longest_stretch_chars`); a text holding one is no label
  kept whole for the window's least width either (a 63-character name asked for a window wider than the phone's).
  Compose's intrinsics outside a content's needs are unchanged. Tests: kompoz-scaling's minimum (Raf's tree, still
  and swiped), kompoz-text's paragraph, kompoz-ui's content_needs and measure, kompoz-foundation's layout; the guide's
  part 3 and docs/limits.md (EN and TR) say it.

### Another app opened by its package name, and the packages an app sees in its manifest (stage 20)

- `open_app(package_name) -> OpenAppResult` (Kotlin: `openApp(packageName)`; kompoz-ui's shell, in the prelude)
  opens another installed app the way the launcher does: on Android `getLaunchIntentForPackage` started with
  `FLAG_ACTIVITY_NEW_TASK` and no extras (KompozServices' `openApp`), so a running app comes to the front as it was
  left — what a downstream app needs to bring the app it has just messaged forward. `Opened`; `NotFound` (not
  installed, not visible to the app, no launcher activity, `ActivityNotFoundException`); `Failed(reason)` (a
  `SecurityException` …, or a name that isn't a package name, refused on every platform before the system is asked);
  `Unsupported` on the desktops and the web (`ShellBackend::open_app`'s default). Answered at once, on the UI thread.
- The manifest standard has an app's `[package.metadata.kompoz.android.queries] packages = ["com.example.gallery"]`:
  the other apps it sees on Android 11+ (package visibility), checked as package names, each once
  (`cargo xtask manifests --check`). kompoz-api-index's `manifest::App::android_manifest` makes the app's manifest
  part of it (`<queries>` with a `<package>` each), merged after the project's own manifests; the showcase's Gradle
  settings write the same part (build/kompozr-manifest/AndroidManifest.xml, merged by app/build.gradle.kts), so
  `./gradlew` alone, Android Studio and CI build it too. Never `QUERY_ALL_PACKAGES`. The kompoz tool's side (its
  build without Gradle, `kompoz new --android`'s settings, `kompoz package android --check`) is on its branch
  `s20-open-app`, pinned in xtask/kompoz-tool.toml (9e2a77c5: its showcase template follows these Gradle files).
- The showcase names `com.android.settings` and opens it from the platform services section ("Ayarlar'ı aç");
  `cargo xtask android open-app-check` reads the APK's `<queries>` (aapt2), then runs the showcase's open-app check
  on a device (a package that isn't installed: `NotFound`; a name that isn't one: `Failed`; Settings: `Opened`, then
  the activity resumed). The guide's part 10 ("Another app opened", a Kotlin and a Rust example tested headless with
  a platform of the test's), the manifest reference and docs/limits.md (EN and TR) say it.

### Typed JSON: `@Serializable` types, `Json.encodeToString(value)`, serde_json's text (stage 20)

- kompoz-json has kotlinx.serialization's typed JSON for a Rust app's own types: `#[derive(Serializable)]` (in
  kompoz-macros, re-exported by kompoz-json and the prelude), `Json.encode_to_string(&value)`,
  `encode_to_json_element`, `Json.decode_from_string::<T>(text)`, `decode_from_json_element` and their `try_…`
  forms. A struct is an object of its properties in order, a newtype struct its field (a value class), an enum of unit
  variants its entry's name, an enum with fields a sealed class (the class discriminator first, then the variant's
  properties; `V(Inner)` has `Inner`'s); numbers, strings, `bool`, `char`, `Option`, lists, sets, maps (keys as
  primitives' texts), boxes, the elements, paths and socket addresses are built in. The attributes are kotlinx's
  annotations — `#[serial_name]`, `#[json_names]`, `#[transient]`, `#[default_value]` / `#[default_value(expr)]`
  (a default value; on a struct, `Self::default()`'s), `#[encode_default]` / `#[encode_default(never)]`,
  `#[json_class_discriminator]`, `#[json_ignore_unknown_keys]` — and KompozR's `#[serial_names("snake_case")]`,
  `#[default_deserializer]` (serde's `#[serde(other)]`, a module's default deserializer) and `#[sealed]`. A type
  written another way implements `Serializable` by hand through `JsonEncoder` / `JsonDecoder`
  (`SerializationException`). An error is a `JsonDecodingException` at the value's place in the text with its path
  (kotlinx's messages: a missing field, an unknown key, an unknown subclass or entry).
- `Json { … }` gains `encodeDefaults`, `explicitNulls`, `ignoreUnknownKeys`, `classDiscriminator`,
  `coerceInputValues`, `useAlternativeNames` and `decodeEnumsCaseInsensitive`, and `json.configuration()`
  (`JsonConfiguration`).
- Wire compatibility with serde_json, for an app moving from serde (Konrul): for the shapes it uses (internally tagged
  enums, unit enums renamed, `#[serde(other)]`, defaulted fields, `skip_serializing_if` of a default, `Option`, `Vec`,
  maps, nested structs) the compact and the two-space pretty text are byte for byte serde_json's, and serde_json's
  text reads back; floats are laid out as serde_json lays them out (`1.0`, `0.00001`, `1e+16`, a tie to the even
  digit), checked against serde_json on random values (20 000 of each kind in the suite). docs/reference has the
  typed JSON's page (English and Turkish) with serde's attributes beside these and where the texts differ (`NaN`, a
  `HashMap`'s order).
- Breaking: `Json::encode_to_string`, `try_encode_to_string`, `decode_from_string` and `try_decode_from_string` take
  a `Serializable` value (an element is one) as kotlinx's reified forms do; the forms with an element serializer are
  `encode_to_string_with(JsonElement::serializer(), &e)`, `decode_from_string_with` and their `try_…_with`, as
  savedstate's `…_with` are. The Kotlin syntax's `encodeToString(serializer, value)` goes to them as it did.

### kompoz-json in Rust's own forms: json_of!, an object changed through its copy, reads that never panic (stage 20)

- `json_of!` writes an element as JSON (`json_of!({ "id": id, "params": { "online": true }, "fields": [a, b] })`),
  what kotlinx's `buildJsonObject` / `buildJsonArray` build: objects, arrays, nesting, `null`, trailing commas, keys
  of any text expression, and any value that becomes an element. In `kompoz::prelude`. Named `json_of!`, not
  `json!`, so an app moving from serde_json can have both while it moves.
- More of Rust's values become elements (`Into<JsonElement>`, so `put`, `add` and `json_of!` take them): `Cow<str>`, a
  reference to any value that does (`&u64`, `&String`, `&JsonElement`), any `Option` of one (none is `JsonNull`), a
  `Vec`, a slice and an array (an array), a `HashMap` or `BTreeMap` with text keys (an object); `JsonObject::from`
  a map and `JsonArray::from` a `Vec`. The conversions of `Option`s and references are one generic impl each where
  there were one per type.
- Changing, as Kotlin changes a read-only map: `JsonObject::to_mutable_map()` (Kotlin's `toMutableMap()`; and
  `into_mutable_map()`, no copy where nothing else shares the object) gives a `MutableJsonObject` (`put`, `put_all`,
  `remove` keeping the others' order, `get`, `get_mut`, `contains_key`, `clear`, `m["k"] = v`), an object again with
  `into_json_object()`; `JsonObject::plus` / `minus` (Kotlin's `obj + (k to v)`, `obj - k`), `JsonArray::plus`,
  `to_mutable_list` / `into_mutable_list`. The elements stay immutable and shared.
- Reading without a panic: `Index` of `&str` and `usize` on `JsonElement`, of `&str` on `JsonObject` and of `usize` on
  `JsonArray` give `JsonNull` for a missing member, an index out of range or a step into a primitive
  (`e["a"]["b"][0]`; a range of an array is still its slice's). `JsonElement` has kotlinx's `jsonPrimitive.…OrNull`
  readers itself (`content_or_null`, `int_or_null`, `long_or_null`, `double_or_null`, `float_or_null`,
  `boolean_or_null`), the JSON type's (`as_str`, `as_i64`, `as_u64`, `as_f64`, `as_bool`) and `is_object`,
  `is_array`, `is_string`, `is_number`, `is_boolean`.
- The guide's JSON section has Rust's forms and a table from each of serde_json's `Value` calls to kompoz-json's.

### The fourth combined CI run's Windows failures: a backdrop taken back, a language and a variant at once (stage 20)

- Windows: a decorated transparent window's backdrop taken back (`Window(transparent = true, backdrop = …)`, then
  `WindowBackdrop.None`) leaves DWM's system backdrop none. The window then got the system's caption, whose Mica is
  an opaque window's, so the material came straight back (`DWMWA_SYSTEMBACKDROP_TYPE` still Mica). The caption has
  Mica only on an opaque window; a transparent one whose backdrop is taken back has the caption in KompozR's title
  bar's colors, and a backdrop asked again puts the caption's colors and the corners back to DWM's own. The backdrop
  tests run the whole cycle (Mica, none, another material, none).
- Media Foundation: an audio language chosen and a variant change at once (`select_track` of an `a:` track and of a
  `v:` track, or `clear_track_selection(VIDEO)`) always land and play on, in either order, as Media3 applies a track
  selection made during a reload after it. The stall itself was a deadlock: the engine's notification of its tracks
  changed (`MF_MEDIA_ENGINE_EVENT_TRACKSCHANGE`, sent as an audio switch applies, while the engine holds its own lock)
  read the tracks under the tracks' report lock, which the render thread held right after the switch while it read
  the engine's streams (waiting on the engine's lock): playback stopped there, the render thread and the engine's
  shutdown with it. The notification now only tells the render thread, which reads and reports the tracks. A source
  is no longer opened again while an audio switch is in flight
  (`ApplyStreamSelections` reconfigures the engine on its own threads; opening another source meanwhile left HLS stuck
  where it was taken back, and its release with it): the variant waits until the switch has landed. The language
  chosen is kept through the source opened again, found there by its language (or its place), and switched to once
  playback goes on from where it was; the source plays on as the session does at that moment (a pause meanwhile
  holds). A release never hangs on a stuck engine: the render thread and the engine's shutdown are waited for a
  bounded time (the engine shut down on a thread of its own; if it doesn't finish, the session's media sources are
  shut down, Media Foundation's way out of a session stuck on its source, and if it still doesn't, it is left to its
  thread and the release returns). CI's `hls_variants_are_video_tracks` (playback stuck after the language and the
  variant, then the release hung to the deadline) is its test, with `hls_audio_choice_outlasts_a_variant_change` and
  `dash_audio_choice_outlasts_a_variant_change` (both orders, the language checked, the release timed).

### The fourth combined CI run's Linux failure: a fragmented MP4's fragment read from the wrong place (stage 20)

- CI's `a_clip_is_streamed_as_fragmented_mp4_piece_by_piece_while_it_is_exported` read 75 of the 90 pictures back
  (reproduced here, about one run in 13, with x264enc, avenc_aac and the pictures converted on the CPU, as on CI).
  The cause is GStreamer's `qtdemux` (1.28.2 on CI, 1.28.9 here): reading a fragmented MP4 from a file, it looks for
  the next `moof` ahead of time, and a flushing seek landing while it looks leaves it pointing at the `mdat` before;
  the next fragment, found from there, takes that stale place as its default-base-is-moof base, so its samples are
  read from the previous fragment's bytes (the decoder refuses them: 15 pictures, or half a second of sound, lost).
  The read-back's seek to 0 right after opening landed there now and then.
- KompozR's fragmented MP4 muxer (`FragmentedMp4Muxer`, Android's and Linux's) ends a file with its index, an `mfra`
  (a `tfra` per track: each fragment's `moof` offset and first sample's time; its `mfro`), as FFmpeg's and
  GStreamer's muxers end a fragmented file. A reader of the file seeks by it; `qtdemux` takes a seek's fragment from
  it rather than from its look-ahead. The stream doesn't get it (`FragmentOutput::finish_with_index`: the file alone).
- Pictures reordered by B-frames are each shown after they are decoded: the composition offsets are raised by the
  first fragment's deepest reordering and the video track's edit list starts there (the first picture still shown at
  0), as FFmpeg's and GStreamer's muxers write them, where Media3's negative offsets left each reader its own shift
  (`qtdemux` moves the video by each run's most negative offset). The initialization segment is written just before
  the first fragment, when that delay is known.
- Linux's decoders (`LinuxExport::open_video` / `open_audio`) don't seek to where they already are: a seek to the
  first sample or before, while nothing was pulled since opening, starts from the prerolled sample without a flush
  (the transformer seeks every decoder to its clip's start as it opens it).
- Tests: the muxer's offsets and edit list with B-frames (a later fragment reordering deeper), its index in a file
  and not in the stream; the Linux export's fragments shown after they are decoded, the file's `mfra`, and its
  read-back sought back to 0 after a few pictures. Locally 800 runs of the CI test with CI's encoders, and 1000
  read-backs of the old file (17 short) against the new one (none short).

### A file name's '#' and '?' kept: only a URL has a query and a fragment (stage 20)

- `kompoz_mime::guess_content_type_from_name` (and `FileType::of_file_name` / `FileType::of`, which use it) drops a
  query and a fragment only from a URL with a scheme (`https://`, `content://`, `file:///`). A plain name or path
  keeps every character: `Sinfonia #20.flac`, `Track #3.mp3` and `what?.pdf` are valid file names on every platform,
  and they were cut to `Sinfonia `, `Track ` and `what`, which made them Unknown. The whole-name table (`Makefile`)
  and the double extensions (`.tar.gz`) are unchanged.

### stop() of a live stream closes its connection; play() opens it anew (stage 20)

- `MediaPlaybackState::stop()` (and so `VideoPlayerState.stop()`, `AudioPlayer::stop()` and a media session's Stop)
  of a media that can't be sought in (`is_seekable` false: a live stream served as one progressive fragmented MP4,
  no length and no ranges) only paused it and asked for a seek to 0 that an unseekable media skips: its session and
  its connection stayed open, read on up to 8 MiB ahead, so a producer streaming to it (a phone to a desktop that
  encodes as it is read) never saw the client go. Now such a stop releases the session, as Media3's
  `ExoPlayer.stop()` releases the media and its loading: the connection closes at once, the item and the playlist
  stay (`has_media` as it was, position 0, not playing, the tracks empty, no error), the released session's events
  are ignored, and `play()` opens the current item anew from its start — a live stream's live edge, a new
  connection —, loading meanwhile (Media3's `prepare()` after `stop()`); any other open (`next`, a new playlist)
  opens what it asks for. A media still opening (its seekability not known yet) is released by `stop()` the same
  way. A seekable media keeps its session on `stop()` as before (paused at its start, its first frame shown, played
  again at once: Nucleus's contract; Media3 releases every media on `stop()`, but a seekable one has a start to go
  back to and nothing is held open behind it).
- KompozR's software engine keeps a progressive stream for its release before it reads the media's header, and the
  MediaCodec engine before its extractor does (and before a restart's): a session released while the header was
  awaited (a producer not started yet) closed its connection only once the header came; now at once.
- Every engine's release closes the connection: the MediaCodec engine's closes the stream and Java's connection
  (`httpClose`), the software engine's closes the stream (the platform's HTTP client cancelled), ExoPlayer's is
  `ExoPlayer.release()`, GStreamer's sets the pipeline to `NULL` (its HTTP source's read cancelled), Media
  Foundation's and AVFoundation's tear their sessions down.
- Tests: the state's contract tests (a stop of an unseekable media releasing its session on the queue, the position
  0 at once, the released session's events ignored, play() opening a new session and playing it without a seek; a
  stop while opening releasing it, a seekable media keeping its session, `next` after such a stop); the software
  engine through a state, a live fragmented MP4 served by a client of the test's own that holds the connection open
  after the first fragment: the connection closed within 2 s of `stop()`, `play()` a second request and playing,
  and a stop while the header is withheld closing the waiting connection. The guide's "A live stream served as one
  file" (en, tr) and the players' `stop()` docs.

### The second combined CI run's Media Foundation and macOS context menu failures (stage 20)

- Media Foundation: an audio stream asked for (another language) is never selected while the source is being opened
  again for a variant chosen or the adaptive choice back (`select_track` of a `v:` track, `clear_track_selection`):
  the session stays ready meanwhile, and the render thread (or `play`) applied the selection while the engine was
  still resolving the new source's streams, which left it stuck before it could play (no CANPLAY; the session's
  release then waited on it). The audio stream is switched to once the source opened again can play and its resume
  seek has landed. CI's `dash_variants_are_video_tracks` (French chosen, then the variant cleared at once) is its test.
- Tests: macOS's platform context menu test runs its script in real time from the right click (`realtime`): the
  app's delays (the menu seen still shown after 1.5 s, closed half a second later) ran in the script's virtual time,
  1/60 s a frame however long it took, against the script's four real seconds of sleep, so a slow machine's frames
  (CI's) quit the app before it closed the menu.

### The second combined CI run's failures: Miri, Windows, the web and the emulator (stage 20)

- Windows: a decorated transparent window opened with a backdrop (`Window(transparent = true, backdrop = …)`) has the
  system's frame round its DirectComposition content — the standard caption, its buttons and resizing borders, the
  material under the caption and the client area alike —, as the backdrop's documentation already said: it had
  KompozR's own title bar, the frame being chosen without the backdrop. Its hit test asks Windows for the frame first
  (never let through), its caption stays the system's when the backdrop is taken back, and Windows' menu bar isn't
  put on it (no GDI surface to draw it on: the app draws its menus).
- Miri: a linked section has no entries under Miri (its interpreter links nothing; the bounds' symbols are extern
  statics it doesn't support), so a test reading one no longer stops the run; the runtime's test of the linked Kotlin
  names checks the linking outside Miri.
- Tests: the runtime's tests hold the wall clock still where they need an instant, not the real one
  (`clock::with_wall_clock_at`, a test's own: a date format made in a zone's daylight-time test reads the clock for
  its two-digit years' start, which Miri's isolation forbids); the hexadecimal floats' test writes its powers of two
  exactly (Miri adds noise to `powi`); the styles' test of `java.text.DateFormat` writes the locales' own clocks
  where Windows' user's time format would choose (a test's own switch), and the doctests of `DateFormat` and of
  `text_format` say the user's 24-hour clock; kompoz-ui's date format test expects the system's own clock where the
  platform says nothing (Windows' time format). kompoz-api-index's discovery tests write dep-info files whose
  sources are joined as paths (Windows' canonical paths are verbatim ones, where `/` is no separator). Windows' window
  tests: an undecorated window's resize band is the app's handles (`set_window_hit_areas`, as the app core places
  them), DWM's non-client rendering read back by `DWMWA_NCRENDERING_ENABLED` (the policy is set only), the decorated
  backdrop's test left to KompozR's title bar where the window is layered (wine).
- `cargo xtask web test`: the showcase's touch scenario expects smart selection (Compose's `isSmartSelectionEnabled`,
  on by default): a long press in the e-mail field's address selects all of it, so the toolbar has no Select All and
  Copy and Paste carry the whole address.
- `cargo xtask android audio-check` finds the test's program in either of cargo's build folder layouts (`deps`, or
  the new layout's `build/<package>/<hash>/out`, what CI's cargo makes), honouring `CARGO_BUILD_BUILD_DIR`.

### An export streamed as fragmented MP4 while it is made, started fast from a position (stage 20)

- Konrul's request: a desktop video shrunk live to 720p H.264 and AAC and sent over HTTP to a phone, from where the
  phone asks. The media transformer writes fragmented MP4 (ISO 14496-12's movie fragments, as CMAF and HLS's fMP4
  hold them) as Media3 does, with its names: `Transformer::Builder().set_muxer_factory(…)` (Kotlin
  `setMuxerFactory`) takes `InAppFragmentedMp4Muxer::Factory(fragment_duration_ms)` (Kotlin
  `InAppFragmentedMp4Muxer.Factory(fragmentDurationMs)`, 2 s by default as Media3's
  `DEFAULT_FRAGMENT_DURATION_MS`) or `InAppMp4Muxer::Factory()` (the default, an MP4 file). The output is the
  initialization segment (`ftyp`, `moov` with `mvex`), then fragments (`moof`, `mdat`), each starting at a key frame:
  the video is encoded with a key frame each fragment duration.
- KompozR's own: `Transformer::start_to_stream(composition, stream)` writes it to an `impl Write + Send` of the app's
  (a socket, an HTTP response's body, a channel's sender), `start_to_file_and_stream` to a file and the stream at
  once. Each piece — the initialization segment, then each fragment — is written whole in one `write_all` and
  flushed on the export's thread as soon as it is made, so a server sends it at once and a player starts while the
  export runs. A stream that refuses a piece (the client gone) ends the export with `ERROR_CODE_MUXING_FAILED` and
  its error; `cancel()` stops it as before.
- Each platform's writer: on Android and Linux KompozR's own fragmented MP4 muxer (kompoz-media-engine's
  `FragmentedMp4Muxer`, as Media3's `InAppFragmentedMp4Muxer` is Media3's own: MediaMuxer and GStreamer's `mp4mux`
  write no fragments an app can have as they are made) over the encoders' samples — MediaCodec's (the sound
  encoder's priming in the track's edit list, on every Android version), GStreamer's taken from app sinks after
  their parsers; on Windows Media Foundation's fragmented MP4 sink (`MFTranscodeContainerType_FMPEG4`) writing into
  a byte stream of the export's, a fragment from each key frame (`CODECAPI_AVEncMPVGOPSize`); on macOS 11 and later
  AVAssetWriter's segment output (`initWithContentType:`, Apple's HLS profile, `preferredOutputSegmentInterval`)
  handing each segment to a delegate (before macOS 11 a fragmented export fails saying so). The web has no export
  yet: the reference says what it could do (WebCodecs' encoders into KompozR's muxer).
- kompoz-media-engine: `fragmented_mp4::FragmentedMp4Muxer` (fragments cut at video key frames, the samples'
  decode times from their presentation order with composition offsets, sound alone cut by duration) and
  `FragmentOutput` (a file and/or a stream, each whole piece handed on, a stream's failure kept); the MP4 writer's
  tracks take Opus (`dOps`), their turn (the `tkhd` matrix), their colours (`colr` nclx) and an edit list;
  `hevc_config`, `opus_config`, `video_codec_of_parameter_sets` and `length_prefixed` make sample entries and samples
  of encoders' output. The export contract's `SinkSettings` says where its output goes (`output: SinkOutput`: an
  MP4 file's path, or fragmented MP4 to a `FragmentOutput` in fragments of a duration) instead of a path.
- A clip's start (`ClippingConfiguration::set_start_position_ms`) seeks to the key frame before it on every platform
  (GStreamer's key-unit seek snapping before, MediaExtractor's previous sync sample, Media Foundation's source reader,
  AVAssetReader's time range): only the pictures from that key frame on are decoded, then those before the start
  dropped before they are drawn. Now tested: on Linux a clip 8.5 s into a 10 s video decodes about 60 pictures for its
  45, not 300; the fake platform's decoder is sought once and decodes from the key frame before the start.
- Tests: the box structure (key frames' fragments with their sound, pictures out of order decoded in order and shown
  at their times, sound alone, whole pieces however the bytes come, an encoder's parameter sets as `avcC`); the
  transformer over a fake platform (the factory and the stream make the export fragmented, file and stream the same
  bytes, the stream's failure the output's error and the file deleted); Linux end to end (the clip streamed while
  it is exported, its fragments handed on before its last picture is written, the file the stream's bytes, read back
  by GStreamer; Opus and a turned picture in fragments); Windows' and macOS' fragmented export in CI's platform
  export test; the showcase's transformer check takes `from=`, `fragments=` and `stream=` for a phone.
- Docs: the guide's "Editing and exporting video" (English and Turkish), a fragmented MP4 reference page, the limits.

### A live stream served as one progressive fragmented MP4 over HTTP: played as it arrives, unseekable (stage 20)

- Sergi's need: a live desktop video (Konrul's) served as one fragmented MP4 (CMAF: H.264 and AAC) over plain HTTP,
  with no `Content-Length` (or in chunks), its end unknown and no byte ranges served, the app seeking by opening the
  URL again with another start (`?start_ms=…`). KompozR's MediaCodec engine read every http(s) media range by range on
  a new connection each (Java's connection always asking for a `Range`), so such a server restarted its stream for
  every block. Now the first request asks for no range (as Media3's), and a server that tells no length or serves no
  ranges is read on that one connection as the stream arrives (kompoz-media-engine's `progressive` stream: its first
  2 MiB kept, read no further than 8 MiB ahead of its readers, what is far behind them dropped, a read waiting for its
  bytes, closed with the session); a media of known length whose server serves ranges is read by ranges as before.
- The MediaCodec engine plays it through the NDK's MediaExtractor over that stream (its size unknown), and KompozR's
  software engine on every platform through its own MP4 demuxer, which reads a fragmented MP4 fragment by fragment as
  its `moof`s arrive (`SourceNext::Pending` while bytes are awaited, so the picture keeps being presented) and needs no
  sample tables and no file end; the platforms' HTTP clients hand a body over as it arrives (`MediaHttp::stream`:
  libcurl's write callback, WinHTTP's reads, NSURLSession's data delegate).
- Such a media is ready with no duration (`duration_ms` 0, Media3's `C.TIME_UNSET`) and isn't seekable: the new
  `MediaInfo::seekable` and `MediaPlaybackState::is_seekable` (Kotlin's `isSeekable`) are Media3's
  `isCurrentMediaItemSeekable` (ExoPlayer's own answer passed on), `seek_to`/`seek_to_millis` leave an unseekable
  media where it is, and a replay or loop opens it anew from its start (Media3 treats every seek into an unseekable
  media as one to its start). The MediaCodec engine reports buffering while its bytes are awaited; a media ends where
  the server closes the connection, and a released session closes the stream at once (a read waiting on it ends).
- API: `MediaInfo::seekable`, `MediaPlaybackState::is_seekable`, `HttpHead`, `HttpBodySink`, `MediaHttp::stream`
  (provided: the whole body at once), the `progressive` module (kompoz-media-engine); `ByteSource::is_progressive`,
  `another_reader`, `has_arrived`, `close` (kompoz-video, provided); `VideoDemuxer::is_progressive`.
- Tests: the progressive stream (reads waiting for their bytes, the header kept, back-pressure, the last reader closing
  it, a body of no length and a ranged one told apart by their headers); a fragmented MP4 (VP9 and Opus) served by a
  local server in chunks with no length and no ranges, a fragment held back: the software engine shows its first
  fragment's pictures and moves before the rest is sent, is ready with no duration, unseekable, ends where the server
  closes, asks for no range, a seek asking the server anew from the start, a release while a read waits ending at
  once; libcurl handing a chunked body over as it arrives and a cancel ending it; the Android media check
  (`cargo xtask android media-check`, both engines) plays a live H.264 and AAC fragmented MP4 from a server of the
  xtask's sending a fragment every 500 ms in chunks, failing the check for any request with a range. The guide's "A
  live stream served as one file" (en, tr); the limits (en, tr).

### The first combined CI run's display, packaging and web failures (stage 20)

- A floating undecorated window with a shadow of KompozR's opened at a position (`WindowPosition::Absolute`) is placed
  with the room for its shadow outside that position on Windows and X11, as `set_position` and `window_position`
  already had it: the window itself was off by the room (the HWND or X window put where the window was meant to
  be), and X11 told its state a position moved by the room.
- X11: a window opened at a position of the app's own (`WindowPosition::Absolute`, not `PlatformDefault`) tells it
  in its WM_NORMAL_HINTS as the user's (ICCCM's USPosition | PPosition with x and y, as AWT and GTK ask for it)
  before it maps, so that window managers keep it: KWin and others placed it themselves (KWin centred it).
  `set_position` keeps the hints following, a tray panel's place and picture-in-picture's are told through the same
  helper (a tray panel's size bounds no longer dropped by it).
- X11: a decorated window's position, asked for and told back (`window_position`, `WindowState.position`), is its
  window manager's frame's top left, as Compose's (AWT's) and as Windows and macOS already had it: told back, it was
  the X window's inside the frame (28 px lower under KWin's decoration). The frame's extents are EWMH's
  `_NET_FRAME_EXTENTS`, followed as the window manager sets and changes them; asked for, ICCCM's default
  NorthWestGravity already has the window manager put the frame where the window is asked to be. A window coming back
  from picture-in-picture goes back to its frame's place.
- Tests: X11's backdrop test knows the room round an undecorated window from the frame style's default shadow
  (`window_shadow_insets`), checked against `_GTK_FRAME_EXTENTS` where there is xprop (CI's bare Xvfb has none, so
  the room was taken for none). X11's shaped window opened at a position: its state's position and, where there is
  a window manager and xprop, its WM_NORMAL_HINTS place checked, with no window manager (CI's bare Xvfb) and under
  KWin, then moved by a click; X11 display tests of an undecorated and a decorated window at a place of their own
  (the X window's place on the screen, the frame's told back, the hints) and moved, run under KWin's Xwayland and
  with no window manager. Windows' click-through test's window behind the app's isn't activated by the click
  (`WS_EX_NOACTIVATE`, `MA_NOACTIVATE`): activated, it was raised above the app's window, so the pointer over the
  app's square found it.
- CI: the windows-dist job installs the pinned kompoz tool (`cargo xtask tool install`) that `cargo xtask
  windows-dist` runs. `cargo xtask web test`: an app's page is read where the kompoz tool puts it,
  `target/web/<package>/` (the Counter's session run looked in `target/web/counter-session/`).

### A video's thumbnail and a media's probe from any thread: the platform's engine is the process's (stage 20)

- Konrul's bug: `load_video_thumbnail` (Kotlin's `loadVideoThumbnail`) called on a worker thread waiting for it with
  its own `block_on` was always none. The platform's engine maker was the UI thread's (a thread-local set as the
  platform started), so any other thread silently got the engine on the clock (`ClockedEngine`), which decodes no
  platform format. The platform's engine is now the process's (`set_platform_playback_engine_factory`, a
  `PlatformEngineFactory`: `Send + Sync`, set once as the platform starts — GStreamer, Media Foundation, AVFoundation,
  MediaCodec or ExoPlayer, the web's, the headless platform's), every thread making its engine with it: a thumbnail
  decoded and a media probed on a thread of the app's own go through the same engine as the UI thread's players, as
  Android's `MediaMetadataRetriever` works on any thread. The frame decoders and probers were already `Send + Sync`
  and decode on whichever thread calls them (Android's attach it to the JVM). A thread's own maker
  (`set_playback_engine_factory`, a test's engine) still comes first, on that thread only.
- Never a stand-in engine: with no platform started, the clock's engine stays only where it is meant (a thread of a
  KompozR host or a coroutine of KompozR's: a test rule's, stage 19); any other thread gets an `UnavailableEngine`
  saying the platform hasn't started (`NO_PLATFORM_ENGINE`), logged once: a thumbnail is none, a probe tells what
  KompozR reads itself.
- `probe_media` on a thread of the app's own: a session it opens for what KompozR's reader doesn't tell is timed by the
  wall clock there (a coroutine's dispatcher otherwise, a test's virtual clock), opened on that thread where the
  engine's sessions run on threads of their own (GStreamer, Media Foundation, AVFoundation, MediaCodec, KompozR's),
  and on the engine's one thread where it has one (`PlaybackEngine::session_thread`, a `SessionThread`: ExoPlayer's,
  Java's main thread), parked, read and released there. One session at a time on a thread.
- API: `set_platform_playback_engine_factory`, `PlatformEngineFactory`, `SessionThread`,
  `PlaybackEngine::session_thread`, `NO_PLATFORM_ENGINE` (kompoz-media-engine), `Dispatcher::try_current`
  (kompoz-coroutines) are new; the platforms set theirs with the new call; `has_playback_engine_factory` also counts
  the platform's.
- Tests: a thumbnail on threads of their own with a plain `block_on` (kompoz-media-player's `any_thread`: none before
  the platform, the platform's engine's frame, many threads at once, a thread's own engine first); the headless
  platform's and GStreamer's engines as their platforms install them (kompoz-media's `any_thread`: the software
  fixtures' frames on threads at once, the colour bars' H.264 by GStreamer alone, `probe_media` of a file and of an
  MPEG-TS file through a GStreamer session opened on the worker); the UI thread's paths as before. The guide's "A
  video's cover" (en, tr) and "Testing".

### A video's cover: the key frame nearest a time, on every platform (stage 20)

- `load_video_thumbnail` (Kotlin's `loadVideoThumbnail`, kompoz-media-player's; Nucleus's) takes
  `seek_mode: SeekMode = SeekMode::EXACT`, Konrul's request for its gallery's covers of desktop videos:
  `SeekMode::CLOSEST_SYNC` gives the key frame nearest the time with that frame alone decoded (Android's
  `MediaMetadataRetriever.OPTION_CLOSEST_SYNC`), `EXACT` the frame containing it as before. It was already one
  function on every platform (Linux, Windows, macOS, Android, headless, web), fitted to `max_size` with its pixels'
  shape and the container's turn applied; each engine now finds the key frame and decodes it alone: GStreamer, for a
  file KompozR's demuxer reads, by its coded frames (`software_video::key_frame_near`) then an accurate seek to it
  (GStreamer's key-unit seek snaps by the container's index: a WebM whose one cue point is its start gave its first
  frame), else a key-unit seek snapping to the nearest; Media Foundation and AVFoundation by reading the compressed
  samples around the time (the session's search, now one function shared with the thumbnail: `nearest_key_frame`,
  `closest_key_frame_of`), then the frame at the key frame's own time; MediaCodec by `SEEK_CLOSEST_SYNC`, ExoPlayer's
  `MediaMetadataRetriever` fallback by `OPTION_CLOSEST_SYNC` (`KompozMediaPlayer.thumbnail` takes `closestSync`);
  KompozR's decoders (`software_video::decode_frame(source, us, mode)`) by their demuxer's key frames; the web's
  element by `fastSeek`, its worker's decoders as KompozR's. A Media Foundation thumbnail at a frame's own time now
  stops there (one frame decoded, not two).
- API: `FrameDecoder` and `FrameLoader` (kompoz-media-engine) take the `SeekMode` after the position;
  `software_video::decode_frame` takes it last; `software_video::key_frame_near` is new.
- Tests: KompozR's decoders give each container's key frame nearest (before, after, past the last) the same as an
  exact frame at its time; GStreamer's (the colour bars clip at its start and middle either way, the upright clip
  turned, sw-vp9/vp8/av1/theora's frame numbers exact and nearest-key), the headless engine's (the same four),
  the test engine's through `load_video_thumbnail` (the mode passed, a cover fitted); Media Foundation's and
  AVFoundation's in their CI suites (`a_thumbnail_is_the_frame_at_its_time`, `thumbnails_are_the_frames_shown` in
  every renderer mode). The guide's "A video's cover" (en, tr) in Kotlin's syntax and Rust; the limits.

### Accurate attribution of the files translated from Apache-2.0 sources (stage 20)

- NOTICE and the files' headers name what KompozR translates from or closely adapts from Jetpack Compose, the other
  AndroidX libraries, Android's framework, graphics-shapes, Coil and Compose Multiplatform (Apache-2.0): each such
  file names its upstream file, copyright line and licence and that it was changed; NOTICE lists them by crate (it
  said no source files were included), with Skia's port, Compose's data, CLDR's data, the Noto fonts and KDE's blur
  protocol newly, and the crates holding files under other licences name those in their `license` field.

### KompozR as a git dependency builds from a cold start: the macros' index of what a crate depends on (stage 20)

- Fixed: an app depending on KompozR by git (Tını: `cargo build` in an empty `CARGO_TARGET_DIR`) failed to compile
  KompozR itself — kompoz-foundation's `named_args!` calls ("`MutatePriority` is not a future", "takes 2 arguments
  but 3 were supplied"), kompoz-animation-graphics' `update_transition(…)` — while an old incremental target built.
  A crate compiled from cargo's checkout looked for the app's lock file above the target directory or through the
  build's dep-info files; with the target directory elsewhere and nothing built yet it found none and saw only its
  own index fragment. Every stage-20 commit since the macros stopped running `cargo metadata` (8ca1519f) had it;
  0.4.0 didn't. Now a downloaded crate (a git checkout's, a registry's, a vendored one's) resolves its own
  dependencies, never the app's lock file: by their paths (a checkout's workspace), the crates rustc is given
  (`--extern`), else the build's crates meeting their requirements; and the macros read the index of what the crate
  depends on (not every package of its resolve: a method of another package's name already has its builder by its
  package's `builder` lines). So a crate expands the same wherever and whenever it is compiled: build order, earlier
  builds, the checkout's place and the cache don't change it.
- The resolve's cache (the system's temporary directory) is keyed by its lock file's path, written in the entry and
  compared, and its files are checked by their content (size and hash), not their times; an entry of the old format
  or one that doesn't read is made anew.
- `cargo xtask downstream` (in CI's package job): the checkout's files where cargo keeps a git checkout, an app
  using the umbrella (material3, resources) there checked with an empty target directory outside it and an empty
  temporary directory. Unit tests: a git checkout's crate resolving its own dependencies cold, warm (another
  revision's crates built in the same target directory) and without cargo; a registry's crate by `--extern`, by the
  build's crates (the version requirement, the newest), on disk, a vendored one; the cache by content and key.

### A window's least size: nothing in a scroller asks for its height, and it follows the content down (stage 20)

- `SmoothScaling`'s window minimum (`WindowMinSize.FromContent`) no longer counts what is in a scroller along the
  axis it scrolls (Raf's finding: a settings screen of switches and clickable rows in a `verticalScroll` made the
  window 778–965 dp tall on KDE, while plain texts or a lazy list asked for 211). Its walk of the laid-out tree
  asked each vertical scroller's content to show whole whenever it fitted under 90% of the screen (so a page
  slightly too tall to fit asked nothing, one that fitted asked all of it), and a floating button not to cover it;
  that is gone — a screen that scrolls can be made as short as what is around it allows, as `FromContent` says,
  nested scrollers and lazy lists alike, while across the axis (a wide row in a vertical scroller) the content still
  needs what it needs. No walk of the laid-out tree is left: the navigation's room, which it read too, is counted
  where the navigation is — under a `SmoothScaling` a `NavigationSuiteScaffold` answers its intrinsic size for its
  narrowest form (its content's need with the bar's room), whatever form it shows, so what is beside it (a modal
  drawer's sheet, as tall as the window) is compared with that instead of having the bar's room added on top of it
  (the showcase's home screen asked for 413 dp with its rail, its drawer's 349 with its bar; now 349 from either). The
  Scaffold's floating button is subcomposed as Compose's again (no box of KompozR's around it), and
  `PlatformCallbacks::screen_size` is gone (nothing asks it).
- The window's least size follows the content down as well as up: a window larger than when the content's needs
  were last worked out (grown to them by the window manager, or by hand) kept that answer whatever its content
  became, so the window could never be made smaller again after visiting a larger screen; and a content change was
  missed altogether once the container had been measured again without asking (measuring cleared how its content's
  intrinsics were used — `LayoutNode::keep_intrinsics_usage` keeps them — and a lookahead scope's content didn't tell
  it). Tests in `kompoz-scaling/tests/minimum.rs`: each of Raf's screens (a lazy list, texts, segmented buttons,
  switches, clickable rows, nested and sideways scrollers) shown first or after another, the width still needed
  across a scroller, the least size going back down after the window grew to it, and the same least size from a
  rail's form as from the bar's with a taller box beside the navigation suite.
- Under a `SmoothScaling` the window's size in dp follows a change of density (the window moved to a screen of
  another scale, a phone's density told after its first frame): `currentSmoothWindowSizeClass()`,
  `smoothNavigationSuiteType()`, `fluid` values and `SmoothScalingInfo.width()` kept the density they were first
  composed with — the showcase on a 1080 px phone at 2.625 kept the expanded rail of a 1080 dp window, which the
  least size following the content (above) made it overflow. Test: `the_window_in_dp_follows_the_density`.

### A music file's sample rate, bits per sample, bitrate and channels from its headers (stage 20)

- kompoz-audio-tags' `AudioTags` gives, beside `durationMs`, the audio's `sampleRate` (Hz), `bitsPerSample`
  (lossless and uncompressed audio only: FLAC's STREAMINFO, a PCM or float WAV's `fmt ` — its valid bits where it is
  `WAVE_FORMAT_EXTENSIBLE` —, an AIFF's or uncompressed AIFF-C's `COMM`, ALAC's `alac` atom, an MP4's FLAC or PCM;
  none for MP3, AAC, Vorbis and Opus), `bitrate` (bits per second: an MP3's Xing/VBRI average or its frames'
  constant bitrate, a LAME `Info` file's from its first audio frame; AAC's `esds`/`btrt` average; a WAV's byte rate;
  otherwise the audio's bytes over its length — FLAC's frames, an MP4's `stsz` samples, an Ogg stream's audio pages,
  an AIFF's `SSND`) and `channels`, Tını's request: what a player shows as "WAV · 44.1 kHz · 16-bit · 1411 kbps".
  Read from the headers each format's reader already reads (an MP3's or ADTS frame header; the first sound track's
  sample entry, AAC's `AudioSpecificConfig` with SBR's and parametric stereo's rate and channels; a Vorbis or Opus
  identification header, Opus at 48 kHz), nothing decoded; read-only, a save never changes them.
- Tests: each sample's values (as ffprobe says them), synthetic WAVs (CD audio, 5.1 24-in-32 extensible, float, MP3
  in a WAV), AIFFs (24-bit, `sowt`, `ima4`), a 96 kHz 24-bit FLAC, MP3s with Xing, VBRI and an Info header in a
  bigger frame, MPEG-2 mono, ADTS; `AudioSpecificConfig` and `esds` parsing; the properties unchanged by saves that
  grow the file over a path and an open file. The fuzz target reads them too. The guide's audio tags section (en, tr)
  with the quality line in its Kotlin and Rust example; the limits (what headers alone can't say).

### The spectrum of the sound a player plays: a KompozR library (stage 20)

- New KompozR library kompoz-audio-spectrum (umbrella feature `audio-spectrum`, in `full`, enabling `media`;
  KompozR's own, no new dependency), Tını's request — its seek bar's strings vibrating with their band:
  `rememberAudioSpectrum(player, bands, minHz, maxHz, smoothing, fftSize)` gives an `AudioSpectrumState` changing
  once a display frame, read in a drawing without composing again: `bands` (log-spaced, 0..1 from -60 to 0 dBFS),
  `level`, `rms`, `peak`, `beat` (an onset by spectral flux against the last second, fading) and `beats`, `fft`
  (each bin's magnitude) and `waveform`; `SpectrumSmoothing(attackMs, releaseMs, beatReleaseMs)`. Without Compose,
  `AudioSpectrum` (`update(frame_time_nanos)`) and `SpectrumAnalyzer` (any samples). The analysis is KompozR's own:
  a Hann window, a radix-2 real FFT, the bands integrated over their bins. Paused, stopped or seeking, the values
  fall back to 0 at the release speed; at rest and not playing it asks for no frames.
- kompoz-media-engine: the player's audio tap (`MediaPlaybackState.audioTap`, `heardAudio(out)`) — the sound each
  engine plays, after the audio effects, kept with the media time it's heard at, only while observed (an
  `AudioTapObserver`; nothing kept, no work otherwise) —; `PlaybackSession.set_audio_tap`, `heard_time_us` (the
  clock the blocks are stamped on, the output's latency counted) and `heard_audio` (an engine measuring it itself).
  Fed by KompozR's own engine (its sound player, read at its sound clock), GStreamer (the effects probe, by the
  pad's segment: the time stretcher's spans kept; the sink's position in µs), Media Foundation (its effect, by the
  samples' time), AVFoundation (the audio mix's taps, put in once a spectrum observes the player), Android's
  MediaCodec engine (its decoded sound by its presentation time, the AAudio clock) and ExoPlayer (`KompozAudioSink`
  telling `KompozAudioEffects` each buffer's presentation time and the session its position while observed: no
  `Visualizer`, no record permission), the web element (its WebAudio graph's analyser, made the first time) and
  KompozR's own sound on the web. mpv gives no samples: an `MpvPlayer` has none.
- GStreamer: a seek of a media without a picture lands on the sound's flush (wavparse doesn't keep the seek's
  number on its flush, so such a seek never landed and the position stayed at its target).
- Tests: the analysis on synthetic signals (a sine in its band at its level, white noise rising 3 dB an octave and
  pink noise flat, silence to 0 and the decay, the attack and release times, a click train's beats, the clamps);
  the spectrum following the heard position, not the decoded one (the test engine), paused and let go; in a Canvas
  drawn each frame without composing, asleep at rest; end to end on KompozR's own engine with a test device's
  80 ms latency (a WAV's tones first drawn when heard); the engine's tap holding the samples heard at its clock;
  GStreamer's tap holding the tone heard and the silence after a seek (also run on Media Foundation and
  AVFoundation by their suites); the guide's example (Kotlin and Rust) drawing the tone's band and falling back.

### JSON as kotlinx.serialization.json's elements, and another app's content provider called: a local API's line protocol (stage 20)

- New KompozR library kompoz-json (umbrella feature `json`, in `full`; `json-serde` adds serde's `Serialize` /
  `Deserialize` of the elements): kotlinx.serialization.json's element API, written with
  `import kotlinx.serialization.json.*`. `Json.parseToJsonElement` (strict RFC 8259; Rust `try_parse_to_json_element`
  gives a `JsonDecodingException` with the byte offset, the path, the line and column and the text around them;
  512 levels of nesting at most), `JsonElement`, `JsonObject` (its keys in order), `JsonArray`, `JsonPrimitive`,
  `JsonNull`, the readers (`jsonObject`, `jsonArray`, `jsonPrimitive`, `content`, `contentOrNull`, `int`, `long`,
  `double`, `float`, `boolean` and their `…OrNull`, `isString`), `buildJsonObject` / `buildJsonArray` with `put`,
  `putJsonObject`, `putJsonArray`, `add`, `addAll`, `addJsonObject`, `addJsonArray`, `toString()` escaped as
  kotlinx's, and `Json { prettyPrint = true; prettyPrintIndent = … }` with `encodeToString` /
  `decodeFromString` of `JsonElement.serializer()` and the other elements' serializers. Numbers keep their text.
  A fuzz target (`json`, group `json`) reads any bytes and writes back what it read.
- kompoz-webview's JSON is kompoz-json's: its own `JsonValue`, parser and `quote` / `quoted` are gone (the
  `@JavascriptInterface` bridge, the console messages and the overlay's messages read and write with kompoz-json).
- kompoz-ui has Android's `ContentResolver.call` (`context.contentResolver.call(Uri.parse("content://…"), method,
  arg, extras)`, and `call(authority, …)`): another app's content provider's method called with a string and a
  `Bundle`, its `Bundle` the answer, blocking the calling thread (made from `withContext(Dispatchers.IO)`); throwing
  as Android's (`IllegalArgumentException: Unknown authority …`, `SecurityException`, the provider's own; Rust
  `try_call` gives a `ContentResolverError`). On Android through KompozContent's `callProvider` with the app's
  context; desktops and the web throw `UnsupportedOperationException`; `FakeContentProviders`
  (`set_content_resolver_backend`) answers in tests. kompoz-ui has Android's `android.net.Uri` too (`Uri.parse`,
  its scheme, authority, path, segments, query parameters and fragment, `Uri.encode` / `Uri.decode`): navigation's
  `NavUri` is it, and navigation's `Uri` (until now its encoding helpers alone) is this one. `SecurityException` is a
  standard exception class of the Kotlin syntax.
- How a `Bundle` crosses JNI is the core's now: kompoz-platform-sys's `bundle_wire` and the core Android module's
  `KompozBundleWire` / `KompozBundles` (both halves tested against the same bytes), which kompoz-broadcast's records
  and the provider call are built on (kompoz-broadcast's Gradle module tests with the core module on its classpath).
- The guide's platform chapter has "JSON" and "Talking to another app's local API" (Konrul's line protocol on
  Android's provider, a Unix socket and a named pipe), each example in Kotlin and Rust, run by the guide's tests.

### Tests made deterministic, runnable here, and covering more (stage 20)

- A software sound (`kompoz-media-engine`'s `SoftwareSound::start`) takes the player's settings — volume, speed,
  pitch kept — as it starts (`SoundSettings`): its first samples were decoded at full volume and normal speed before
  the settings set right after the start arrived (what a player resumed at another speed heard for its first 400 ms,
  and why `volume_and_speed_apply` failed under load). The web's software player starts with them too.
- The engine's audio tap test (`the_tap_holds_the_samples_heard_at_the_heard_clock`) hears the sound through a
  stepped device the test takes 16 ms at a time from, so every one of its 60 windows is checked however busy the
  machine (on macOS CI, its real-time device and 16 ms sleeps gave 10 windows a second where 20 were asked for).
  It found that a tap's window reached back across a seek into samples decoded ahead and never heard: they read 0
  now, as before a new media. A seek of KompozR's own sound no longer lets a playing device take what was decoded
  before it, nor drops the first samples after it: the feed is flushed as the seek is asked for with the decoding
  thread held off, and nothing pending is written once a seek is asked for (`seeks_land_on_the_sample_of_their_time`
  failed now and then on one busy core).
- The JPEG decoder's NEON code runs under Miri, interpreted for 64-bit Arm (CI's `miri` job runs it with
  `--target aarch64-unknown-linux-gnu`): its narrowing shifts by an immediate, and the two saturating narrows Miri
  doesn't implement are written under `cfg(miri)` as they are defined. The codecs' own NEON paths are still not run
  under Miri.
- `cargo xtask local-tests [tray | webview | gradle]… [--list]`: the tests CI runs on real displays, engines and build
  tools — the tray (a private D-Bus and a real compositor on Linux, the notification area on Windows, the status bar
  on macOS), the WebView's engine (WPE WebKit, WebView2, WKWebView), the Android build and the Android modules' host
  tests by Gradle, offline — run on this machine as CI runs them, each with its `…_REQUIRED` switch on where the
  machine has what it needs and skipped otherwise with what is missing said.
- `cargo xtask android webview-check` no longer waits ten minutes on an adb call that doesn't answer (a CI run hung
  36 minutes without a word): the app's start is bounded, the log and process polls are asked again within the
  check's own time, and each stage says it began.
- `kompoz-media`'s `silences_are_skipped` waits for an end rather than exactly one (two ends between looks were waited
  out as none), then checks it was told once; a playback that doesn't end says how far it got and when.
- The display list tells apart every pair of nodes: the keys it finds a node's last frame by gave two nodes a few
  hundred ids apart the same key (node 8185's and node 8420's, and 178 such pairs among the first 300 000 ids), so an
  app that had made that many nodes could have one node kept with another's commands — a picture left wrong where the
  frame was only partly drawn again. Its keys are spread by SplitMix64's finalizer now. This was what tripped the
  headless showcase's keep check in its menu bar test once enough tests had run before it (and why the SmoothText
  demo was taken out of the components screen); a keep check's mismatch of segments says what each side drew there.
  The "Akıcı ölçekleme" section shows its SmoothText demo again: a status that grows to more lines and back, with
  and without the crossfade.
- The Compose Multiplatform strings.xml escapes (`\n`, `\t`, `\uXXXX`, `\\`, and the ones kept as written) have
  unit tests in `kompoz-macros`; `kompoz-material3`'s time picker tests are split by topic into one test program's
  modules, and `cargo xtask kotlin-index` finds a declared test target without a `path` as Cargo does (its
  `<name>/main.rs` too).
- CI: `kompoz-media-engine`'s library is linted without its features too (its tests turn them all on);
  `kompoz-single-instance`'s headless handover runs in the gpu job (lavapipe), and `cargo xtask affected` knows it.
- serde 1.0.229 (yanked) → 1.0.230 in Cargo.lock.
- Stage 20's first combined CI run's failures: `kompoz-lsp`'s process tests, all of them Unix commands, are one
  `cfg(all(test, unix))` module (Windows' lint saw an unused import); `kompoz-pdf`'s unit tests name the sample file
  writer only in the test that runs where a system engine can be (Android's lint saw an unused import); the JPEG
  decoder's `cfg(miri)` narrow calls its NEON intrinsics inside its `unsafe` block (Miri's 64-bit Arm run, 2024
  edition's `unsafe_op_in_unsafe_fn`); `styles_follow_a_zones_daylight_time` makes its format in a default zone it
  sets (Java's `TimeZone.setDefault`), so the system's zoneinfo isn't read and it runs under Miri's isolation (the
  tests that set the default zone take one lock). `cargo xtask semver` reads cargo-semver-checks 0.52's other line
  forms: a trait impl a type lost (`type T is no longer Sync`, `type T no longer derives Copy`) is the type's
  `impl Sync` member as the api check names it, a variant written `Enum:Variant` and a method whose parameters
  changed (`T::m now takes 1 instead of 3 parameters`) their own paths, so `api-breaks.txt`'s lines acknowledge them
  (they were read as `kompoz_ui::Copy`, `kompoz_platform::Event:ContextMenuClosed`, `kompoz_ui::parameters::instead`).

### The platform's own context menus: Windows' popup menu, macOS's NSMenu, Android's floating toolbar (stage 20)

- `Modifier.platformContextMenu(enabled, fallback, items)` (KompozR's own; Compose has none) opens the platform's
  own context menu for a part of the app on a secondary click, a long press of a finger or a stylus (seen before the
  part's own clicks: the rest of the gesture taken), and the Menu key or Shift+F10 while it has the focus. Its items
  are Compose Desktop's `MenuScope` items (texts, icons, checks, separators, submenus); where the platform has no
  menu of its own (Linux, the web) `fallback` is called with the place, in the part's coordinates.
- kompoz-ui's `PlatformContextMenu` and `LocalPlatformContextMenu`: `show(anchor, items, onDismiss)` (whether the
  platform showed it), `showFloatingToolbar` (a text selection's: moved as it is shown again), `dismiss`,
  `isShown`; the item picked runs its click, then `onDismiss`, on the UI thread; one menu at a time.
  `PlatformCallbacks::show_context_menu`/`dismiss_context_menu` and `KompozHost::platform_context_menu_closed` carry
  it; the app core shows it after the app's step (`Platform::show_context_menu`), so a modal menu never runs inside
  a frame, and delivers `Event::ContextMenuClosed { id, picked }`.
- `MenuItem` gains `placement` (`MenuItemPlacement::Action`/`Overflow`: Android's toolbar row or its overflow) and
  `role` (`MenuItemRole`: cut, copy, paste, select all, autofill, which Android labels itself), constructors for plain
  code (`MenuItem::item`, `checkbox`, `separator`, `submenu`, `with_*`) and `menu_items { … }`; `MenuScope`'s
  `Item`, `CheckboxItem` and `RadioButtonItem` take `placement`.
- Windows: `TrackPopupMenuEx` at the anchor (posted to run out of the app's frame, the app stepped by a timer while
  it shows), submenus, checks, radio items, disabled items, icons at the DPI's small icon size, shortcuts' texts;
  dark in the app's dark theme (uxtheme's `SetPreferredAppMode`). macOS: an `NSMenu` popped up at the anchor in
  the view (the app stepped in its tracking mode), `cancelTracking` to dismiss it. Android: KompozView's
  `KompozContextMenu`, a floating `ActionMode` over the anchor with the app's items (overflow, icons, the system's
  strings for the text actions), closed by a pick, a touch elsewhere (left out) or back as a menu; kept as a text
  toolbar. The headless platform shows them when `KOMPOZ_HEADLESS_CONTEXT_MENUS` is `menu`, `toolbar` or `both`.
- `PlatformContextMenuRepresentation(fallback)` shows `ContextMenuArea`s' menus as the platform's own.
- A text's touch selection toolbar on Android now shows every enabled item of its context menu, the app's own
  (`appendTextContextMenuComponents`) too, in the floating toolbar, as Compose's Android provider does; the web's
  page toolbar keeps the five standard items. An item's leading icon (a composable) is composed out of sight at 24 dp
  in the toolbar's text color (`PlatformContextMenu.contentColor`, `PlatformCallbacks::context_menu_content_color`),
  recorded into a layer and handed to the toolbar as its icon; Android shows it beside the item's text in the
  overflow panel (items with an icon go in its text assist group, the one whose icons it shows).
- Nested `platformContextMenu`s: the innermost opens (a file's menu inside its folder's; it was the folder's). The
  menu handles a press in the main pass after what is inside it: a secondary press only while nothing inside took
  it, as Compose's `ContextMenuArea`; a long press only while nothing inside claimed it as the press went down
  (`PointerInputChange.claimLongPressForMenu`, KompozR's own): another menu, or a long-press handler —
  `combinedClickable(onLongClick)`, `detectTapGestures(onLongPress)`, the drag after a long press, a text's touch
  selection (`claimLongPress`; they leave it only to a menu inside them, as among themselves in Compose). So a click
  inside still doesn't stop the menu, while a long click inside wins its long press.
- Other apps' text actions (Compose 1.8's Android ProcessText items): `PlatformContextMenu.processTextActions()` and
  `processText(action, text, editable, onResult)` (`ProcessTextAction`; `PlatformCallbacks::process_text_actions`/
  `process_text`, `KompozHost::process_text_result`, `Event::ProcessTextResult`); a selection container's and a text
  field's menus list them after their own items (`TextContextMenuKey::ProcessText(n)` to filter them) while smart
  selection is on, not for a password. Android: `KompozProcessText` lists the `ACTION_PROCESS_TEXT` activities the app
  may start (the manifest's `<queries>` merged from KompozR's) and runs one on the selection; an editable text's from a
  transparent activity for its result, which replaces the selection (as Android's text views do). The headless
  platform lists those `KOMPOZ_HEADLESS_PROCESS_TEXT` gives.
- Tests: kompoz-ui's menu with a fake platform (items handed over, a submenu's pick routed, dismiss and replace told
  once, a toolbar shown again kept, no menus: no); foundation's modifier (each way of opening, the anchor in the
  window, the fallback's offset, F10 alone not), the representation (shown, picked, shown again; the drawn fallback)
  and the toolbar with the app's items, their icons and the text actions (a container's read-only, a field's result
  put in place, the dropdown's, the flag off); the text actions' results routed once; the app core on the headless
  platform, the text actions' too; Android's flattened items and text actions; a Windows
  test of the popup menu's items, shown and cancelled by `WM_CANCELMODE` (CI); a macOS display test (CI).

### The app's own light or dark choice reaches what the platform draws: `set_default_night_mode` (stage 20)

- kompoz-ui's `night_mode` (KompozR's own; Compose has none, AndroidX AppCompat's `setDefaultNightMode` is its
  model): `set_default_night_mode(NightMode::FollowSystem | No | Yes)` and `default_night_mode()`. An app with a
  theme setting of its own (the file manager Raf's System/Light/Dark) sets it from that setting: every host composes
  with it (`is_system_in_dark_theme`, `current_system_theme` and `LocalConfiguration`'s `uiMode` night bits answer the
  app's choice, as Compose's `isSystemInDarkTheme` does on Android under AppCompat's night mode), and each platform
  draws its own UI light or dark with it, not with the system (`PlatformCallbacks::night_mode_changed`, told at each
  call and to a platform attached after it). Before, the platform's context menu and the text toolbar followed the
  system's night mode: in a dark system with the app's "Light" theme, Android's floating toolbar stayed dark.
- The context menus are asked in the app's form: `PlatformContextMenuRequest::dark`, `Platform::show_context_menu`'s
  `dark`, and `PlatformCallbacks::context_menu_content_color(style, dark)` answers that form's text color (an icon
  tinted with `PlatformContextMenu.contentColor` matches the toolbar; read in a composition, it is composed again as
  the app's theme changes).
- Android: the app's night mode is its configuration's — `UiModeManager.setApplicationNightMode` from Android 12 (the
  system keeps it across launches, so the app starts in it), the activity's resources and theme made again with it on
  Android 10 and 11 (as AppCompat does for an activity taking `uiMode` changes) —, so the theme (a DayNight one), the
  system bars' icons and the floating toolbars follow it; the activity's `android:isLightTheme` is made the app's
  (`KompozLightTheme`/`KompozDarkTheme` applied over the manifest's theme where it has no night form), which is what
  the floating toolbar picks its DeviceDefault light or dark theme by; `contentColor` answers for the form asked.
- Windows: the windows' frames (`DWMWA_USE_IMMERSIVE_DARK_MODE`, the caption's colors) and the app's popup menus —
  context menus, the menu bar's, the tray icons', the system menu (uxtheme's preferred app mode) — are the app's
  light or dark. macOS: the app's appearance (`NSApp.appearance`: Aqua, Dark Aqua, or the system's), so its windows,
  menus and panels; each context menu's `NSMenu` gets the form asked. X11: `_GTK_THEME_VARIANT` on each window (what
  Mutter and xfwm4 draw its frame in). The web: the page's `color-scheme` and the text toolbar's look. KompozR's own
  title bar and menu bar read `is_system_in_dark_theme`, so they follow it everywhere.
- Tests: kompoz-ui's night mode (set, told to each listener kept), the menu asked in the theme it is made with and its
  content color, the host (the system dark, the app light: `is_system_in_dark_theme`, the configuration's night
  bits, the menus asked light and their color, the platform told each mode and a late platform told at once); the app
  core on the headless platform (a menu asked dark by the app's night mode in a light system, the platform told it);
  the guide's example in both syntaxes; an X11 display test of `_GTK_THEME_VARIANT` (CI). Android's and the Windows
  and macOS backends' parts are compile-checked here.

### Scripts wait for the background work: a video's picture at the same frame on a loaded machine (stage 20)

- A script in virtual time holds its next frame, in real time, while background work is in flight
  (`background_work_in_flight`: an image read, a font found, a media opened and its first picture decoded), its
  virtual time unmoved meanwhile, as a test's `wait_for_idle` waits for it: what that work brings lands at the same
  frame each run. Before, the showcase's headless video player (components-s74) was shot on a loaded machine still
  loading (no picture, `00:00 / 00:00`, a loading bar one pixel taller) or ready without its first picture, as the
  threads opening and decoding it ran late against the script's frames. At most ten seconds at a time
  (`BACKGROUND_WAIT_NS`): past that the script goes on, says so in the log, and waits again once the work is all done;
  in real time (`realtime`) nothing is held; not on the web, whose background work runs in the frames.
- `kompoz_coroutines::BackgroundWork` (KompozR's own): work on a thread of its own counted as background work while
  it lasts (`BackgroundWork::begin()`, done when dropped). KompozR's own engine counts its opening (until ready or
  failed, its events queued) and each first frame (the start's, from a seek asked until its frame is shown or the
  stream ends; natively): a test's idle waits for them too.
- Tests: a thread's work waited for by idle and counted each, a script's frames held without time passing and going
  on at the next virtual time once the work is done (none held in real time), the start's and a seek's first frame
  waited for until shown and told (nothing once released).

### An app's libmpv without chosen codecs: `mpv.codecs_left_out` (stage 20)

- The manifest standard's `mpv` takes a table besides `true` and `false`: `mpv = { codecs_left_out = ["hevc",
  "vvc"] }` ships libmpv built without FFmpeg's decoders and encoders of those codecs (patent licensing; an
  Android build's `--disable-decoder=hevc,vvc`). The kompoz tool ships its prebuilt package built so
  (`libmpv-no-hevc-vvc`) in the AppImage and the Flatpak, checks the shipped libavcodec neither decodes nor encodes
  them, and refuses a set it offers no package of; the .deb, .rpm and AUR package still depend on the system's
  libmpv. kompoz-api-index: `Type::BoolOrTable`, `manifest::App::mpv_codecs_left_out`, the names checked (FFmpeg's
  codec names, each once) by `check` and `App::read`.

### An undecorated window's own frame: its resize band, its title bar as the system's, rounded corners and a shadow (stage 20)

- An undecorated `resizable` window is resized from its edges on every desktop: KompozR's band 8 dp inside them
  (`RESIZER_THICKNESS`, Compose Desktop's `UndecoratedWindowResizer`), there while the window floats, with the
  system's resize cursor for each side and corner (`PointerIcon::Resize(ResizeEdge)`: cursor-shape-v1 and the
  theme's names on Wayland, the cursor font on X11, `IDC_SIZE*` on Windows, AppKit's frame resize cursors on macOS)
  and the window manager doing the resizing. Before, X11 had no band at all, Wayland showed KompozR's decoration
  edges (a rectangular shadow round a transparent window too: "ears" outside rounded corners) and Windows' band let
  the pointer through a transparent window where it drew nothing. `Modifier.windowResizeHandle(edge)` (KompozR's own)
  makes any layout such a handle.
- `WindowDraggableArea` is a whole title bar: a double click is the title bar's (`WindowAction::CaptionDoubleClick`,
  resolved by `Platform::caption_double_click`: KDE's `kwinrc` `[Windows] TitlebarDoubleClickCommand`, GNOME's
  `action-double-click-titlebar`, macOS's `AppleActionOnDoubleClick`; maximize or restore where nothing says), the
  secondary button's press the window manager's menu there. KompozR's own title bar's double click follows the
  desktop the same way.
- `Modifier.windowCaptionButton(button)` (KompozR's own) tells Windows a button of the app's own title bar is its
  minimize, maximize or close button (`HTMINBUTTON`, `HTMAXBUTTON`: Windows 11's snap layouts, `HTCLOSE`), its hover,
  press and click still the app's; the window's own chrome is answered first in `WM_NCHITTEST`
  (`Platform::set_window_hit_areas`, `PlatformCallbacks::set_window_hit_area`, `WindowHitArea`).
- `Window(cornerRadius, shadow)` (KompozR's own) on a transparent undecorated window: its corners rounded, a shadow
  (Compose's `Shadow`) drawn by KompozR in room kept round the window (`Metrics::shadow_margin`,
  `window_shadow_insets`), the window's geometry told without it (Wayland's `set_window_geometry`, X11's
  `_GTK_FRAME_EXTENTS`; on Windows the room lets the pointer through) and its input the rounded window and the band
  reaching 8 dp into the shadow (`WindowShape::input`: Wayland's input region, X11's input shape, Windows' hit test);
  none of it maximized or full screen. macOS's own shadow is turned on or off by `shadow`; an opaque undecorated
  window on Windows 11 gets the system's rounded corners from `cornerRadius`. The frame is
  `ShapedWindowFrame(WindowChrome, …)` (`resizer_handles` places the band).
- One radius for all of it: the window's `cornerRadius` shapes the content's clip, the shadow, the input and the
  backdrop's blurred region (`WindowShape::window`: the window geometry, inside the shadow's room, square maximized or
  full screen) and DWM's corner preference; `WindowBackdrop` lost its own `cornerRadius` (unreleased). On Windows 11 a
  window opened with a backdrop has DWM's shadow instead of KompozR's room. The window's shadow is drawn only outside
  it (`Modifier.drop_shadow_outside`, KompozR's own: CSS's `box-shadow`), never under translucent content or the
  glass (before, it showed through a transparent window's content).
- `Window(frameStyle = …)`, `singleWindowApplication(frameStyle = …)` (Rust: `frame_style`; KompozR's own):
  `WindowFrameStyle(cornerRadius = 12.dp, shadow = WindowFrameStyle.defaultShadow(), backdrop = WindowBackdrop.None,
  resizeBand = true)` (`copy`, `WindowFrameStyle.None`, the default) bundles the radius, the shadow, the backdrop and
  KompozR's resize band; each part it gives goes over its own parameter, the parameters still work alone.
  `WindowProperties::resize_band`, `WindowSpec::resize_band` (a window resized only by the app's own handles);
  `HeadlessWindow` records `corner_radius`, `shadow` and `resize_band`.
- `PointerIcon::Hidden` (Kotlin `PointerIcon.Hidden`; KompozR's own): no pointer over the node that asks for it
  (`Modifier.pointerHoverIcon`), on that window only: Wayland's `wl_pointer.set_cursor` without a surface (with
  cursor-shape-v1 too), an empty cursor of the window's own on X11 (`XCreatePixmapCursor`, not XFixes' global hiding),
  `SetCursor(NULL)` on Windows, an empty `NSCursor` on macOS (not the counted `NSCursor.hide`), `cursor: none` on the
  web, `TYPE_NULL` on Android; a web view's page asking for `cursor: none` gets it.
- `ResizeEdge`, `WindowButton` and `WindowAction` are kompoz-ui's (`kompoz_ui::window`), re-exported by
  kompoz-platform as before; `PointerIcon` has no Kotlin `toString` table any more (a variant carries data).
- Tests: the band's handles at two densities and in the shadow's room, a press resizing from its edge;
  `WindowDraggableArea`'s double click, right click and drag and the caption buttons' areas with a platform of the
  test's; Windows' hit test of the chrome's areas and the shadow's room; the input shape's rectangles; the desktop's
  double click settings; on KDE Plasma's kwin the rounded window's shadow read back from what the compositor shows
  (no rectangular corner of it, none without a shadow), its input region and geometry; the guide's custom title bar
  in Kotlin and in Rust. The frame style's parts over the parameters and its window opened (headless); the hidden
  pointer over its node and the default back (a platform of the test's), `set_cursor` without a surface in the
  protocol's traffic on a nested KWin (with and without cursor-shape-v1), the empty cursor made on an X display. The
  guide's glass window with `WindowFrameStyle` in Kotlin and Rust, the hidden pointer (en, tr).

### An image file's size from its header alone, nothing decoded (stage 20)

- `imageSize(path)`, `imageSizeOfBytes(bytes)` (Rust: `image_size`, `image_size_of_bytes`, `image_size_of_reader`
  over any `Read + Seek`): Android's `BitmapFactory.Options(inJustDecodeBounds = true)` with the file's EXIF
  orientation applied, the size a file manager's details show where the bitmap it decodes is scaled down. JPEG (its
  first SOF marker, any kind, progressive too, past the APPn segments), PNG (IHDR), WebP (`VP8 `, `VP8L`, `VP8X`), GIF
  (its logical screen grown by its first frame, as its decoder takes it), BMP (a top-down one's negative height, OS/2's
  header), HEIC and AVIF (their primary item's `ispe`, `irot` and `imir`; where the boxes can't be read, the platform's
  decoder's size: BitmapFactory, WIC, ImageIO). `decode_image_bounds(reader, policy)` gives an `ImageBounds`: the size
  as stored, the orientation as the policy reads it, the MIME type (BitmapFactory's `outWidth`, `outHeight`,
  `outMimeType`); `ImageBounds::size` the size as shown.
- Only the head is read, a few kilobytes at a time; what lies between (a JPEG's big APPn segments, a WebP's picture
  before its `EXIF` chunk, a PNG's chunks before its `eXIf`, a HEIF's `mdat` before its `meta`) is seeked past. On
  Android a `content://` URI is opened by its file descriptor (KompozContent's `openContent`), read whole only where
  the provider gives a pipe.
- `exif_orientation`, what `decode_image_oriented` turns a picture by, is now read by the same code over the file's
  head, so the size and a full decode can't disagree; a HEIF's boxes are read without indexing past their end (an
  empty last box of a `meta` read alone).
- Tests: each format's size against its full decode (every test picture, by every policy), orientations 5-8 swapping
  the sides in JPEG, PNG, WebP and HEIF, a HEIF's `irot`/`imir` before its EXIF, a counting reader reading at most 32
  KB of 24 MB files of each layout, every truncation and broken headers (none, no panic), the platform's decoder asked
  only for a HEIF that can't be read, a `content://` opener; the `image_size` fuzz target. The guide's images section
  (en, tr) with a details row in Kotlin and Rust.

### Window backdrops: frosted glass behind a transparent window (stage 20)

- `Window(backdrop = …)`, `singleWindowApplication(backdrop = …)` (Rust: `Window(backdrop = …)`,
  `single_window_application(backdrop = …)`), KompozR's own (Compose for Desktop has none): `WindowBackdrop`
  (`None`, `Blur`, `Acrylic`, `Mica`, `MicaAlt`; `WindowBackdrop(material)`, `copy(material)`) of a
  `WindowBackdropMaterial` (the blur, Windows 11's materials and macOS's NSVisualEffectView ones; each platform maps
  the others to its nearest). A decorated window keeps the system's title bar and frame, the blur over its whole
  content (KWin's server-side decorations, the X11 window manager's frame, Windows' standard caption with the material
  under it, macOS's title bar); an undecorated window's follows its `cornerRadius`. A transparent window's only: an opaque one's is left out, logged once. `LocalWindowBackdrop.current` (a
  `WindowBackdropInfo`: `isBlurred`, `backdrop`) tells the content whether the system blurs behind it now, followed
  live.
- Wayland: ext-background-effect-v1's blur region where the compositor offers it with its blur capability, else KDE's
  `org_kde_kwin_blur` (both generated from local protocol files); the region the window's rounded rectangle as rows
  of rectangles (a decorated window's whole surface), given again as the window's size or state changes and for every window as the compositor's support
  comes or goes (the capability's event, the global's removal and return). X11: KWin's
  `_KDE_NET_WM_BLUR_BEHIND_REGION`, its blur effect followed on the root window. Windows 11: DWM's system backdrop
  behind the DirectComposition content, its frame extended, DWM's corners and dark mode, shown with the transparency
  effects (`EnableTransparency`, not high contrast); the glass isn't clicked through. macOS: an NSVisualEffectView
  behind the app's view (behind-window blending), its corners rounded, shown unless Reduce transparency is on.
  Elsewhere (GNOME, Weston, Windows 10, wine, the web, Android) the window stays just transparent.
- `Platform::set_backdrop` and `Platform::backdrop_shown` (a platform of one's own), `WindowSpec::backdrop`,
  `WindowProperties::backdrop`; `kompoz_platform::app::backdrop` works out the platforms' requests (the regions are
  kompoz-ui's `WindowShape`).
  The headless platform blurs on request (`HeadlessShared::set_blurs`). `single_window_content` takes the backdrop.
- Tests: the regions (rows merged, the radius at most half the shorter side, square while maximized), each platform's
  request (DWM's values, the corners' preference, the NSVisualEffectView materials, KWin's words); a headless window's
  backdrop followed (an opaque one's left out, the compositor's blur turned on and off, changed live); on a real
  display ext-background-effect's requests (`WAYLAND_DEBUG`: the effect, its region's rows) with KWin's virtual
  session, KDE's protocol where offered, and X11's property read by `xprop` on Xwayland; a decorated window's on a
  nested KWin (xdg-decoration's server mode, the region its whole surface, its content translucent and KWin's frame
  round it in screenshots) and on X11 (the client area's region, the frame's extents); Windows' attributes read back,
  changed live and taken back, the glass hit-tested, a decorated window's caption, buttons and borders hit-tested
  with Mica (CI); macOS's view and its content's answer, a titled window's view (CI). The guide's
  window section (en, tr) with a glass panel in Kotlin and Rust; the limits per platform.

### A music file's tags read and written: a KompozR library (stage 20)

- New KompozR library kompoz-audio-tags (umbrella feature `audio-tags`, in `full`; KompozR's own, in Rust, its one
  dependency miniz_oxide for ID3v2's compressed frames), Tını's request: a music file's tags read and written in
  FLAC (Vorbis comment, PICTURE), MP3 (ID3v2.2/2.3/2.4 with unsynchronisation, extended headers, compressed and
  grouped frames, iTunes' plain 2.4 sizes; ID3v1/v1.1; APEv2), MP4 (`ilst` items, `trkn`/`disk`, `covr`, freeform
  `----:com.apple.iTunes:` items), Ogg Vorbis and Opus (comment headers, `METADATA_BLOCK_PICTURE`, Opus' R128 gains),
  WAV (`id3 ` chunk, LIST INFO) and AIFF/AIFF-C (`ID3 ` chunk, NAME/AUTH/ANNO). `AudioTags.read(path)` /
  `readBytes` / `readFd` (Rust `read_from` too): the fields as properties (title, artist, album, album artist, track
  and disc numbers and totals, date and year, genre, comment, composer), `replayGain`, `pictures()` / `frontCover()`,
  `durationMs` from the headers, `rawTags()` (every tag as the file has it), `get` / `getAll` by `TagKey`; setters,
  `setAll`, `setReplayGain`, `setPicture` / `removePictures` / `removeAllPictures`, `setRaw` / `removeRaw`;
  `save(path)` / `saveFd(fd)` (Rust `save_to` over any `TagFile`: `File`, `Cursor`) giving a `SaveOutcome`.
- A save writes only what changed since the file was read: every other tag, frame, atom and comment (those it
  doesn't know too) and the audio stay byte for byte. Within the file's padding (FLAC PADDING, ID3v2 padding, MP4
  `free`, an Ogg comment header's) it writes in place; else over a path a new file beside the old one, synced,
  permissions and owner copied, renamed over it; over an open file (Android's `"rw"` descriptor) the audio's bytes
  untouched where the tags can go after it (APEv2/ID3v1, a WAV's or AIFF's chunk, an MP4's new `moov` appended and
  the old one made `free`), else the audio moved toward the end from its end backwards before the new tags are
  written (the guide and the docs say exactly what an interruption leaves). MP4's `stco`/`co64` offsets are moved
  (`stco` widened to `co64` where needed); Ogg pages are renumbered and their checksums made again. A file that
  grows gets new padding for the next edits.
- Tests: samples of every format made with ffmpeg, flac and opusenc (`tests/data/make-samples.sh`, Turkish text)
  read; round trips over memory, a path and a descriptor; unknown tags kept byte for byte through later saves;
  in-place saves; growth over a path and an open file; a write failing at every 40th of its bytes, the audio checked
  in the file each time; the output checked with ffprobe, `flac -t`, `metaflac` and `opusinfo` here. A fuzz target
  (`audio_tags`, group `media`) reads, edits and writes any input; the guide's example (Kotlin and Rust) retitles a
  FLAC and sets its cover.
- A track or disc number (or total) of 0 is none (Tını's report: an MP3 with a disc total, its disc number removed,
  was written `TPOS` `0/2` and read back as disc 0). Read: `0/2`, `/2`, `TRACKNUMBER=0`, APEv2's `0/12`, MP4's
  `trkn`/`disk` number 0, ID3v1.1's track byte 0, a WAV INFO's `0` give no number (a total 0 no total); a setter's 0
  removes the field. Written, a total without its number: Vorbis comments' `TRACKTOTAL`/`DISCTOTAL` alone
  (`TOTALTRACKS`/`TOTALDISCS` replaced by them, read too), MP4's number 0 (iTunes' "no number"), ID3v2's and
  APEv2's own `TRACKTOTAL`/`DISCTOTAL` (`TXXX`, item: `TRCK`/`TPOS`/`Track`/`Disc` are `number[/total]`; read back,
  removed once the number returns), ID3v1's track byte 0; neither: the field removed. A WAV's INFO `IPRT` (ffmpeg's
  track, `3/12`) is read beside `ITRK` and updated with it. Tests: each format's four combinations round-tripped,
  other taggers' `0/…` files read, Tını's steps.

### Linux media: a seek waits for the track switch in flight (stage 20)

- GStreamer: a flushing seek made while a stream selection is in flight (its `select-streams` sent, its
  STREAMS_SELECTED not come yet) waits for it and goes once the switch is done — adaptivedemux2 took a seek meeting
  a track switch it hadn't finished into a deadlock (the seek waiting forever on the demuxer's output task or its
  lock, the pipeline's state lock held, the bus thread's next state change behind it): choosing a language and then
  the demuxer's own variant at once hung the player (`hls_variants_are_video_tracks` now and then, in its last
  step). A selection refused releases the seek; a seek held is replaced by a later one and isn't counted as stuck
  before it is sent. Tests: the gstreamer player's stream tests (the variant test plays on after that last step).
- Tests: the Wayland connection test's fake compositor names itself in the protocol error it sends (libwayland
  prints it to stderr: `wl_surface#4: error 5: …` read as a real explicit-sync fault).
- GStreamer: no open stuck for good as a stream's type is found — urisourcebin, raised to PAUSED by the opening
  thread, could meet in its walk over its children the parsebin its typefind thread had just added for the type it
  found, and take its state lock first: parsebin's activation then pulls from typefind (pausing its task: its
  stream lock, held by the typefind thread) while the typefind thread waited for parsebin's state lock (a
  1-in-10 hang of the gstreamer_player suite's `audio_effects_change_the_sound_and_its_level`, inside GStreamer
  alone). A typefind of a pipeline now makes known the type it finds (`have-type`'s emission hook, before the bins'
  handlers) only once a change of the pipeline's state up running on another thread has returned: the player's
  open, its play and pause, the thumbnail's preroll. Tests: the gate's (a typefind's type held while a change up
  runs, given once it returns, the gate open after a change that fails), the gstreamer player suite run in a loop.

### The program's own class names before the API's; Java's collection constructors (stage 20)

- Kotlin syntax: a class name the program declares is what Kotlin's scopes make it even where the API has a type
  of the same name — a nested class in its outer class (before every import), a local class in its function, a
  top-level class in its text (unless the file imports the API's type by its package). kompoz-runtime's `linked`
  registries put `Slot` into the API, and `fun slot() = Slot(2.5)` in a class nesting `data class Slot<T>` called
  `linked::Slot::new` (the umbrella's `kotlin_hierarchy` test no longer built); the call and its type are the
  user's class's again. Tests: the `own_class_names` golden (nested, local and top-level classes named as API
  types), the umbrella's Kotlin tests.
- Kotlin syntax: Java's `ArrayList` has its three constructors — `ArrayList()`, `ArrayList(initialCapacity)` (a
  negative capacity throws `IllegalArgumentException: Illegal Capacity: -1`, as Java's) and `ArrayList(elements)`,
  a new `MutableList` of a collection's elements (a list, a mutable list, a set: a copy) —, typed by a written type
  argument (`ArrayList<String>()`), a declared type or the collection copied. In the runtime `kt::ArrayList` takes
  `impl ArrayListArgs<T>` (`()`, an `i32`, a lent collection) as Kotlin's overloads; an overloaded kt function is
  called by its path. Tests: the runtime's constructors, the `array_list_constructors` golden, the umbrella's
  `kotlin_collections_live` (a copy left alone, the capacity's exception caught in Kotlin).
- Kotlin syntax: Java's `HashSet`, `LinkedHashSet`, `HashMap` and `LinkedHashMap` have their constructors —
  empty, `(initialCapacity)`, `(initialCapacity, loadFactor)` (a negative capacity throws `IllegalArgumentException:
  Illegal initial capacity: -1`, a load factor not above 0 `Illegal load factor: 0.0`, as Java's) and a copy of a
  collection (the sets) or of a map (the maps) —, typed by written type arguments, a declared type or what they
  copy. In the runtime they take `impl HashSetArgs<T>` (`LinkedHashSetArgs`, `HashMapArgs<K, V>`,
  `LinkedHashMapArgs`) as Kotlin's overloads. Choosing an overload: numbers each of their parameter's kind first
  (`HashMap(16, 0.75f)` the load factor's one), and a map is never an `Int` capacity. Tests: the runtime's
  constructors, the `hash_collection_constructors` golden, the umbrella's `kotlin_collections_live`.
- Kotlin syntax: Java's access-ordered `LinkedHashMap(initialCapacity, loadFactor, accessOrder = true)` — its
  entries in the order they were last used (`get`, `put`, `getOrPut`; `containsKey` and an entry's `setValue` are
  no use), the least recently used first — and the LRU cache idiom, a subclass overriding `removeEldestEntry`:
  `object : LinkedHashMap<K, V>(16, 0.75f, true) { override fun removeEldestEntry(eldest: MutableMap.MutableEntry<K,
  V>?) = size > N }` or `class Cache(…) : LinkedHashMap<K, V>(…) { … }`, asked after each new entry (as Java asks
  it), the eldest removed when it says so, `this` the map. In the runtime `LinkedHashMapArgs` takes `(i32, f32,
  bool)`, and a subclass is `MutableMap::linked(initial_capacity, load_factor, access_order, callbacks)` of a
  `LinkedHashMapCallbacks<K, V>` (`linked_with_load_factor`, `linked_with_capacity`, `linked_empty` its other
  constructors'). The front end names a base of kt's (its trait, its struct, the kt types of its methods) by their
  kt paths, and gives an override's Java-nullable parameter (`eldest: …?`) the value the Rust method always has.
  Tests: the runtime's access order and eviction, the `linked_hash_map_access_order` golden, the umbrella's
  `kotlin_collections_live` (an object and a class of their own, as Android's LRU caches write them).
- Kotlin syntax: a generic nested class made by its outer class's name (`fun outer() = Holder.Slot(1)`) is of the
  type arguments its arguments tell (`HolderSlot<i32>`) or the ones written (`Holder.Slot<Long>(2L)`), as it is
  inside its outer class. Tests: the `own_class_names` golden, the umbrella's `kotlin_hierarchy`.

### Clicks through a transparent window by the shapes drawn; `::class` names registered by each library (stage 20)

- Windows: a transparent window's clicks go through where it draws nothing by the drawings' shapes, no longer by
  their boxes: `DisplayList::paints_at` and `DisplayFrame::paints_at` take the point back through the transforms
  into each drawing's own space and test its geometry there, without drawing or reading pixels back — rounded
  rects filled, stroked and as gradients (circles too: outside a rounded card's corner is not painted), arcs, lines
  with their square caps, paths by their fill type (a stroke by the outline it covers, its joins, caps and path
  effect counted), meshes' triangles, rounded rects' and paths' shadows as far as their spread and blur reach —,
  and the clips around it (rounded rects and paths, inside or outside them; rects turned off the screen's axes) and
  rounded and outlined layers; a pixel within one of an anti-aliased edge counts. Text, images, image masks,
  backdrops, elevation and brushed shape shadows and what is in a layer with an effect or a stretch still count as
  their boxes. Tests: a rounded card's corners, a circle, rounded and path clips (a hole too), a triangle, a
  stroke's inside, an arc, a turned square, a blurred layer's box; the hit test's decision at a card's corner.
- Kotlin syntax: a value's `::class` (of an `Any`, an interface's object) no longer carries the table of every
  library's types Kotlin names otherwise than Rust (some 290 rows at each such call before, which changed whenever
  a library was added). Each KompozR crate registers its own once, by linking: `cargo xtask kotlin-index` writes
  `kompoz_runtime::kt_renamed!(Rust's name => Kotlin's, …)` into the crate's `kotlin_names.rs` from its doc lines
  (`mod kotlin_names;` declared in the crates that had no enum's text before), which puts a `kt::KtRenamed` into a
  linked section the runtime reads once; the runtime's own table is there too (its `kt/class_names.rs` gone).
  `kt::kt_api_renamed` is gone. The linked registries (`linked`: `Slot`, `linked_slot!`, `linked_section!`) moved
  into kompoz-runtime, which every crate is built on, so that a crate without kompoz-platform-sys registers too;
  kompoz-platform-sys re-exports them as they were, and on the web kompoz-web's `start` hands the runtime what
  reads a module's exports (`linked::set_export_reader`; kompoz-platform-sys no longer depends on kompoz-web).
  Tests: the runtime's own table in its section and its classes' names, a library's (`Lifecycle.State`) through
  the umbrella's tests; the goldens without the tables.

### Answering a broadcast while on screen: Android's broadcast receivers, a KompozR library (stage 20)

- New KompozR library kompoz-broadcast (umbrella feature `broadcast`, in `full`): Android's receivers registered at
  run time as Compose code registers them, so that an app answers another app's ordered broadcast synchronously
  from its state while it is on screen (Raf answering Konrul's `com.plyg.airlink.action.FLUNG` with the selected
  files' URIs). `object : BroadcastReceiver() { override fun onReceive(context: Context, intent: Intent) }` (Rust
  `BroadcastReceiver::new` with `BroadcastReceiverCallbacks`, or `BroadcastReceiver::from_fn`), its result as
  Android's (`resultCode`, `resultData`, `getResultExtras`, `setResultExtras`, `setResult`, `abortBroadcast`,
  `isOrderedBroadcast` …, `IllegalStateException` outside `onReceive`); `IntentFilter` (actions, categories, data
  schemes, `priority`, `matches`); `Intent` (its action, data, package, categories, flags and extras with Android's
  getters); `context.registerReceiver` / `unregisterReceiver` (the `ContextReceivers` trait on `Context`) and
  `ContextCompat.registerReceiver` with the senders' permission and `RECEIVER_EXPORTED` / `RECEIVER_NOT_EXPORTED`
  (androidx's checks); `Handler(Looper.getMainLooper())`. Used inside `LifecycleResumeEffect` with
  `LocalContext.current` and `onPauseOrDispose { context.unregisterReceiver(receiver) }`.
- On Android each receiver is a `BroadcastReceiver` of the library's Gradle module (`dev.kompozr.broadcast`)
  registered with the application's context on the main thread, KompozR's UI thread, where `onReceive` runs too: the
  Rust receiver is called there and then, and what it sets is the broadcast's result as it returns (no handoff, no
  wait). Before Android 13 a receiver not exported gets androidx's `DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION`. The
  broadcast and its result cross JNI in a small binary format of the library's (its Rust and Kotlin halves tested
  against the same bytes: `cargo test -p kompoz-broadcast`, the module's JVM unit test). Desktops and the web: a
  documented no-op that compiles everywhere. `FakeBroadcasts` (`set_broadcast_receivers_backend`) sends broadcasts
  in tests: priorities, permissions, exported flags, abort and result chaining as Android's.
- kompoz-lifecycle has Android's `Bundle` now (the saved state; its `BundleGetters` / `BundleSetters` moved from
  kompoz-navigation, which re-exports them), with string and int array lists, arrays, nested bundles, `putAll`,
  `remove` and `bundleOf(vararg pairs)`; and `Activity`'s result codes (`Activity.RESULT_OK`, `RESULT_CANCELED`,
  `RESULT_FIRST_USER`).
- Tests: the registration's lifecycle (resumed registers, paused and leaving the composition unregister) and the
  result's plumbing over the fake (`tests/broadcast.rs`); the guide's example in Kotlin and Rust; on CI the
  emulator's `cargo xtask android broadcast-check` (the showcase answering `am broadcast` while resumed, its
  priorities, permissions and extras, nothing once paused).

### The language server's shutdown; the tools' gaps (stage 20)

- kompoz-lsp answers `shutdown` at once (it no longer waits for the shadow project's worker or for rust-analyzer's
  answer), refuses every request after it with `InvalidRequest` (-32600), drops the notifications and never starts
  rust-analyzer after it. At `exit`, when the editor's connection ends, and when the server is dropped, both
  rust-analyzers (the one behind it and the shadow project's) are told `exit`, waited for together until one
  deadline (1.5 s) and killed if still running; the shadow's worker stops at its next step (a `cargo metadata` it
  waits for is killed) and is waited for until the same deadline. Tests (`tests/shutdown.rs`) with a rust-analyzer
  that never answers nor exits: `shutdown` answered within a second, the server gone within three seconds of
  `exit` with no child left, a busy shadow alike, a request after `shutdown` refused, none started after it, the
  editor's stream ending.
- The showcase's Gradle project (and the one the kompoz tool makes from it) finds the library cargo-ndk built in
  the target directory cargo reports for the crate (`cargo metadata`'s `target_directory`): an app that is a
  member of a bigger workspace builds with Gradle without `CARGO_TARGET_DIR`, so `cargo xtask budgets` no longer
  sets it for the tool. Tried: examples/counter's APK built with Gradle by the tool, offline, without it.
- `kompoz_platform::build::windows_resources` links MinGW's C++ runtime into a program built for the GNU target
  (`x86_64-pc-windows-gnu`) whose dependencies are built with C++: a copy of the toolchain's static `libstdc++.a`
  in a folder the linker searches first (rustc passes `-lstdc++` after `-Bdynamic`, which took the DLL's import
  library), found with MinGW-w64's `g++` for the target or the `CXX` cc-rs reads. The program imports no
  `libstdc++-6.dll`, which `kompoz windows-dist` refuses to ship without. Tried with a C++ dependency (exceptions,
  `std::thread`): its imports before and after, and the program run under Wine.
- One copy of what KompozR's programs share, in `kompoz-api-index`, which the xtask and the kompoz tool both use:
  its JSON reader (`json`: numbers kept as written, an object's members in their order; the xtask's and the tool's
  copies, and the index's own other model, gone), the XML reader (`xml`), and behind the new `archives` feature
  (miniz_oxide, which the macros and the language server don't build) the zip (`jar`) and PNG (`png`) readers;
  an app's `[package.metadata.kompoz]` read by its keys (`manifest::App::read`, refusing the values a key doesn't
  take, as `check` says) and `manifest::Opens`; the names an app's packages ship libmpv's files by
  (`shipped::MPV_FOLDER`, `MPV_LIBRARIES`, the list's text and reading: kompoz-mpv keeps its own constants, held
  to these by its tests, as a run-time library doesn't depend on the index); a crate's Android module as its
  manifest declares it (`linked::android_module`, `LinkedCrate::android`, `Linked::android_modules`,
  `GRADLE_LIST`), with the new standard key `android.project` (kompoz-platform's `:kompoz`): the showcase's
  Gradle settings include the modules from the same keys of `cargo metadata`, no longer by a `kompoz` name prefix
  and a special case. `JsonValue`, `parse_json` and `quote_json` are now `json::Json`, `json::parse`,
  `json::quote`.
- The JetBrains plugin: Settings, Tools, KompozR applied with another server path, arguments or shadow bridge
  restarts the open projects' servers for their open files (stopped, then started as a load starts them); only the
  kompoz tool's path changed, nothing restarts.
- `cargo xtask versions` keeps an Android table's `project` (with the comment before it) when it writes the table
  again from the module's build.gradle.kts: the key is the manifest's own, not the module's.
- New standard keys for the prebuilt packages and the licences, which the kompoz tool now reads from the crates an
  app links instead of its own tables: `[package.metadata.kompoz.prebuilt]` (`linux`, `windows`, `macos`,
  `android`, `web`: the tool's prebuilt packages a crate needs there; `kompoz add` installs them, `kompoz dev` and
  the packages use them), and a system library's `license` (SPDX: the app's licence report lists it) and `shipped`
  (the prebuilt package that has it). Declared by kompoz-mpv (libmpv), kompoz-media (GStreamer), kompoz-webview
  (WPE WebKit) and kompoz-gpu (Windows' Vulkan loader and, a new system library of its own, Mesa's lavapipe).
  `kompoz-api-index`'s `LinkedCrate::prebuilt` and `system` (`SystemLibrary`), `Linked::prebuilt` and
  `Linked::system_libraries` read them.
- `cargo xtask web test`, `webview-check` and `media-check` build the apps' pages with the kompoz tool (`kompoz web
  build`, `--threads` for the media check): one implementation of the page, the tool's. The xtask's copy (the web
  build, the page's files, libraries.js, the threaded decoding module) is gone; the tool's threaded module now has
  the codec libraries the app links, as the xtask's had. CI's web job installs the pinned tool before them.

### Hyphenation patterns: a KompozR library (stage 20)

- `kompoz-hyphenation-patterns` (the umbrella's feature `hyphenation-patterns`; not built unless an app adds it):
  71 languages' hyphenation patterns carried in the program, so `Hyphens.Auto` hyphenates the same on every platform,
  Windows and the web too. Android's languages are the files Android ships (AOSP's `external/hyphenation-patterns`)
  with Android's fewest letters before and after a point; Russian and Swedish (whose Android files are LGPL and MPL)
  and the other languages of hyph-utf8 whose licences are permissive — Turkish, Esperanto, Icelandic, Kazakh,
  Serbo-Croatian (Serbian, Bosnian), Upper Sorbian, Occitan, Romansh, Ancient and polytonic Greek, Pinyin and more —
  are hyph-utf8's. Nothing under the GPL, the LGPL or the MPL alone: Hungarian, Armenian, Latvian and Romanian are
  left out. Each language is a feature named by its tag (`all`, the default, every one); the data is 1.6 MB in all,
  most languages a few kilobytes. The patterns' notices are in the crate's `THIRD-PARTY-NOTICES.txt`.
- The libraries' patterns are found by `HyphenatorMap` through a linked section (`hyphenation_patterns!`,
  `link_hyphenation_patterns!`, `add_patterns` where there is none): after what the app adds, before the platform's;
  their aliases (`sr` → Serbo-Croatian in Cyrillic, `sr-Latn` and `bs` → in Latin, `ku` → Kurmanji) beside Android's.
  `PatternHyphenator::from_static_hyb` reads a `.hyb` the program carries without copying it.
- `cargo xtask hyphen-patterns [--check]` makes the `.hyb` files as AOSP's `mk_hyb_file.py` makes Android's (a port:
  the same trie, packing, alphabet and pattern tables), reads each back and compares it with its patterns, and writes
  the crate's languages, features and notices; `--import` copies the sources from AOSP and hyph-utf8.
- `HyphenatorMap`'s table is Android 16's: Greek, Dutch, Polish, Russian and Ukrainian hyphenate with patterns (Polish
  no longer by rule alone), the Indic languages keep two letters on each side.

### The wallpaper's color scheme library; `WallpaperColors` is Android's; clicks through a transparent window on Windows (stage 20)

- The library of the wallpaper's colors is `kompoz-wallpaper-color-scheme` (umbrella feature `wallpaper-color-scheme`,
  `kompoz::wallpaper_color_scheme`; Kotlin `dev.kompozr.wallpaper.color.scheme`, its Gradle module
  `:kompoz-wallpaper-color-scheme` with `KompozWallpaperColorScheme`), its Linux watch
  `linux::WallpaperColorScheme`: it was `kompoz-wallpaper-colors` (`wallpaper-colors`) with a `linux::WallpaperColors`,
  a name Android's `android.app.WallpaperColors` (kompoz-graphics' `material_color::wallpaper::WallpaperColors`) has
  too. The library is new since 0.4.0, so the rename breaks nothing released; `KOMPOZ_NO_WALLPAPER_COLORS`, 0.4.0's,
  keeps its name. In Kotlin, `WallpaperColors` written bare is now Android's class, as on Android (it needed an
  import while two items had the name). The three color scheme paths are as they were: the baseline,
  `dynamic_*_color_scheme` (the system's accent) and `wallpaper_*_color_scheme` (the wallpaper's, else the accent's,
  else the baseline).
- Windows: a transparent window shown through DirectComposition passes the clicks over what it doesn't draw to the
  window behind it, any program's, as a layered window does (and other platforms' transparent windows): where its
  last frame paints nothing (`DisplayFrame::paints_at`, `DisplayList::paints_at`: no drawing's box there, a fully
  transparent layer's left out), WM_NCHITTEST answers HTTRANSPARENT (the same thread's windows) and the window
  becomes WS_EX_LAYERED | WS_EX_TRANSPARENT (Windows' hit test passes it by: another program's window gets the
  click), a timer following the cursor until it is over what the window paints again or leaves it; a press of its
  own keeps the mouse; what a new frame paints under a resting cursor is followed too. The platforms are told each
  frame recorded (`Platform::frame_recorded`). Before, the DirectComposition window took every click over it.
- Tests: where a frame paints (translations, clips, invisible and translucent layers), the hit test's decision, the
  window's answers with no frame, a frame painting part of it and a press held (unit tests on Windows), and
  `chrome_windows`' real mouse clicking through the window to the test's own window behind it, its square's click
  its own (CI's real Windows; skipped under wine, where the window is layered).

### A mouse's drag step by step in scripts; a drag source's clicks and first drag (stage 20)

- A row with `Modifier.dragAndDropSource` before its background showed how it first looked: the source's drag
  shadow, recorded once into a layer that the row then drew, kept a selection or a drop highlight from showing.
  The content is recorded each time it draws, as Compose for desktop's `cachePicture` does.
- A source's first gesture missed its press: the default detector launches its mouse drag detector when the first
  event comes, and that launch ran only after the events that came with it (a mouse moved and pressed at once), so
  a first drag never started. The coroutines dispatched since the last input event now run before the next one,
  as a platform's event loop runs its work between two events (Compose for desktop's EDT).

- Scripts drive the mouse's primary button a command at a time: `mdown x y` (the mouse moved there, then pressed),
  `mmove x y`, `mup x y`, each with modifier keys as the mouse's other commands (`mdown ctrl 40 20`), so `wait` and
  `shot` go in the middle of a mouse's drag — a drop target's highlight under it, which `mdrag`'s drag in one step
  never showed.
- `Modifier.dragAndDropSource` on the same node as `clickable`/`combinedClickable` is tested and documented as
  Compose's: the mouse's clicks, double clicks and long clicks stay the clickable's in either order, only a drag past
  the touch slop dragging; a finger's press is the inner modifier's (both want it unconsumed): the source first, a
  finger clicks, double clicks and long clicks; the source last, its long press drags and its taps click nothing.

### Hyphenation, bulleted lists, the new text context menu and smart selection (stage 20)

- `Hyphens.Auto` hyphenates, as Android's Minikin does: its Knuth–Liang `Hyphenator` (`PatternHyphenator`, minimum
  prefix and suffix, hyphen edits for Polish, Catalan, Armenian, Hebrew and Arabic, words breaking after hard and soft
  hyphens) and `HyphenatorMap` with Android's languages and aliases (a locale's language, script, region and their
  fallbacks). The patterns are the platform's: Android's `.hyb` files, the libhyphen dictionaries Linux
  distributions install (UTF-8 and ISO 8859 ones), CoreFoundation's hyphenation on macOS and iOS; an app can add
  TeX patterns (`PatternHyphenator::from_tex`) or libhyphen ones for any language, or carry the `hyphenation-patterns`
  library's (below).
- Bulleted lists in an AnnotatedString (Compose's `Bullet`, `withBulletList`, `withBulletListItem`, `addBullet`,
  `pushBullet`), nested lists indented by both indentations, drawn as Android's CustomBulletSpan (a shape, size,
  padding, brush, alpha and draw style); `fromHtml`'s `<ul>`/`<li>` are bullets.
- Compose 1.12's new text context menu, behind `KompozFoundationFlags::is_new_context_menu_enabled` (off, as Compose
  for desktop's): `Modifier.appendTextContextMenuComponents` (a `TextContextMenuBuilderScope`'s `item`s and
  `separator`s) and `filterTextContextMenuComponents` around text fields and selection containers;
  `TextContextMenuProvider`s given as `LocalTextContextMenuDropdownProvider` and `LocalTextContextMenuToolbarProvider`
  show it. The default dropdown opens by a right click in Compose for desktop's look; the default toolbar, shown by a
  touch selection, is the host's text toolbar with the menu's standard items.
- Smart selection (Compose's `PlatformSelectionBehaviors`, `KompozFoundationFlags::is_smart_selection_enabled`, on):
  a long press's or a double click's selection in a text field or a selection container grows to the URL, email
  address or phone number it is in.

### The app's settings and data: Jetpack DataStore, a KompozR library (stage 20)

- `kompoz-datastore` (the umbrella's features `datastore`, and `datastore-serde` for its JSON serializer; both in
  `full`) is Jetpack DataStore 1.1+'s counterpart. Preferences DataStore: `preferencesDataStore(name)` (the app's
  store of a name, a singleton), `PreferenceDataStoreFactory.create(corruptionHandler, migrations, produceFile)`,
  `Preferences`, `MutablePreferences`, `Preferences.Key<T>` (Rust `PreferencesKey<T>`) made by
  `booleanPreferencesKey` … `byteArrayPreferencesKey`, `preferencesOf`, `mutablePreferencesOf`, `emptyPreferences`;
  `data: Flow<T>`, `edit { }` and `updateData { }`, atomic and serialized, throwing as Kotlin's (Rust's `try_edit`
  and `try_update_data` give a `Result<_, DataStoreError>`). Typed DataStore: `DataStore<T>` with its
  `Serializer<T>` (`defaultValue`, `readFrom`, `writeTo`), `DataStoreFactory.create(serializer, …, produceFile)`,
  `dataStore(fileName, serializer)`; `JsonSerializer` of serde's types behind the `serde` feature.
  `ReplaceFileCorruptionHandler`, `CorruptionException`, `DataMigration`; `dataStoreFile`,
  `preferencesDataStoreFile`, `dataStoreDirectory`.
- Written in Rust, with no androidx DataStore and no Gradle module: the preferences file is DataStore's own protocol
  buffer, byte for byte (a file androidx DataStore wrote is read and written back as it was), in DataStore's folder
  on Android (`filesDir/datastore`), the app's configuration folder by its id on Linux, Windows and macOS, the page's
  `localStorage` on the web. Each write goes to a scratch file, synced, renamed over the file, on the coroutines'
  workers; one store per file (a second is DataStore's `IllegalStateException`); one process.
- kompoz-coroutines: `Flow`'s `first()`, `firstOrNull()` and `catch { }` (kotlinx's; a downstream exception isn't
  caught).
- The Kotlin syntax: `a += b` / `a -= b` (and `*=` …) of an API type with the operator as a method (`plusAssign`,
  `minusAssign`, `timesAssign`) is its call, on a `val` or a lambda's `it` too, as Kotlin's (`settings.edit { it -=
  KEY }`; `ColorMatrix`'s `timesAssign`); before, only the user's own types' were.
- The showcase's DataStore check (`KOMPOZ_DATASTORE_CHECK=1`, on Android `cargo xtask android datastore-check`, a step
  of CI's emulator job): a file androidx DataStore wrote read from DataStore's folder, ten edits from as many
  coroutines, the file read back from the device in DataStore's bytes.
- Tests: the preferences codec against bytes androidx DataStore 1.2.1 wrote, protobuf's tolerances and corruptions;
  keys, equality and text of preferences; stores on the disk (kept and read back, one store per file, 100 increments
  from coroutines and threads, nothing written for an unchanged transform, nested updates, corruption with and without
  a handler, migrations, failed writes, the data flow, `collectAsState` in a composition, typed and JSON stores); the
  guide's settings screen in Kotlin and Rust.

### Double clicks: the system's double click time, a touchpad's double tap, scripts in real time (stage 20)

- Linux follows the desktop's mouse settings as the view configuration (`Platform::metrics_updated`), live: KDE
  Plasma's kdeglobals `[KDE]` `DoubleClickInterval`, `StartDragDist` and `CursorBlinkRate` (followed with inotify as
  KConfig writes the file anew; Qt's defaults for a key not set), GSettings' `org.gnome.desktop.peripherals.mouse`
  `double-click` and `drag-threshold` and `org.gnome.desktop.interface` `cursor-blink`/`cursor-blink-time` through
  the settings portal, and on X11 the XSETTINGS manager's `Net/DoubleClickTime`, `Net/DoubleClickDistance`,
  `Net/DndDragThreshold`, `Net/CursorBlink` and `Net/CursorBlinkTime` (its property, its MANAGER message, its window's
  destruction followed). Where none says, 400 ms (GTK's, GNOME's, Qt's and KDE's default): before, Compose's fixed
  300 ms made two clicks 350 ms apart two clicks on a desktop set to 400. macOS reads `NSEvent.doubleClickInterval`.
  `DesktopServices` gives `pointer()`, `view_configuration(scale)` and `set_xsettings`; `DesktopOptions` has
  `kdeglobals` (`KdeGlobalsOptions`); `linux::pointer_settings` holds the parsers.
- Linux's pointer and touch events carry the compositor's (`wl_pointer`/`wl_touch` `time`) or the X server's (XI2)
  own time, placed on the monotonic clock by the smallest delay seen, as Compose takes AWT's `MouseEvent.when`. A
  touchpad's tap-to-click double tap on Wayland was a click (libinput sends the first tap's release held back, with
  the second press right behind it: read as they arrived, under Compose's 40 ms double tap minimum time); the third
  tap made the double click.
- Scripts: each command's input is at the time it runs (not the last frame's): after `realtime` the clicks of an app
  of windows' window, and the one in `realtime`'s own step, came at the virtual clock's time, the double tap's timeout
  running out as the clock jumped (two clicks 100 ms apart were two clicks). A window the app's script hands commands
  to goes on in real time with it (`AppCore::set_script_real_time`, `script_real_time`).
- Tests: the kdeglobals, XSETTINGS (both byte orders) and portal parsers, the sources' order, the view configuration
  they make, kdeglobals followed as it is moved in, the desktop services' metrics and view configuration (portal,
  XSETTINGS, kdeglobals), an XSETTINGS manager's coming, change and going on a display (the desktop's manager only
  read where there is one); the event clock (spacing kept, the smallest delay, the wrap) and XI2's times; a
  touchpad's libinput-timed double tap a double click at its own times, a click at arrival times; headless scripts'
  clicks on a double-clickable in virtual and real time, an app of windows' too, and two clicks 350 ms apart a double
  click with a 400 ms setting reaching the view configuration.

### Transparent windows on Windows through DirectComposition; Metal's archive kept across starts; the hosted check apps' permissions (stage 20)

- Windows: a transparent window is shown through DirectComposition from its start (made without a redirection
  surface, its frames in a premultiplied composition swapchain, the device making no swapchain of its own): no frame
  is read back where the renderer's adapter shares its textures (a layered window read the whole frame back at every
  changed frame), and it can have native layers like a normal window. It is layered only where DirectComposition
  can't be had (wine).
- Metal: the pipeline archive's file records the keys of the pipelines compiled into it; a pipeline recorded there
  that Metal doesn't find in the archive read back (a fragment function specialized by constants) no longer makes a
  new archive and the file written again at every start. `KOMPOZ_GPU_TRACE=1` counts the pipelines taken from the
  archive and those recorded but not found.
- Android: the showcase's own permissions (the network, the microphone, the location, all files access) are merged
  into the showcase alone (`app/src/showcase/AndroidManifest.xml`); the check apps the showcase's Gradle project
  hosts (`-Pkompozr.crate=webview`, `filekit`, `videowindow`) ask for their modules' permissions alone, as a real
  app does, and `cargo xtask android webview-check`, `filekit-check` and `window-check` check it after building.
- `cargo xtask components-list` lists each composable, modifier and state function under the public module that
  names it, not the private module it is defined in (`rememberNotification` at kompoz-notifications' root, not
  under `data`); docs/components.md and its Turkish twin follow.
- Direct3D 11's cold start measured on CI (220-280 ms against 97-111 ms warm, on WARP): prebuilt DXBC is not shipped
  (only Windows' fxc makes it); docs/limits.md says why. The .deb's WPE WebKit name (`libwpewebkit-2.0-1`) checked
  in Debian's package index: forky and sid have one new enough, trixie's (2.48) is too old, bookworm has none.

### Files' MIME types and icons, a huge text file's viewer, PDF pages: four KompozR libraries (stage 20)

- `mime` (kompoz-mime): Android's `MimeTypeMap` (`getSingleton`, `getMimeTypeFromExtension`,
  `getExtensionFromMimeType`, `hasMimeType`, `hasExtension`, `getFileExtensionFromUrl`) on every platform, its table
  Android's with a few common types added, and `URLConnection`'s guesses: `guessContentTypeFromName` (extensions,
  `.tar.gz` and such, names like `Makefile` and `.bashrc`), `guessContentTypeFromBytes` (magic numbers: images, audio
  and video containers, PDF, the ZIP-made formats, archives, executables, fonts, SQLite, text) and
  `guessContentTypeFromFile`; `normalizeMimeType`, `compareMimeTypes`, `MIME_TYPE_DIR`. FileKit's
  `PlatformFile.mimeType()` reads it (the `filekit` feature enables `mime`).
- `file-icons` (kompoz-file-icons): `FileType` (`Folder`, `Image`, `Video`, `Audio`, `Pdf`, `Archive`, `Code`, `Text`,
  `Document`, `Spreadsheet`, `Presentation`, `Ebook`, `Apk`, `Font`, `Executable`, `DiskImage`, `Calendar`, `Contact`,
  `Email`, `Subtitles`, `Database`, `Model`, `Key`, `Unknown`) of a MIME type, a name, both or a file's bytes, and its
  Material icon in each theme (`filledIcon()` … `twoToneIcon()`, each with its `icons-<theme>` feature).
- `textviewer` (kompoz-textviewer): `TextViewer(state)` with `rememberTextViewerState(path)` or of a `TextDocument`
  (bytes, or an app's `TextDocumentSource`): a file never read whole — its rows found off the UI thread in pieces,
  read when shown, long lines cut into rows —, line numbers in a gutter that stays as the text scrolls sideways, soft
  wrap, selection and copy, a scrollbar, monospace; simple line-by-line highlighting (`SyntaxLanguage`: 23 languages
  by file name or `#!`, a language of one's own); search off the UI thread (`search`, `nextMatch`, `previousMatch`,
  `selectMatch`, `scrollToLine`).
- `pdf` (kompoz-pdf): Android's `PdfRenderer` API — `PdfRenderer.open`/`openWithPassword`, `pageCount`, `openPage`,
  `PdfPage.render(width, height, mode)` and `renderScaled` to an `ImageBitmap` — and `rememberPdfDocument`,
  `rememberPdfPage`, `PdfPageImage`. Android's own `PdfRenderer` (Gradle module `:kompoz-pdf`); on the desktops PDFium
  or Poppler's GLib API loaded at run time (`[[package.metadata.kompoz.system]]`), else `PdfError.Unsupported`; none
  on the web. `setPdfBackend` takes an app's own engine.
- Docs: the guide's platform-services chapter (en, tr) and its examples, the features tables, the limits, samples.
- Tests: the MIME table and guesses by name and bytes; file types and every theme's icons; documents' rows across
  blocks, long lines, pieces read, highlighting state across rows, search; the viewer composed (rows shown lazily,
  line numbers, scrolling to a line, search and its matches, a file that can't be opened); PDF over a test's engine
  and over the system's (Poppler here), pixels checked; the composables over both.

### Dates and times in the user's language, zone and clock; a picked folder's access kept (stage 20)

- `java.text.DateFormat` (Rust: `kompoz::runtime::kt::DateFormat`): `date_instance`, `time_instance`,
  `date_time_instance` (and their `_for(…, locale)` forms, `instance()`) with `SHORT`, `MEDIUM`, `LONG`, `FULL`,
  writing CLDR 48's patterns through ICU4X (`tr`: `26.12.2026 05:21`; `en-US`: `Dec 26, 2026, 5:21 AM`); short and
  medium times follow the user's 12/24-hour clock as Android's do. `DateTimePatternGenerator.getBestPattern`.
  `format` takes a `SystemTime`, a `Date` or epoch milliseconds; `cldr_to_java_pattern`.
- Android's `android.text.format.DateFormat` (Rust: `kompoz::ui::text_format::AndroidDateFormat`):
  `is24HourFormat`, `getBestDateTimePattern`, `getDateFormat`/`getMediumDateFormat`/`getLongDateFormat`/
  `getTimeFormat`, `format`; and `DateUtils`: `formatDateTime` by Android's flags (its skeletons, the year when it
  isn't this year's, abbreviated hours on the hour), `getRelativeTimeSpanString` (all three forms: "5 minutes ago",
  "In 3 hours", "Yesterday", "Evvelsi gün", a date a week or more away, weeks), `formatSameDayTime`, `isToday`.
  The relative times are CLDR's in every locale ICU has, generated from ICU's data by `cargo xtask
  cldr-relative-time` (`relative_l10n.txt`), with ICU4X's plural rules and digits.
- In a composition: `remember_date_format(date_style, time_style)` and `relative_time_span_string(…)` write again as
  the app's language, the system's time zone or its clock change.
- The system's time zone and clock followed on every platform: Android's `ACTION_TIME_CHANGED` and
  `Settings.System.TIME_12_24`; macOS's current locale's hours (its "24-hour time"); GNOME's `clock-format` through
  the settings portal and `/etc/localtime` watched with inotify on Linux (a zone asked for is checked again at most
  once a second anyway, its `TZif` file's transitions and POSIX footer read); Windows' time format, asked again on
  `intl`; the page's zone read again as it is shown or focused on the web.
- kompoz-filekit: a folder picked on Android keeps its access for later runs — `bookmark_data()` persists the grant
  of the folder's tree URI (a folder picker grants the tree, not its document URI; before, Android refused and the
  error was swallowed); a grant that can't be kept is logged. `ContentFiles.persist` returns a `Result`.
- Tests: the styles' CLDR patterns in several locales, a zone's daylight time from a TZif fixture (New York's 2006
  and 2007 transitions, its footer after them), skeletons, Android's flags and relative spans in English, Turkish,
  German and Russian (plural forms), Turkish capitals, the composition made again as the language and the clock
  change, the zone watcher, the portal's clock; the filekit emulator check now asserts the picked folder's tree grant
  is persisted (`dumpsys activity permissions`) after the app ends.

### Compose's Painter; ui.graphics.shadow's Shadow; the Kotlin and Rust syntaxes' last gaps; each library's own class names; nothing run at macro time (stage 20)

- `Painter` has Compose's shape: `intrinsic_size`, `on_draw(&self, &mut DrawScope)` and the hooks `apply_alpha`,
  `apply_color_filter` and `apply_layout_direction` (each `-> bool`, `false` by default), which the provided `draw`
  offers the alpha, the color filter and the layout direction to before it makes a layer for what the painter didn't
  take, as Compose's `Painter.draw` does. A Kotlin `object : Painter()` or class overriding `DrawScope.onDraw()`,
  `applyAlpha`, `applyColorFilter` or `applyLayoutDirection` implements the trait whole. `AppliedPaint` keeps what a
  painter took; the built-in painters (bitmap, color, brush, vector, Coil's, the QR code's, SVG's) take their alpha
  and filter through it. `ColorPainter` is no longer `Copy`. The showcase's rings painter is Kotlin again, and the
  sample app's GraphicsForms runs whole in kotlin_material_sources.rs.
- Compose's `androidx.compose.ui.graphics.shadow.Shadow` is `ShapeShadow` (radius, spread, offset in dp; a color or
  a brush, an alpha, a blend mode; a solid brush its color, the alpha within 0..1): `Shadow(radius = …)` and
  `Shadow(radius = …, brush = …)` in Kotlin, `ShapeShadow(…)`/`shape_shadow_of_brush(…)` in Rust,
  `lerp_shape_shadow`. `Modifier.dropShadow`, `innerShadow` and a style's `dropShadow`/`innerShadow` take it (they
  took text's pixel `Shadow`), turned into pixels at the density where they draw. `lerp_brush_nullable` is Compose's
  `Interpolatable.lerp` of two brushes either missing.
- Int's and Long's `sign` and `absoluteValue` in Kotlin (kt's `KtInteger`).
- `AnnotatedString.Builder()`, `AnnotatedString.Builder(capacity)`, `AnnotatedString.Builder(text: String)` and
  `AnnotatedString.Builder(text: AnnotatedString)` (Rust's `new`, `with_capacity`, `of_text`, `of_annotated`): a
  nested type's constructor called by `Owner.Nested(…)` gives the local its type, its members known.
- An indexed array field's element has its type (`ColorMatrix().values[1].toInt()`).
- A `Set` where an `Iterable` or a `Collection` is taken, of the same elements or narrower ones (`Set<Dog>` as
  `Iterable<Animal>`): its elements in a list, each made the wider type.
- A value smart-cast to a case the API has as an enum's variant (`is EditCommand.CommitText` in a `when` or an
  `if`) reads the variant's fields as its properties (`command.text`, `command.newCursorPosition`).
- `val X = compositionLocalOf(structuralEqualityPolicy()) { … }` is a `static`, as the policy is a `const fn`'s call
  (a const function's arguments may be such calls themselves); `kompozitionLocalOf(policy, defaultFactory)` and
  the locals' `defaultFactory` parameters have Compose's names.
- `retain { … }` (and `retain(keys) { … }`) of a value implementing `RetainObserver` — a class of the file or an
  API type — is `retain_observer` (`retain_observer_keyed`): it is told its callbacks, as Compose's `retain` tells
  them.
- ScrollForms' `try { … } finally { … }` is written as the sample writes it, and AppShellForms' desktop `MenuBar`
  (`CheckboxItem`, `RadioButtonItem`, `Item` with key shortcuts) runs in its Kotlin test.
- `remember_view_model_store_nav_entry_decorator_removing` is `#[deprecated]` with Compose's message.
- A lambda given to a local of a function type taking a function (`label("ad") { "-$it" }` of a
  `(String, (Int) -> String) -> Unit`) is typed as that parameter and shared as its closure holds it.
- A call of an API function with a single type parameter and its type argument written (`spring<Float>()`,
  `mutableStateListOf<Int>()`) is typed by it, whatever its result's type is.
- `KeyframesSpec` and `KeyframesWithSplineSpec` are `Clone`: a clone is the same spec, equal to it (Kotlin's
  reference to the one object, which a lambda capturing it holds); another spec, even of the same keyframes, isn't.
- A last unnamed closure (or async block) of a call goes where Kotlin's trailing lambda goes: the last parameter when
  that may take a function (an `impl Trait`, a generic parameter, a function pointer: `Layout`'s measure policy),
  else the last parameter taking a closure as written (`DropdownMenuItem(|| Text("a"), || pick())` gives `on_click`,
  the parameters after it left to their defaults). The API index's `fn`/`kompozable`/`method` lines say where it
  goes when that is before the last parameter (`rrddddddd:1`).
- An argument written `None` is the parameter's own (`__kz_none_x`): an `Option<Option<T>>`'s outer `None`, which
  was ambiguous; `Some(None)` the inner one.
- A closure given in `Some(Rc::new(…))` (`Arc::new` too) to a call is remembered by what it captures, as Compose
  remembers a nullable lambda: the `Option` is the same one while the captures are, and a composable taking an
  `Option` of a shared handle compares it by instance, so it is skipped. The closure captures clones of what it
  uses, as other closures given to calls do.
- A positional call of what isn't a builder (a plain PascalCase function, a tuple struct, a variant) takes each
  argument as the callee's parameter's type, as a plain call does: `Some(Rc::new(|| …))` coerces to an
  `Option<Rc<dyn Fn()>>`, a `&String` to a `&str`, a closure to a function pointer.
- The names a value's `::class` gives an API type Kotlin names otherwise than Rust (`ImageVector.Builder`,
  `AsyncImagePainter.State`) come from each library's own index fragment: the Kotlin syntax hands the runtime those
  of the libraries a crate depends on where it asks a value's class (`kt::kt_api_renamed`); kompoz-runtime's table
  holds only its own types and names no other crate.
- The macros' fragments are found from the files cargo reads — Cargo.lock, the manifests (members, path and
  workspace dependencies, `[patch]`), cargo's config (`[patch]`, vendored directory sources) and the downloaded
  packages —, running nothing: no `cargo metadata` in the compiler's process. A library compiled as a dependency
  (a downloaded or vendored package) resolves its own dependencies (see "KompozR as a git dependency builds from a
  cold start").
- `Icons::Filled::Alarm()` (an extended icon) without the `icons-filled` feature fails with "an extended icon of
  `Icons::Filled` needs the `icons-filled` library (feature `icons-filled` of `kompoz`)", as the Kotlin syntax's
  `Icons.Filled.Alarm` does (`Icons::AutoMirrored::Filled` too): the umbrella has a placeholder of each extended
  filled icon's name then, generated from the extended set's data.
- Tests: trailing closures to a parameter before the last (a composable's, a function's), `None` for an
  `Option<Option<T>>` (named, positional, a function's), a nullable lambda memoized (its child skipped until a
  capture changes), positional calls of a function and a tuple struct coerced; a renamed API class's `::class`
  names; the resolve from lock files, manifests, globs, vendored sources and a downloaded package's app lock; the
  index's `:N` and the trailing position of signatures; the missing-icon-theme probe of `cargo xtask features` with
  Rust's extended icons.

### `retain { }`; scopes recomposed in the slot table's order; const policies; Java's hexadecimal floats (stage 20)

- Compose's runtime-retain: `retain { … }` and `retain(keys) { … }` (Rust: `retain`, `retain_keyed`; a value told
  `RetainObserver`'s callbacks through `retain_observer`/`retain_observer_keyed`) keep a value as `remember` does and
  also while its content is away, if its `RetainedValuesStore` retains then, giving the same object back when the
  content returns. `RetainedValuesStore`, `ForgetfulRetainedValuesStore` (the default `LocalRetainedValuesStore`),
  `ManagedRetainedValuesStore` (enable/disable retaining, `dispose`), `LocalRetainedValuesStoreProvider`,
  `retainManagedRetainedValuesStore`, `RetainedValuesStoreRegistry` (a store per key, `clearChild`,
  `clearChildren`, `dispose`) and `retainRetainedValuesStoreRegistry`, `RetainedEffect` with `onRetire`, as Compose
  1.12's: a value's place is its call's composite key, its type and its keys; a provider's store is told its content
  entered at the end of the frame (the root composition's recomposer runs frame-end callbacks, Compose's
  `scheduleFrameEndCallback`) and that it is about to exit before its values exit. Samples in kompoz-runtime's
  `samples/retain.kr`.
- The recomposer restarts invalid scopes in the slot table's order (Compose's invalidations sorted by location): a
  deep scope called early before a shallow one called after it, an outer scope before those inside it; a scope
  invalidated behind the pass runs after the ones ahead.
- `structural_equality_policy` and `never_equal_policy` are `const fn`s: a local made with a policy
  (`kompozition_local_of_with_policy(structural_equality_policy(), …)`) can be a `static`.
- Kotlin's `String.toDouble()`/`toFloat()` (and `…OrNull`) and `NavType`'s float and double arguments read Java's
  hexadecimal floats (`0x1.8p1`), rounded once to the nearest double or float as Java's `parseDouble`/`parseFloat`
  (through the subnormals); a second sign (`+-1`) is refused.
- Alignments are written as Compose's `toString()` (`Debug` and Kotlin's text): `Horizontal(bias=-1.0)`,
  `Vertical(bias=1.0)`, `BiasAlignment(horizontalBias=-1.0, verticalBias=-1.0)`, `BiasAbsoluteAlignment(…)`.
- The semantics' reading order works out each node's bounds in the window once, not in every comparison.
- Tests: retained values under the forgetful, managed and registry stores, keys, two values of a type at one place,
  a store changing under a value, a cancelled composition's unused value, `RetainedEffect`; restart order (by slot
  table, behind the pass); static locals of both policies; hexadecimal floats' rounding, range ends and refusals;
  alignments' text; the reading order's rows on bounds given once.

### Media gaps (stage 20)

- kompoz-audio's AAudio output tested on an Android emulator with sound: `cargo xtask android audio-check` (CI's
  android-emulator job, the emulator cold, without `-noaudio`, its sound card written to a WAV file by QEMU's wav
  driver) runs the real-output test on AAudio, loud (`KOMPOZ_AUDIO_AUDIBLE=1`), with the music stream at its most,
  then finds its 440 Hz tone in what the run added to the file. The test keeps what is heard (the timestamp) to real
  time, the head running ahead of it by the device's buffer.
- KompozR's own decoders are codec libraries, one crate per codec family, which an app adds only where it plays that
  codec itself (the media-codecs unit; nobody builds or carries a decoder they didn't add): `kompoz-media-codec-av1`
  (AV1; its assembly needs nasm), `-vpx` (VP8, VP9), `-theora`, `-opus`, `-vorbis`, `-flac` and `-mp3` (MPEG audio
  Layers I to III), each the umbrella's `media-codecs-<family>` (`media-codecs` all of them). They meet the engine
  through `kompoz-media-codec`, the codecs' contract (part of `media`): `VideoCodec`, `SoundCodec`, `PcmFormat`,
  `StreamLayout`, `DecodedFrame` and the Xiph lacing moved there (the engine names them where it did), the
  `VideoDecoder`, `SoundDecoder` and `PacketLengths` a codec library gives, and its registry: a library adds itself
  by being linked (`codec_library!` puts it into a linked section of the program, which the engine reads: no hook,
  nothing run at start, so the web's decoding worker finds them too); the umbrella anchors those its features add,
  an app on the crates directly with `link_codecs!`, and `add`/each crate's `register()` registers one where a
  program has no such section. kompoz-media-engine's features `av1`, `vpx`, `theora`, `opus`, `vorbis`, `flac` and
  `mp3` are gone, and kompoz-video's `av1`, `vpx` and `theora` with its `SoftwareFrame` trait: a codec library's
  `planar(frame)` describes its decoder's frame as kompoz-video's `PlanarFrame`. The engine reads Ogg's Theora pages
  and Theora's identification header itself (an Ogg Theora file is demuxed without the Theora library, its track
  then not KompozR's to play), and the threaded decoding module (`decoder-threads.wasm`) is built with the codec
  libraries the app links.
- `media` no longer turns on FileKit (breaking): an app of media alone carries no file dialogs (on Android no
  `:kompoz-filekit` module). The player's `open_file(PlatformFile)` is the media crates' integration with FileKit,
  there where the app adds it (`kompoz-media-engine`'s and `kompoz-media-player`'s `filekit` features, which the
  umbrella's `filekit` turns on); `VideoPlayerState::open_file_full` is a provided method. `#[named]` carries a
  method's `#[cfg]` to its builder and declarations; `cargo xtask features --check` knows optional integrations.
- A local file that doesn't open fails as ExoPlayer's FileDataSource does (Nucleus's mapping): missing, a folder or
  unreadable is `SourceError`, on the headless, clocked and software engines; a headless file that is no media is the
  source's too (it was `UnknownError`).
- An http(s) URL an engine can't fetch fails as ExoPlayer's HttpDataSource does: no answer (no connection, a timeout)
  is `NetworkError` (`ERROR_CODE_IO_NETWORK_CONNECTION_FAILED`), an answer that isn't 2xx `SourceError`
  (`ERROR_CODE_IO_BAD_HTTP_STATUS`), on KompozR's own engine (`kompoz_media_engine::http::get_media`; it said
  `SourceError` for both). The engines with no network — the headless platform's and the clocked engine of tests —
  fail such a URL as on a device offline, with `NetworkError` (the headless one said `UnknownError`, the clocked one
  `SourceError`), as the showcase's media check expects of every engine. The software engine's `SourceOpener` says
  why a source can't be read (breaking: `Result<…, (SessionErrorKind, String)>`, was an `Option`).
- The web's threaded decoding module as the kompoz tool builds it (`kompoz web build|serve --threads`, `dev web
  --threads`, now `kompoz package web --threads` too, which puts `decoder-threads.wasm` in the page's archive): of
  the codec libraries the app links, kompoz-web-decoder taken from the KompozR the app has kompoz-media from; an app
  without kompoz-media gets none. Documented in docs/reference's software video decoders.
- Linux: an open that stalled at times with neither media nor an error, a short file more often and a busy machine
  most (the gstreamer_player test `kompoz_sound_decoders_play_and_seek` one run in eight under load): uridecodebin3
  starts its source before its decodebin3 is in PAUSED, whose input, added then, stayed in READY and lost the
  stream's start, caps and segment. The engine brings decodebin3 to its parent's state as the source is added.
- A session reports its tracks before it is ready, as ExoPlayer's onTracksChanged comes before STATE_READY: the
  state ready knows them (GStreamer's and the clocked engine reported them after, and the UI thread could take the
  two apart, a player with media and no tracks; KompozR's own engine already did). Every engine now does: Windows'
  Media Foundation engine (its container's default audio track chosen as it gets ready, a change meanwhile in
  those tracks or reported after them), macOS' AVFoundation one, Android's MediaCodec engine and ExoPlayer's
  (its `nativeReady` tracks; a queued item's transition still before its tracks, as onMediaItemTransition before
  onTracksChanged), the web's element (its tracks' record before ready), adaptive streams (their manifest's tracks
  before anything is appended) and KompozR's decoding there. `SessionListener::on_tracks_and_ready` reports both,
  queued together: nothing another thread reports comes between them.
- kompoz-mpv: every instance starts with the app's name as its `audio-client-name` (the system's mixers list it by the
  app's name, not "mpv"); the app's own option wins.
- docs/limits: the GStreamer packages' hardware decoders per architecture (VA-API; NVDEC `nvcodec` on x86_64 and
  aarch64; V4L2 stateless `v4l2codecs` on aarch64 and ARMv7) and gst-libav's FFmpeg linked in, as the packages'
  next build makes them.

### Kotlin gaps the samples found, closed (stage 20)

- A public type's `new` is Kotlin's constructor of it where no other function of its crate is named as the type
  (`SaveableStateRegistry(null)`, `LazyLayoutPinnedItemList()`, `SpringSpec(…)`; a doc line still gives its
  parameters Kotlin's names): `Type.new(…)` is gone from Kotlin. A fun interface's constructor and an anonymous
  object of an interface outside the prelude (`OffsetProvider { … }`, `object : LazyLayoutItemProvider { … }`) name
  it by its path.
- A public field of a public struct (one not `#[derive(KotlinProperties)]`) is Kotlin's property of it, read as the
  field (Markdown's `block.isTight`, `TextContextMenuAction.enabled`); writing it is an error saying to make a new
  value. `kompoz-kotlin-index` is 1.2: a new record, `field`; 1.1 fragments are read as before.
- Infix calls bind as Kotlin's do, looser than `+` and tighter than ranges' `in`, comparisons and `?:`:
  `fadeIn() + slideIn() togetherWith fadeOut()` is `(fadeIn() + slideIn()) togetherWith fadeOut()`, a receiver of a
  looser operator parenthesized in the Rust.
- `Set` and `Map` have Kotlin's `plus` and `minus` (an element, a collection, a pair, a map, keys: `setOf(1, 2) + 3`,
  `map - listOf("a")`, `map + mapOf(…)`), and `+=`/`-=` of a read-only collection's `var` makes a new one
  (`KtSetExt::set_plus`, `set_minus`, …, `KtMapExt::plus_map`, `plus_pairs`, `minus_keys`).
- A wildcard import of a package names its classes renamed for another package's (`import dev.kompozr.material3.*`
  makes `WindowWidthSizeClass` Material 3's, as Compose's `windowsizeclass` import does); two such imports of one name
  are an error saying to import the one meant (the adaptive samples import window-core's `WindowSizeClass`).
- The corner shapes take Compose's overloads by parameter name and type: `RoundedCornerShape(topStart = 4.dp)`,
  `RoundedCornerShape(50)` (percent), `RoundedCornerShape(4f)` (pixels), `RoundedCornerShape(size = 2.dp)`, four
  `CornerSize`s, and the cut and absolute shapes alike; `CornerSize(12.dp)`, `CornerSize(4f)`, `CornerSize(percent =
  10)`.
- `Arrangement.spacedBy(space, alignment)` and `aligned(alignment)` are Compose's overloads by the alignment's axis
  (`spacedBy(space: Dp, alignment: Alignment.Horizontal): Arrangement.Horizontal`, the vertical one; Rust's
  `spaced_by_horizontal`, `spaced_by_vertical`, `aligned_horizontal`, `aligned_vertical`, the generic
  `spaced_by_aligned` and `aligned` kept for Rust). `Arrangement.HorizontalOrVertical` is a type a `.kr` file writes
  (`val a: Arrangement.HorizontalOrVertical = Arrangement.spacedBy(8.dp)`, given to a Row and a Column alike): Rust's
  `HorizontalOrVerticalArrangement` without an axis, of a new axis `HorizontalOrVertical`, converting into a Row's
  and a Column's.
- Nested types by Compose's names: `UiMediaScope.Posture`, `UiMediaScope.PointerPrecision`,
  `UiMediaScope.KeyboardKind`, `UiMediaScope.ViewingDistance`, `AnnotatedString.Range`, `IntervalList.Interval`
  (their Rust names kept: the prelude's `Posture` is still material3-adaptive's, `Interval` the graphics'). An
  import of a nested class (`import dev.kompozr.ui.UiMediaScope.KeyboardKind`) names it alone, as Kotlin's does;
  the showcase imports the media query's three so. The index and the editors tell a crate's own renamed type from
  another crate's of the Rust name, and a file's standard `Range` (`std::ops::Range`) from the text's.
- kompoz-lsp's hover of a resolved call shows its overload's samples only, each marked with the overload where the
  name has several (`For OutlinedTextField(state: TextFieldState, …)`); a name no call resolves shows every
  overload's.

### The guide's examples use no deprecated API (stage 20)

- Every `#[deprecated]` of the crates that mirror Compose and AndroidX checked against their sources (material3
  1.6.0-alpha01, material3-adaptive 1.4.0-alpha03, window-core 1.5.0, lifecycle 2.11, navigation3 1.2,
  material-icons 1.7.8): each is one Compose deprecates too. The value-based `TextField`, `OutlinedTextField`
  (`StringTextField`, `StringOutlinedTextField`, …), `Slider` and `RangeSlider` stay deprecated: material3 1.6
  deprecates them for the state-based ones. Four messages are now Compose's word for word (`SwipeToDismissBoxState`'s
  `confirmValueChange`, `enterAlwaysSearchBarScrollBehavior`'s offsets, `ViewModelStoreNavEntryDecorator`'s store
  and its `…Defaults`).
- The guide's text field (part 5), haptics slider and mpv seek bar (part 10) use the state-based field and slider,
  as Compose's samples do (`rememberTextFieldState()` with `InputTransformation.maxLength(20)`,
  `rememberSliderState()`), so an app that follows the guide builds with warnings denied; the guide's tests allow
  no deprecated use any more.
- `cargo xtask docs --check` refuses what would let a deprecated API's use through in the guide's examples crate
  (`allow(deprecated)` or `expect(deprecated)` in its Rust, `@Suppress("DEPRECATION")` in its Kotlin): CI builds
  the crate with warnings denied, so none of its examples can use one.

### Wayland: the window's commits between the driver's presents; a broken connection ends quietly (stage 20)

- A downstream app (KDE Plasma's Wayland session, Intel's Mesa Vulkan driver, picture-in-picture rebuilding its
  window's GPU device) lost its connection to a protocol error — `wp_linux_drm_syncobj_surface_v1` error 5,
  "explicit sync is used, but no release point is set" — and then crashed as it closed. The driver's WSI presents
  each frame from the render thread with its explicit sync points (an acquire point, a release point, the buffer, the
  commit on the window's `wl_surface`), while the Wayland platform committed the same surface from the UI thread
  (after each frame, for a picture-in-picture layer's size and drag, a panel's keyboard, the icon, the resizable
  bounds): one landing between the two points committed the acquire point alone. Those commits are made on the
  thread that presents the frames now, after the frames handed over before, never inside a present: the core tells
  the platform where the frames are presented while the window's device lives (`Platform::presenting`, a
  `PresentThread`: given just after the device starts, taken back once it is let go, before the window closes —
  around each window picture-in-picture opens anew too), and a commit sent from there is gated by the surface's life
  and the connection's (nothing once either is gone).
- The crash: the protocol error names the object's interface, the driver's own table, and the driver is unloaded
  with the device; closing the window then flushed the broken connection, whose error was asked of libwayland again
  and its interface's name read from the unloaded library (SIGSEGV). The connection keeps what broke it as it was
  first seen and tells that from then on, and reads an interface's name only where the table and the name are in a
  loaded library (`dladdr`): flushes, requests and objects dropped after the break are quiet.
- Tests: kompoz-platform's `app_core` test holds a frame on the render thread while the platform commits (as a slow
  rebuild does) and checks the commit runs on the render thread after that frame's present, before and after
  picture-in-picture rebuilds the window's device, and the order of the platform's `presenting` calls around the
  window's closing; the Wayland FFI's unit tests send a commit from another thread to a fake compositor's socket
  (read off the wire; nothing once the gate is closed or the display disconnected), break the connection with a
  protocol error on the surface and check the error is told, kept and that what follows is quiet, and that an
  interface's name is never read from memory outside a loaded object.

### Graphics: SVG text, images, filters, masks, patterns and markers; one vector drawable reader; paths the same kept or not; images decoded smaller as they come (stage 20)

- SVG pictures draw what Skia's SVG module leaves out or never had: text (`text`, `tspan` with its x, y, dx, dy and
  rotate lists, `textPath`; text-anchor, fonts, letter and word spacing, fills and strokes of colors, gradients and
  patterns; blanks collapsed unless `xml:space="preserve"`), images (`data:` URLs, base64 or not, and files beside
  the SVG read by its resource reader; pictures and SVGs of their own, fitted as `preserveAspectRatio` says), a
  `foreignObject`'s SVG and its XHTML's text, a paragraph a block, masks (luminance or alpha, their units and rects),
  patterns (their tile drawn once at the pixels it covers, repeated; `href`, viewBox and content units), markers
  (start, mid and end at a path's vertices, `orient` auto and auto-start-reverse, `markerUnits`, viewBox, clipped
  unless overflow is visible) and filters: their region and primitives' subregions, named results, and
  `feGaussianBlur`, `feOffset`, `feColorMatrix`, `feFlood`, `feComposite` (arithmetic too), `feMerge`, `feBlend`
  (all sixteen modes), `feDropShadow`, `feComponentTransfer`, `feMorphology`, `feTile` and `feTurbulence`, done in
  linearRGB or sRGB as `color-interpolation-filters` says, each filtered picture kept for where it is drawn.

- One reader of Android vector drawables: an animated vector's drawable (animation-graphics' `AnimatedImageVector`,
  `animatedVectorResource`) is read by kompoz-resources' reader, the one `painterResource` and
  `decodeToImageVector` read with, as Android's resources read it (`element_to_android_image_vector`: color
  references resolved by the caller's resources, `tint` and `tintMode`, a miter limit of 4 where none is given,
  `#ARGB` with its alpha, Android's units for its size, a viewport that isn't positive or a radial gradient without
  a radius an error). The vector's `alpha` is no longer folded into its paths' alphas (Compose reads none).
  kompoz-graphics' own reader, `ImageVector::from_vector_xml` and `from_vector_xml_with`, is gone;
  `XmlResources` has a `density` (a px a dp unless it says otherwise) and `load_animated_vector_resource` takes
  the density its drawable's px sizes are read at (`animatedVectorResource` gives `LocalDensity`'s).
- GPU renderer: every path is placed where its origin goes to a 64th of a pixel, kept in the kept paths' mask or
  drawn into the frame's: a path's coverage is the same either way (a stroke's end pixels were a step of 255 apart
  between the two, as alpha 18 and 17 on an RTX). A bitmap's tile drawn over what it held copies it with the
  renderer's blit (`blit_at`), not a copy of its own.
- Images: a JPEG, a GIF and a BMP asked for smaller are now scaled down as their rows are decoded and never held
  whole, as PNG and WebP already were: a JPEG without `allowJpegDctScaling` (decoded at full size, each thread's
  band of rows averaged as it comes, the bands joined), whatever is left after a DCT-scaled JPEG's 1/8, a still
  GIF or an animated GIF's first frame (interlaced too), and BMP. The pixels are those of the whole picture
  averaged, to the bit. A 3000 x 2000 one decoded to 1/8 holds 0.4 to 1.9 MB at most instead of 24 MB.

### Android: foldables' posture, precision pointers, TV's pivot, reduced motion, edge to edge styles, old secrets (stage 20)

- A foldable's folds are read on Android (`KompozWindowLayout`: the device's WindowManager extensions,
  `androidx.window.extensions`, by reflection; no androidx.window dependency, the manifest's `uses-library` not
  required): kompoz-ui's `window_layout` (`FoldingFeature` with androidx.window's state, orientation, occlusion and
  separation, `resolve_posture`), the media scope's `folding_features()`, `KompozHost::set_folding_features`, the
  `Platform` trait's `folding_features()`. kompoz-material3-adaptive's posture comes from them (Compose's Android
  `calculatePosture`: tabletop, its hinges) and `collectFoldingFeaturesAsState()` is new.
- Material's precision pointer sizing follows Android's keyboards and mice (Compose's Android
  `EnsurePrecisionPointerListenersRegistered`): `MediaInfo::keyboard_and_mouse` (a new field),
  `UiMediaScope::has_keyboard_and_mouse()`.
- Android TV: `LocalBringIntoViewSpec`'s default is Compose's `PivotBringIntoViewSpec` where the media is seen from
  far (`FEATURE_LEANBACK` alone, as Compose's `isTvDevice`).
- The stretch overscroll makes no effect with the system's animations off (EdgeEffect's `TYPE_NONE`, from the
  effects' `MotionDurationScale`); kompoz-test's `KompozTestRule::empty_with_effect_context` (Compose's
  `createComposeRule(effectContext)`).
- Edge to edge styles (androidx.activity's EdgeToEdge.kt): `SystemBarStyle` (`auto`, `dark`, `light`),
  `DefaultLightScrim`, `DefaultDarkScrim` and `enableEdgeToEdge(statusBarStyle, navigationBarStyle)` on an activity,
  looked at again as the configuration changes; the showcase's bars follow its own dark switch. `PlatformCallbacks`'
  `system_bars_appearance` is replaced by `enable_edge_to_edge(EdgeToEdgeStyle)` (a break, acknowledged);
  `ActivityWindow::as_any` is new.
- kompoz-secrets: on Android, a secret kept before the store's service became the package name (under
  `app_process64`) moves to it the first time it is read (read, written under the new service, the old one deleted);
  setting or deleting it removes the old one too.

### Samples in hovers, Kotlin's type names in the editors (stage 20)

- Every composable with a Kotlin form (519 of KompozR's, in 45 crates) has a sample, as Compose's `@sample`s:
  Compose code in a `.kr` file of its crate's `samples/`, `@Sample(LazyColumn) @Kompozable fun
  LazyColumnSample() { … }` (474 sample functions in 119 files; one may name several composables). They are
  compiled by the umbrella's `kotlin_samples` test (generated by `cargo xtask kotlin-index`, resources from a
  `samples/kompozResources` folder included), so none goes stale; `cargo xtask kotlin-index` fails on a composable
  without one, a sample naming no composable of its crate and two samples of the same name.
- kompoz-lsp's hover and completion documentation show an item's samples in `kotlin` blocks after its parameters.
  `kompoz-docs-index` is 1.1: a new record, `sample <name> <code>`, after its item's `doc`; 1.0 files are read as
  before (kompoz-api-index's `docs::Mode::Reader`), and kompoz-api-index's `samples::read` reads `@Sample`
  functions from Kotlin source.
- The editors show types by the names a `.kr` file writes: `horizontalAlignment: Alignment.Horizontal`,
  `verticalArrangement: Arrangement.Vertical`, `Arrangement.HorizontalOrVertical` (the return type of
  `Arrangement.Center`, `SpaceEvenly`, `SpaceBetween`, `SpaceAround` and `spacedBy`, a new alias
  `HorizontalOrVerticalArrangement<A>` of `Arrangement<A>`), `AnnotatedString.Builder`, `LineBreak.Strategy`,
  `Placeable.PlacementScope` and 24 more nested types of Compose's, by the compiler's own table (the types'
  `Kotlin:` doc lines); the compiler takes these names in `.kr` code too. `cargo xtask kotlin-index` refuses a
  type's `Kotlin:` line that isn't a dotted name.
- `ResultEffect`'s `onResult` is a suspending lambda in Kotlin's syntax (a fun interface's lambda giving a future is
  read through its impl's generics); a suspending lambda that never returns (`PlatformTextInputInterceptor`'s)
  compiles. kompoz-pip's `PipControlsView`, composed by the core's frame only, is hidden from the documentation.

### Scripts and headless runs: strict commands, a sideways wheel, key names in any case, full screen that fills the screen, a single instance among themselves (stage 20)

- Every script command keeps to its form: a line with too few words, too many, or a word that isn't what it should
  be (a number, a name the command knows) is an error in the log naming the command and its form, and is left out
  (`kompoz: script: 'wheel 1 2 0 -10 5': expected wheel [modifiers] x y notches, or wheel [modifiers] x y dx dy`);
  a command not known lists those there are. Before, a missing or unreadable number was read as 0 and extra words
  were dropped, so `wheel x y 0 -10` turned the wheel by 0 without a word, and `resize 0 240`, an empty `shot` or
  an unknown `window` event did nothing silently.
- `wheel x y dx dy`: the wheel turned sideways (right positive) and up at once, as a platform's wheel tells it, beside
  `wheel x y notches` (up positive); `wheel x y 0 -10` is ten notches down. The mouse commands' modifier words are
  read in any case too (`click Ctrl 70 70`), and `shot` takes a path with blanks in double quotes.
- A script's `key` reads names, letters and modifier prefixes in any case: `key F11`, `key Ctrl+S`, `key Escape`
  (punctuation keys as they were). A key name it doesn't know is an error in the log that lists the names there are
  (`kompoz: script: unknown key 'F25' (the keys: enter, backspace, …)`); before, it was left out without a word.
- The headless platform places a window as a window manager would: full screen or maximized it fills the headless
  screen (`KOMPOZ_HEADLESS_SCREEN`, 1920x1080 by default) and has its own size back as it floats again, its new size
  told to the app (read back into a `Window`'s state). An app's own F11 (`LocalWindowFullscreen`) driven by a
  script's `key F11` takes the headless window full screen and back, the content reading both its state and its
  size. Before, the placement was kept but the window kept its size.
- `App::single_instance` on the headless platform: with `KOMPOZ_HEADLESS_SINGLE_INSTANCE=<group>`, headless runs of
  that group are a single instance among themselves (a later one hands its command line, directory and token to the
  first, which hears it through its `SecondInstanceHandler`, and ends with 0 before composing anything). They claim
  `<app id>.headless.<group>`, never the app's id, so a test never reaches the app the user has running nor another
  group's runs; without the variable each headless run is its own, as before. kompoz-single-instance's new
  `headless` test launches two such runs (and one of no group between them) and checks the handover.

### Documentation in hovers and completion, Kotlin's defaults, parameter hints after a call's completion (stage 20)

- kompoz-lsp's hover of an API item reads as Android Studio's: its declaration, its description, its parameters',
  its import and last, under a rule, `Rust: path`; a composable's or a `Unit` function's has no `Type: Unit`.
  Completion entries' documentation and signature help (the signature's and each parameter's) carry the
  description too. It is the item's Rust documentation written for a Kotlin reader by one rule
  (kompoz-api-index's `kotlin_text`): parameters by their Kotlin names, intra-doc links as Kotlin names, `None` /
  `Some(None)` of a parameter as "left out" / `null`, Rust code blocks, `# Safety` sections and link definitions
  left out; a parameter is listed with its description where one sentence is its own.
- Defaults as Kotlin writes them, in hovers, signature help and completion details alike: `PaddingValues(0.dp)`,
  `emptyList()`, `null`, `Alignment.Start`; a default chosen inside (`Option` with `None`) is the one the item's
  `Kotlin:` doc line states (`state: LazyListState = rememberLazyListState()`, the foundation's lazy lists, grids,
  staggered grids and pagers now say theirs). The lazy layouts' and pagers' `content_padding` default is written
  `PaddingValues::all(Dp(0.0))` (the same value).
- A new index file, `kompoz-index/docs.txt` (`kompoz-docs-index 1.0`), beside each library's `kotlin.txt`: written
  by `cargo xtask kotlin-index` for KompozR's crates (checked by `--check`), by hand for a third party's (checked
  against its fragment; example-charts has one). Only tools read it, never a build: `kotlin.txt`'s format is
  unchanged. About 2.8 MB across KompozR's packages (0.74 MB compressed; Material 3's and the foundation's ~0.11 MB
  each compressed), read by kompoz-lsp lazily, a crate's when one of its items is shown.
- Completion of a call taking arguments carries the command `editor.action.triggerParameterHints` for a client that
  says it runs it (`initializationOptions.commands`, or rust-analyzer's `experimental.commands`): VS Code's
  extension and the JetBrains plugin say so (the plugin runs it as the IDE's Parameter Info); Kate, which shows
  signature help in its completion list itself, gets none. Signature help answers in a trailing lambda's braces
  (`LazyColumn { | }`: its `content`).

### Completion writes the call; a bare name is Kotlin's error; each file's own kompoz-lsp (stage 20)

- kompoz-lsp's completion writes a function's or a composable's call, as Android Studio does, from its signature in
  the API index (or the app's own declaration): a trailing content lambda as braces (`LazyColumn { }`), the
  parameters without a default as named arguments in their order (`Text(text = )`, `Button(onClick = { }) { }`),
  `()` for none, `Name()` otherwise; nothing more for types, properties, values or where `(` or `{` follows. An
  editor that takes snippets gets the arguments as Tab stops and the cursor in the trailing lambda last; another the
  parentheses and braces. A function whose overloads differ in their required parameters lists one entry for each,
  told apart by their parameters beside the name (Material 3's two `Button`s: the second takes `shapes`); overloads
  writing the same call are one entry. In `kompoz!` blocks too; an import is added as before.
- The Kotlin generator reports a statement that does nothing as Kotlin does: a function's bare name is an error at
  the name, "function invocation `LazyColumn(...)` expected" (it was taken silently), and a class's without a
  companion object too; a value, a property, a comparison or a lambda left unused is a warning ("the expression is
  unused"). In the editors through kompoz-lsp, and in `cargo build`.
- The editors find `kompoz-lsp` for the file opened by one rule, `editors/server-lookup.json`, whose cases both
  editors' tests run: the setting, `KOMPOZ_LSP`, the newest built in the file's own Cargo workspace, the project's
  target directories, `PATH`, `~/.cargo/bin`. A checkout nested in the project (a git worktree) had the project's
  stale `kompoz-lsp`, and RustRover's LightEdit looked in its own configuration directory. The JetBrains plugin runs
  one server for each Cargo workspace, in it; and installed, updated or turned on without a restart it works at once
  in the files already open, `.kr` highlighting (the TextMate plugin read its bundles once, at startup) and
  kompoz-lsp's colors, errors and completion (the platform asked a provider loaded later about no open file), its
  servers stopped before it is turned off.

### Other people's libraries have their own Kotlin packages (stage 20)

- A library that isn't KompozR's own declares its Kotlin package in its index fragment: a `kotlin-package <package>
  <module>` record in `kompoz-index/kotlin.txt` (the module empty for the crate's package; one more record for each
  module that is a package of its own, `com.example.charts.axis`). An app that depends on it imports its names by
  that package (`import com.example.charts.LineChart`, `import com.example.charts.*`), checked as KompozR's own are.
  Until now such a library's names were given a package under `dev.kompozr` made from its crate's name, its own
  package was refused, and a name it shared with KompozR couldn't be reached from Kotlin.
- The rules, each a compile error that says what is wrong: a library can't claim `dev.kompozr.*`, `plyg.kompozr.*`,
  `androidx.*`, `kotlin.*`, `kotlinx.*`, `java.*`, `javax.*` or `android.*`; a library that isn't KompozR's own must
  declare its package (KompozR's own crates declare none); two libraries of one build with the same package, or the
  same fully-qualified name, are an error naming both.
- A name such a library shares with KompozR: the name written alone stays KompozR's (`Badge`, Material 3's), and is
  the library's in a file that imports it; where neither is in the prelude the name alone is the error that lists
  both imports. One query answers this for the generator and the language server (`kompoz_kotlin::candidates`).
- The generated Rust names such a library's items by their paths (`::example_charts::axis::AxisStyle`), from the
  fragment's `outside` records.
- A library of the workspace that the crate being compiled doesn't depend on: "`LineChart` needs the
  `example-charts` library", with the dependency to add; an import of its package says the same.
- kompoz-lsp: such a library's names complete with their package beside them and add the import; the import line
  completes its packages; the quick fix "Import com.example.charts.LineChart"; the hover shows the import.
- `kotlin.txt` has a format version, by kompoz-api-index's rule: `kompoz-kotlin-index 1.1` (`1` is 1.0, KompozR
  0.4.0's). A reader leaves out a newer minor's new kinds of record and refuses a newer major; KompozR's own checks
  are strict.
- kompoz-api-index: `fragment`, the one parser of `kotlin.txt` (typed records; `check`, what `kompoz index check`
  and `cargo xtask kotlin-index` run on a third party's fragment), and `packages`, the package rules. kompoz-kotlin,
  the catalog and the components list read fragments through it. `KOTLIN_HEADER` is deprecated (`fragment::header`) and
  `importable_module` is `fragment::Record::importable_module`.
- Tests: a third party's library and an app using it from `.kr` files (`crates/core/kompoz/tests/third-party`),
  headless; the record, each rule's error, the imports, completion, quick fix and hover.
- Docs: the libraries page (how to declare the package, the rules, the check) and the guide's Kotlin chapter.

### Compatibility warnings in the editors, on Cargo.toml's dependency lines, with quick fixes (stage 20)

- An app's `Cargo.toml` opened in an editor says where a KompozR library doesn't go with the rest, on the
  dependency's line (the version's string where it has one), from `kompoz`, in `kompoz doctor`'s words: `other-core`
  (an error: the library works with another core than the app's, and cargo refuses two cores), `two-cores` (an
  error), `two-versions` (a warning: a library in the graph twice) and `untested` (an information: a pair KompozR's
  CI never built together). Every way of writing a dependency is read: a version's string, an inline table, a
  `[dependencies.x]` table, dotted keys, target tables, a renamed package (`package = `), `workspace = true` (marked
  on the member's line, with the place of its version in the workspace's root manifest as related information).
  A `path` or `git` dependency is reported from the resolved graph only, never guessed from the matrix.
- Quick fixes, editing `Cargo.toml` alone, its comments and layout kept: **Use kompoz-camera 0.3.1, the newest one
  tested with core 0.3.0** (`isPreferred`: the version `kompoz add` writes), and, where the version is for a newer
  core, **Use KompozR's core 0.4.0, which kompoz-camera 0.4.0 works with**, which edits the core's dependencies and
  the app's other libraries that need another version with that core, naming them (and saying which has none).
- One rule: whether an app's packages go together is `kompoz-api-index`'s `compat::graph` (the packages of a graph,
  the problems with what to do in words and as data, the report as text and JSON, `Tested::version_for`, a
  requirement checked as written: `declared`). The `kompoz` tool's own copy is gone (kompoz-tool's `compat` module
  re-exports it), so `kompoz doctor`, `kompoz add` and the editors can't disagree. New beside it:
  `VersionReq::same`, `Matrix::versions_of` and `Matrix::cores`, `discover::locked` (an app's lock file: its
  KompozR packages and where cargo has them) and `discover::locked_metadata`, `quote_json`.
- Offline: the server runs `cargo metadata --offline --locked` in the manifest's folder (no network, no lock file
  written) when a manifest is opened and when a file is saved; where that fails (the manifest asks what the lock
  file hasn't, a package isn't on the disk) it reads `Cargo.lock` for the core and the `kompoz` package's folder
  (the tested set and the matrix) and checks each dependency as written. A line changed since the graph was
  resolved is checked as written too, so a fix clears its diagnostic at once. Before an app's first build nothing
  is known: nothing is said, and the server logs why once (`window/logMessage`).
- The editors: VS Code's extension gives the server `**/Cargo.toml` and starts it for a manifest naming a KompozR
  package (activated in a workspace with a `Cargo.toml`); the RustRover and CLion plugin does the same (the file's
  language told as `toml`); `kompoz-lsp --kate` installs a third highlighting definition, KompozR Cargo
  (`Cargo.toml` files, Kate's TOML rules), because Kate gives a server the documents of named highlighting modes and
  its TOML mode is every `.toml`, `.ini` and `.conf` file.
- A library the app doesn't have, added in one click: "`Icons.Filled.Add` needs the `icons` library (feature
  `icons` of `kompoz`)" (the generator's error of a library that is no dependency, rustc's of the umbrella's marker
  of a feature that is off) has the code `missing-library` in `.kr` files, `kompoz!` blocks and Rust, and the quick
  fix **Add the `icons` library**, which edits the app's `Cargo.toml` as `kompoz add icons` does: the feature in the
  `kompoz` dependency's `features` (a version alone made a table; an inline table, a list over several lines,
  dotted keys and a `[dependencies.kompoz]` table each edited in place), or, for an app with KompozR's crates
  directly, the library's crates at the end of `[dependencies]` from where the app's KompozR comes (the same
  checkout, the same Git revision, the version tested with the app's core). The rule and the edit are
  `kompoz-api-index`'s new `add` module (`needs`, `Needed::of`, `plan`, `enable`, `depend`, `source`, `Edit`), which
  the `kompoz` tool's `add` writes by too; the words of the error are made there (the generator's and the generated
  markers' alike) and read back there. The reader of a manifest's dependencies moved from kompoz-lsp to
  `kompoz-api-index`'s `dependencies` (it also gives a dependency's value, features, source keys and where its
  table ends); `graph::App` has the umbrella's folder.
- Tests: the rule's (kompoz-api-index), the manifest reader's and the fixes' (kompoz-lsp), the server's over LSP on
  an app whose packages are a directory source (the error, both fixes, the fix applied and the error gone; a stale
  lock file checked as written; no lock file), the missing library's over LSP with rust-analyzer (rustc's error of
  the umbrella's own marker, its code, the fix, the manifest written and the error gone), Kate's definition against
  Kate's TOML, the extension's and the plugin's rule for which manifests start the server.

### Sound played as it is written: Android's AudioTrack, a KompozR library (stage 20)

- `kompoz-audio` (the umbrella's `audio` feature, `kompoz::audio`; `media` builds on it): Android's
  `android.media.AudioTrack` in its streaming mode on every platform, with `AudioFormat` (and its builder: 8-, 16-,
  24-, 32-bit and float PCM, 4 to 192 kHz, one to eight channels, more than two mixed into two) and `AudioAttributes`
  (usage, content type, flags). `AudioTrack.Builder` (`setAudioAttributes`, `setAudioFormat`,
  `setBufferSizeInBytes`, `setTransferMode`, `setPerformanceMode`; KompozR's `setStreamName`), `getMinBufferSize`,
  `play`, `pause`, `flush`, `stop` (plays out what is written), `release`, `write` of a `ByteArray`, a `ShortArray`
  or a `FloatArray` with `WRITE_BLOCKING` or `WRITE_NON_BLOCKING`, from any thread; `getPlaybackHeadPosition`,
  `getUnderrunCount`, `getTimestamp`, the buffer's size in frames, `setVolume`. An underrun plays silence and the
  output keeps running. `build()` throws as Android's (Rust: `try_build()` gives the error).
- Its outputs: PulseAudio (PipeWire's too) on Linux, its library loaded as the app runs (no build dependency), the
  stream named for the app or by `setStreamName` and its `media.role` from the attributes (`KOMPOZ_AUDIO_SINK` names
  a sink); WASAPI's shared mode, event-driven, on Windows (the stream category from the attributes, the session
  named); Core Audio's default output on macOS; AAudio on Android (usage, content type, performance mode: low latency
  through MMAP where the device has it); an `AudioContext` on the web; on the headless platform a recorder pulling the
  samples in real time (`kompoz::audio::device::RecordingOutput`, which a test drives by hand through
  `set_output_backend`).
- kompoz-media's own engine plays its sound through these outputs on Windows, macOS and the web (its own WASAPI,
  Core Audio and AudioContext code moved into kompoz-audio).
- Kotlin's syntax: `ShortArray` (`ShortArray(size)`, `ShortArray(size) { … }`).
- Tests: every write kind and encoding, the buffer's limits, an underrun's silence, pause, flush, stop, release, a
  blocking write from another thread, a lost output opened again, on the recorder; a real stream on each CI runner's
  output (Linux: PulseAudio's null sink) playing silence and a quiet tone; the guide's example in Kotlin and Rust.

### Kotlin: a lambda kept in a local has its type; a `.kr` file's errors on its own lines; a script fills the clipboard (stage 20)

- A lambda taking nothing, kept in a local and called later, is a function of nothing giving what its body gives
  (`val copiedFiles = { system.getClipEntryNow()?.files() ?: listOf() }`: `copiedFiles()` is a `List<String>`, its
  `size` an `Int`). It had no type, so nothing made from its result had one either, and such a value given where
  an `Any?` goes (a `vararg values: Any?` of the app's own Rust function) was passed as it was: rustc's "expected
  `Option<Rc<dyn KtObject>>`, found `i32`". A lambda called where it is written (`{ … }()`) has its result's type
  too; `val bar = @Kompozable { … }` is a function's type as well.
- `a ?: b` has one rule for its type, where it is written and where it is only looked at: nullable where `b` is
  (`text ?: other` with a `String?` other was told non-null), the read-only kind of a mutable collection and a
  read-only one (`names ?: mutableListOf()`, `edited ?: listOf()`: neither compiled), the wider of two integer
  types, the interface two API types share; `b` is written as `a`'s type (`?: listOf()`, `?: emptyList()`,
  `?: mapOf()`, `?: setOf()`, `?: ""`, `?: 0`), in a lambda's body and a block's last expression as in a function's
  result. A nullable value given where `Any?` goes is its object or null (was a compile error).
- An overloaded constructor takes the overload of its argument's own integer type: `Color(argb)` of a `Long` (a
  Rust `i64`, a `Long` local) is `Color(color: Long)` and of a `ULong` `Color(value: ULong)`. The first overload
  that took an integer, `Color(color: Int)`, was chosen whatever the integer's type, and the value was checked
  into an `Int`: `ArithmeticException: integer overflow: 4285887861 doesn't fit in i32` for an opaque colour
  (a literal, `Color(0xFF757575)`, was never converted). The same holds for an API function's overloads (a number
  to a parameter of its own type fits best). `Color` of a Rust `u32` (Kotlin's `UInt`) is its ARGB, as in Rust.
- A `.kr` file's tokens have positions of their own: rustc's errors and warnings in the Rust it becomes (a type
  mismatch, a deprecated name) are at the Kotlin line and column, with the Kotlin line shown, where they were all
  at the `kompoz_file!` call. `kompoz_file!` keeps a copy of the file under the target directory
  (`target/<profile>/kompoz-kr/<crate>/<path>`: the same text at the same lines and columns, written as Rust's
  lexer takes it — `kompoz_kotlin::mirror`) and has rustc read it; that copy's path is what rustc prints. Where
  there is no target directory to keep it in (rust-analyzer's macro server) the positions are the call's, as
  before. kompoz-kotlin depends on unicode-ident (already built for every proc macro).
- The script language (`KOMPOZ_SCRIPT`) fills the clipboard as another app would, on the headless platform:
  `clipfiles path path…` (a `text/uri-list` of the files' `file://` URIs; a path with blanks in double quotes),
  `cliptext text`, `cliphtml html` (and its text as `text/plain`), `clipclear`; the app is told if it follows the
  clipboard. `Platform::set_clip_entry_from_another_app` is what a platform with a clipboard of its own
  implements; the others refuse, so with a window each command is an error in the log and the system's clipboard
  is never written.
- kompoz-lsp: an error that rustc and rust-analyzer both tell at one place (a mismatched type, which rust-analyzer
  1.101 finds by itself) is shown once, as rustc tells it; it was listed twice.

### No test waits forever; every CI job has a time limit (stage 20)

- **kompoz-test-runner** (new, core): the one runner of the `harness = false` test programs. A UI test program runs
  its tests one after the other on one thread; each of KompozR's own had a copy of that loop (six shared modules,
  the D-Bus tests' `run_tests`, some forty loops written out in the test files) and none had a time limit: a test
  that hung held its CI job until GitHub cancelled it six hours later, with nothing in the log about where. Now
  every such program runs through `kompoz_test_runner::run` (or a `Run` driven test by test: closures, skipped
  tests, a verdict of the program's own): the tests the arguments name, `ok`/`FAILED` per test, the counts, and a
  **deadline per test** — five minutes by default, `KOMPOZ_TEST_DEADLINE=<seconds>` for another,
  `Runner::deadline_of` for one slow test (the showcase's pictures: twenty minutes). A test still running past its
  deadline ends the program with the exit code 124 after saying which test it was, the last step it named
  (`kompoz_test_runner::step`), and what every thread of the program was doing: each thread's stack, the test's
  own first (Linux, Android, macOS; on Windows and the web the threads aren't read).
- **kompoz-test**: `kompoz_test::run_tests(&[("name", test), …])` and `kompoz_test::tests!(name, …)` are that
  runner on the UI thread for an app's own test programs (`kompoz::test::run_tests`), `kompoz_test::runner` the
  runner itself. The guide's testing chapter says so, in place of "a `main` that calls them".
- kompoz-platform-sys: `linux::dbus::testing::run_tests` is removed (breaking, for a test helper): its callers call
  `kompoz_test_runner::run`.
- kompoz-platform: the last core's drop joins the render thread (its devices gone, its function returned), and its
  documentation says so. The test of it (`ending_with_a_frame_in_flight_lets_it_finish`) failed now and then: it
  looked for the thread in `/proc/self/task`, where Linux still lists a joined thread for a moment (the joiner is
  woken before the thread is taken off the list). It now reads the thread's end from the thread itself.
- CI: every job of every workflow has a `timeout-minutes`, about twice its longest measured time and never under
  fifteen minutes (linux 140, macOS 240, Android 135, the Windows jobs 35 to 110, the release's packages 30 to 90…),
  and `cargo xtask affected --check` fails a job without one, in any workflow.

### Completion lists every item of a name with its package; import quick fixes (stage 20)

- kompoz-lsp completes a name several of KompozR's items have as Android Studio completes classes of one name: each
  candidate is an entry of its own with its Kotlin package beside it (LSP's `labelDetails.description`:
  `dev.kompozr.foundation`, `dev.kompozr.coil`; `detail` stays the signature), and choosing one adds the import that
  makes the name its own in that file. The one the name alone means — the table's pick (`Image`, the foundation's),
  or the only item outside the prelude — is first and says `default`: no import. A name the table leaves to the
  import (`by-import`: `MediaInfo`, `Container`) lists its candidates with none the default, by the module under the
  package where a crate has several (`dev.kompozr.media.engine.streaming.Container`). A candidate the file imports
  already says `imported` and nothing is imported twice; one of a library the package doesn't depend on is last,
  says what it needs (`dev.kompozr.coil · needs coil`) and adds no import (it would be an error until the library is
  added). An import a name needs is written in a `kompoz!` block without imports too, on a line of its own before
  the block's first. Types of the packages the index has no item of (`ClipboardManager`, a trait) are completed now.
  A name only one item has is imported in a `.kr` file as before.
- Quick fixes: the generator's error of a name several items have ("`MediaInfo` is more than one item's name in
  KompozR: import the one meant, …") and rustc's of a name it doesn't find that a package has (E0412, E0425, E0433,
  E0405, E0422, through the shadow project) offer one fix for each candidate, "Import dev.kompozr.ui.MediaInfo",
  written where completion writes its imports (one implementation: among the imports in order, each once).
- One answer to "which items can this name mean": `kompoz_kotlin::candidates::of(name)` — each candidate's crate,
  package (and module), whether the name alone means it, the library it needs where the crate isn't a dependency —
  from the API index and the umbrella's table (`pick`, `by-import`, the catalog). The generator's error, the
  server's completion and its quick fixes all ask it, so they list the same candidates in the same order; the
  server keeps no list of names or packages of its own.
- The server honours the editor's `completionItem.labelDetailsSupport` (and says so in its capabilities): an editor
  without it (Kate) gets the package at the start of the item's `detail`. VS Code and RustRover/CLion (the platform's
  LSP client, 2026.3) show label details themselves: the plugins are unchanged.
- In Rust files nothing changed: rust-analyzer's completion (same-named items with their paths, the `use` added) and
  its import quick fix pass through kompoz-lsp as before; the guide says so (Tools, The editors).


### Video's shaders in the video library; a library's own shaders (stage 20, breaking)

- The video conversion's shaders (`video.slang`: a decoder's YCbCr, NV12, P010… frame made RGB, HDR tone mapped,
  the colour transform's LUT) moved from kompoz-gpu into kompoz-video (`crates/libs/kompoz-video/shaders`, compiled
  into its own `src/shaders/generated/`) for every backend — Vulkan's SPIR-V, Metal's MSL, Direct3D 11's HLSL,
  WebGPU's WGSL, OpenGL ES 3 / WebGL 2's GLSL ES —, compiled to the same code as before: an app without video builds
  none of them and carries none (the counter's stripped release binary on Linux 16,039,360 → 16,012,144 bytes; the
  conversion's code was already left out of it by the linker, the present pass is smaller). The window's present pass (HDR10, scRGB,
  extended linear, Display P3), which video's shader held as well, is the core's own `present.slang` (`PRESENT_VS`,
  `PRESENT_FS`, `PresentUniforms`: three float4s, not video's eight).
- A library that draws through the renderer's plug-in path brings its shaders itself (documented in
  `kompoz_gpu::shaders`): `shaders/*.slang` beside its `Cargo.toml`, compiled by `cargo xtask shaders` (every crate
  of the workspace with a `shaders/` directory, or `cargo xtask shaders <package or directory>`; `--check` for each)
  into committed files, so building it needs no shader compiler; the generated `ShaderSource` consts made a device's
  code by `code()`, which keeps only the target's forms (GLSL ES only with kompoz-gpu's `gles`); its pipelines made
  on its own `ContentState`. `ShaderSource`'s fields are no longer under the targets' cfgs (a generated module
  includes each form only on the targets that read it and in its crate's tests, empty elsewhere: a library's builds
  it as kompoz-gpu's does); `ShaderSource::check_forms`, `Interface` (an entry point's
  SPIR-V interface: `instance_fields`, `uniform_members`, `spec_ids`), `InterfaceNames`, `laid_out` and
  `shader_name` are public for a library's tests; each generated module has `ENTRY_POINTS` and `VERSION`.
- Breaking: `kompoz_gpu::shaders::{VIDEO_VS, VIDEO_FS, VIDEO_PRESENT, VIDEO_VERSION, VIDEO_*_NAMES}` are gone (the
  video library's own now), `VideoPassUniforms` is `kompoz_video::draw::VideoPassUniforms`.

### Every name two crates have is decided: the prelude's and the Kotlin syntax's (stage 20)

- The prelude picks the item a Compose app's import means for the names two crates had and nothing decided:
  `Alignment` (the UI core's), `TextGranularity` (text's), `Layout` (the UI core's), `Transition` (the animations'),
  `Interval` and `ImageRequestSize` (graphics'), `ShadowScope` and `LocalFuture` (foundation's), `Effect` (the media
  effects') and `MediaItem` (the media engine's) — each the item the prelude already meant, so nothing changes in
  Rust; in Kotlin a file's import of the other crate's (`import dev.kompozr.media.transformer.MediaItem`) now means
  that one. `MAX_SIZE` is neither's (both private modules'); `Container`, `Element`, `Input` and `MediaInfo`, which
  Compose has no default for, are named by their imports. The reasons are in the umbrella's table,
  `crates/core/kompoz/libraries.txt` (its new `by-import` lines); `cargo xtask kotlin-index --check` fails on a name
  of a type's form two crates' packages have that the table leaves undecided.
- The Kotlin syntax: a bare name more than one item outside the prelude has, none imported, is an error naming the
  imports that say which — "`MediaInfo` is more than one item's name in KompozR: import the one meant,
  `import dev.kompozr.media.engine.MediaInfo` or `import dev.kompozr.ui.MediaInfo`" —, where rustc said only that it
  wasn't found.

### One parser for the files other programs read; the table of libraries says its format (stage 20)

- The umbrella's table of libraries (`crates/core/kompoz/libraries.txt`) has one model and one parser,
  `kompoz_api_index::libraries` (`Table::parse(text, file, mode)`, `Table::read`, `Table::of_umbrella`): KompozR's
  tasks and the `kompoz` tool both read the table through it. Before, the tool had a copy of the parser, and a new
  kind of record in the table (`by-import`) made the tool refuse the whole table.
- The table says its format's version as its first record, `format 1.1` (1.0 is KompozR 0.4.0's table, which had no
  such record; 1.1 added the record and `by-import`). `kompoz_api_index::format` is the rule (`Format`, `Mode`): a
  new kind of record a parser can leave out is a new minor, anything else a new major. KompozR's own checks read
  strictly (the parser's format exactly, an unknown kind of record an error at `file:line`); the tool reads as a
  reader — a newer minor's unknown kinds are left out (`Table::skipped`), a newer major is refused: "this KompozR's
  table of libraries (format 2.0) is newer than this kompoz tool understands (format 1.1): update the tool".
- `kompoz_api_index::linked` (`Graph::of`, `Graph::linked`, `linked_of`, `Linked`, `LinkedCrate`): the crates of an
  app's build for a target, each with its library and its JavaScript on the web — one reading for the tool's
  packaging and KompozR's web tests (xtask's copy of the tool's `linked.rs` is gone).
- `kompoz_api_index::bridges` (`Index`, `Index::parse`/`read`/`write`, `sources_hash`): the prebuilt Android
  bridges' index and a module's sources' hash, written by `cargo xtask android bridges` and read by the tool through
  the same code (before: a writer and a hash in xtask, a parser and a second hash in the tool, a third reading in
  xtask's resources check). The index's format is under the same rule (1.0, still written `format 1`); a reader
  takes a newer minor.
- `kompoz_api_index::sha256` (`Sha256`): the one SHA-256 of the tools (xtask's own copy moved there).

### A wallpaper whose picture is gone: the next desktop's, else the accent's colors (stage 20)

- KDE Plasma: a desktop whose wallpaper picture was moved or deleted (or a package without pictures) is passed over
  for the next best desktop's whose picture is there, and Plasma's default (`/usr/share/wallpapers/Next`) where none
  is; it was chosen all the same and the wallpaper's colors were none. Panels' pictures never count (Plasma doesn't
  show them). `kompoz_wallpaper_color_scheme::linux::kde_wallpaper_from_config` takes an `is_file` check after
  `read_dir` (the library is new since 0.4.0: no break against a release).
- On every desktop (Linux, Windows) a wallpaper picture that is missing or unreadable is logged once per picture
  (`kompoz: wallpaper colors: wallpaper file missing: <path>`, or `unreadable`), not at each look again.
- Material 3's `wallpaper_light_color_scheme()` / `wallpaper_dark_color_scheme()` fall back in a chain: the
  wallpaper's palette, else the system's accent palette (`LocalDynamicTonalPalette`, what
  `dynamic_*_color_scheme()` read), else the baseline; they were the baseline without the wallpaper's palette.
  `is_wallpaper_color_available()` still says whether the wallpaper's palette itself is there.

### The wallpaper's colors and picture-in-picture leave the core (stage 20 U2, breaking)

- The wallpaper's own colors are the KompozR library `kompoz-wallpaper-color-scheme` (umbrella feature
  `wallpaper-color-scheme`, `kompoz::wallpaper_color_scheme`; `full` has it): Android's WallpaperManager (its Kotlin
  in the Gradle module `:kompoz-wallpaper-color-scheme`,
  `dev.kompozr.wallpaper.color.scheme.KompozWallpaperColorScheme`), the Linux desktops' wallpaper (KDE Plasma's
  config, the GNOME family's settings, followed by inotify) and Windows' (each monitor's, through IDesktopWallpaper;
  its change heard by the platform's helper window). The core keeps `LocalWallpaperTonalPalette`,
  now set through `kompoz_ui::platform::set_wallpaper_tonal_palette` (the library starts its watch on a host's
  dispatcher, `on_lifecycle_changed`, and follows the system's theme, `kompoz_ui::platform::on_system_theme_changed`).
  Without the library `LocalWallpaperTonalPalette` is `None` and Material 3's `wallpaper_light_color_scheme()` /
  `wallpaper_dark_color_scheme()` are its baseline. The system's own colors (Android 12's, the accent:
  `dynamic_*_color_scheme`) stay the core's.
- Picture-in-picture is the KompozR library `kompoz-pip` (umbrella feature `pip`, `kompoz::pip`; `full` has it):
  Android's system window (its Kotlin in the Gradle module `:kompoz-pip`, `dev.kompozr.pip.KompozPip`, which also
  enters it by itself before Android 12), the desktops' window made small in a corner of the screen with KompozR's
  controls over the content (`kompoz_pip::PipControlsView`, the media session's controls through
  `backend::active_media`), the browser's Document Picture-in-Picture (its JavaScript `pip.js`). It enables
  kompoz-platform's new `picture-in-picture` feature, which builds the core's machinery (the app core's state, the
  windows' topmost/tool-window, EWMH, layer-surface and AppKit changes, the web's and Android's calls): an app without
  it builds none of it. The activity's API (kompoz-lifecycle's `enter_picture_in_picture_mode`, the parameters, their
  actions, `remember_is_in_pip_mode`) stays the core's; without the library `enter_picture_in_picture_mode` returns
  false and `max_num_picture_in_picture_actions` is 0. The library gives the core its backend as it starts
  (`kompoz_platform::set_pip_backend`: `PipBackend` — its controls, `ActivityPip`, `DocumentPip`).
- Migration: an app that shows the wallpaper's colors or uses picture-in-picture adds the feature
  (`kompoz = { …, features = ["wallpaper-color-scheme", "pip"] }`; `full` has both), or on the crates adds
  `kompoz-wallpaper-color-scheme` / `kompoz-pip` and links them once
  (`kompoz_platform::link_libraries!(kompoz_wallpaper_color_scheme, kompoz_pip);`); an Android app's Gradle project
  includes `:kompoz-wallpaper-color-scheme` / `:kompoz-pip`. A test that set the palette on its host calls
  `kompoz_ui::platform::set_wallpaper_tonal_palette`; one that drives the desktop's picture-in-picture without an app
  start gives the core the library's backend (`kompoz_platform::set_pip_backend(Some(kompoz_pip::backend()))`).
- Breaking, besides: `KompozHost::set_wallpaper_tonal_palette` is gone (the free setter above);
  `kompoz_platform::Event::WallpaperChanged` is `Event::SystemColorsChanged` (Android's colors changed: the system's
  own read again); `kompoz_platform::wallpaper_palette`, `kompoz_platform::linux::wallpaper`,
  `DesktopOptions::wallpaper` and the desktops' `metrics_updated` are gone (the library's `palette`, `linux`
  modules); `PipControlsView`, `PipMediaControl`, `pip_media_controls` and `named_icon` moved to `kompoz_pip`;
  `pip_window` and `pip_window_resized` are built with the `picture-in-picture` feature only; Android's
  `KompozWindow` lost `enterPictureInPicture`, `setPictureInPictureParams` and `maxPictureInPictureActions`
  (KompozPip's now), and `KompozActivity` gained `userLeaveHintListener` and `pictureInPictureAction` (for the
  library).
- Tests moved with the code: the wallpaper's (Linux's KDE config and inotify watch, Windows' wallpaper set and read,
  Android's seed) into kompoz-wallpaper-color-scheme, the picture-in-picture controls with the media session
  (`pip_controls`) and the parameters' encoding into kompoz-pip; CI's clippy builds kompoz-platform without the
  libraries (`picture-in-picture` off) as well.

### The app's icon, independent of its windows: its own, a window's, a tray icon's (stage 20)

- The app's icon — what its notifications show where the system knows none of its own for it (Linux's `image-data`
  of an app run from its build folder, Windows' `IconUri` of an unpackaged app) — is the first of: the app's own
  (`application(icon = …)`, a `Painter` as `singleWindowApplication`'s `icon`; `App::icon(painter)`;
  `App::icon_bytes(bytes)`), else its first `Window`'s `icon`, else its first `Tray`'s `icon`. Before, it was a
  window's only, set as the window was first drawn: an app started with no window (in the background, its tray icon
  only) had none, and a notification sent before the window's first frame went without it. Now each counts as it is
  given: the app's own from its start, a window's as the window is composed (hidden too), a tray icon's as it is
  composed; painted at 128 pixels by the app's renderer, the root's, started before its composition.
- `kompoz::app_icon!()`: one of the PNGs the manifest's `[package.metadata.kompoz]` `icons` names for the app's
  packages (by default `icons/*.png`: the smallest at least 128 pixels wide, else the biggest; empty without one),
  embedded at build time; `App::new(…).icon_bytes(kompoz::app_icon!())` decodes it at once, before any renderer, so
  a windowless `cargo run` has its packages' icon from its first moment. Only an app that writes the macro carries the
  picture. The showcase does (its window's icon is the same bytes).
- `kompoz_ui::window::app_icon`: the painters given (`AppIconSource`: `Explicit`, `Window`, `Tray`;
  `set_app_icon_painter`, `app_icon_painter`, `current_app_icon_painter`, `set_app_icon_listener`); the platform paints
  them into `kompoz_platform_sys::system::app_icon` (now the first of its sources: `AppIconSource`, `app_icon_of`,
  `set_app_icon_of`; `set_app_icon` sets the app's own). `RecordingNotifications::app_icons`: the app's icon each
  notification went with. `paint_image` gives none where no renderer drew the picture yet (before: transparent
  pixels).
- Tests: a windowless app's notifications (in its first composition and after) carry its tray icon; a notification
  sent in the composition that asks for a window, before it is opened or drawn, has the window's icon (a hidden
  window's too); the app's own icon wins over a window's and a tray's, from a PNG's bytes at once; the icons' order;
  the manifest's `icons` read and the one embedded chosen.

### A notification shows the app's own icon; a notification's own picture (stage 20, breaking)

- Linux: a notification's `app_icon` is the name the app's icon is installed under (its id from
  `[package.metadata.kompoz]`, which `kompoz package linux` gives the desktop entry `<id>.desktop` and the hicolor
  icons), found in the icon theme directories of `XDG_DATA_HOME` and `XDG_DATA_DIRS`, else the icon beside the program
  of a package not installed (a .tar.gz unpacked, an AppImage) as a `file://` URI; the `desktop-entry` hint stays the
  app's id. Before, it was the type's icon (`dialog-information` for Info), so an app's notifications didn't show its
  mark. Run from its build folder, with no icon installed, the app's icon goes as the `image-data` hint (the
  platform keeps it: `kompoz_platform_sys::system::app_icon`; see the entry above), and `app_icon` is
  the type's (`dialog-information` for None too). An installed app's warning or error has its type's icon beside its
  text (`image-path`).
- `Notification` has `large_icon: Option<ImageBitmap>` (`largeIcon = …`, Android's `setLargeIcon`): Linux's
  `image-data` hint (the portal's `icon`, `("bytes", <PNG>)`), Windows' `appLogoOverride` (a PNG in the app's cache
  folder), a macOS attachment (from a bundle), Android's `setLargeIcon`, the web's `icon` (a PNG `data:` URL); at most
  256 pixels each way. Breaking: a field added to a struct built with its fields (`..Notification::new(…)` keeps
  building it), and `Notification` (with `RecordingTray`, which records them) is no longer `UnwindSafe` (an
  `ImageBitmap` isn't); `kompoz_notifications::linux::notify_message` takes the app as a `linux::App` (its name, id and icon)
  and the picture's pixels, `portal_notification` the picture's pixels.
- Windows: an unpackaged app's AppUserModelID is registered with its `IconUri` (the app's icon, a PNG in its cache
  folder), so that its toasts show the app's icon; a packaged one's show its package's logo, as before. macOS: the
  bundle's icon, as before. Android: the small icon stays the `dev.kompozr.notification_icon` meta-data (else the
  bell), the launcher icon not being a silhouette. Web: the page's `<link rel="icon">` is the notification's `icon`.
- Tests: the Linux `Notify` built (its `app_icon`, `desktop-entry`, `image-data` and `image-path` for an installed
  app, one run from its build folder and one with neither), the icon found where it is installed, the portal's
  `icon`; the toast's `appLogoOverride` and its file URI; the ARGB a large icon crosses JNI as; the PNG written (its
  chunks, CRC and Adler-32), a picture made smaller; the web's `icon` handed to the Notification API
  (`cargo xtask web notifications-check`).

### The clipboard written in the background and with no window open (stage 20)

- Wayland: the app's copies go through ext-data-control (else wlr-data-control) wherever the compositor has it: a
  data-control source offering the entry's types, made the selection with no serial, no keyboard focus and no
  surface, and served until another selection cancels it — an app in the background, or `application { }` with only a
  tray icon and no window, copies as one in front does (`LocalClipboard`, from a global shortcut say). Used even when
  a window has the focus; without data-control (GNOME, Weston) the copy goes through wl_data_device as before, and one
  made while no window has the keyboard is logged as likely refused.
- Linux (Wayland and X11): files on the clipboard are also offered as `x-special/gnome-copied-files` (Nautilus' and
  GTK's apps' paste) and, where the entry has no text of its own, as their paths in text, beside the `text/uri-list`
  (RFC 2483). A sensitive entry's `x-kde-passwordManagerHint` (`secret`) goes with every copy, through data-control
  too. X11's clipboard is owned by a hidden window of its own, so a windowless app copies there as well.
- Tests: the types and their encodings (unit tests); the application-level `LocalClipboard` with no window open on
  the headless platform; a windowless app's copy read back by another app's data-control client (and wl-paste) on a
  nested KWin (ext-data-control) and, in CI, on Sway (wlr-data-control), Weston showing the logged refusal.

### The catalog of the core and the libraries; bringing names in (stage 20, docs)

- `docs/catalog.md` and `docs/catalog.tr.md`: the core's crates and every KompozR library (each feature of the
  umbrella `kompoz`; `full` described as the group it is): its crates, its Rust paths through the umbrella
  (`kompoz::material3`) and Kotlin packages (`dev.kompozr.material3`), its Compose or AndroidX counterpart, the
  description of each crate, the features it turns on and its extra features (`icons-outlined`, `media-codecs-av1`),
  what `kompoz::prelude` takes of it, its public submodules in their Rust and Kotlin forms, its Android Gradle module
  with its namespace, SDK levels, permissions and Maven artifacts, its JavaScript on the web, the system libraries it
  loads, and the guide's chapter on it; then the crates under them. Written by the new `cargo xtask catalog` only from
  what the repository records (`cargo metadata`, the Android manifests, `crates/core/kompoz/libraries.txt`, the
  umbrella's and the crates' `src/lib.rs`, the API index, the guide's headings); `--check` in CI's docs job, beside
  `components-list --check`. A feature that is neither a library nor an extra feature of one, or a chapter's heading
  that isn't there, fails it.
- The guide's part 1 has "Bringing names in" ("Adları almak"): the prelude and what it brings (each turned-on
  library's prelude with it), a library, a submodule, one item, a core module's item and a type the prelude doesn't
  bring, in Rust and in Kotlin side by side (examples compiled and run by guide-examples' tests), what happens when a
  feature is off, and an app on the crates without the umbrella (`link_libraries!`). The READMEs, the guide's index
  and part 1 link the catalog.
- The components list's counterparts name kompoz-preview's, kompoz-material-icons-extended's and
  kompoz-media-exoplayer's, and kompoz-secrets as KompozR's own (its output doesn't change: they list nothing).

### KompozR's Kotlin files are `.kr` (stage 20, breaking)

- A Kotlin-syntax file of KompozR's is `src/app.kr`, not `src/app.kt`: `.kt` is JVM Kotlin's (an Android app's own
  Kotlin, what kotlinc and Gradle read), and editors and tools now tell the two apart. There is no transition: a
  `.kt` file given to the front end is an error naming the new name, "`src/app.kt`: KompozR's Kotlin files are `.kr`
  now: rename it to `src/app.kr`" — `kompoz_file!("src/app.kt")` at its argument, kompoz-lsp on that string, and
  the module scan (`cargo xtask check`, the LSP's shadow project) doesn't read it. Rename the files
  (`git mv src/app.kt src/app.kr`) and their `kompoz_file!` arguments.
- Everything of KompozR's moved: the examples (counter-kotlin, showcase, filekit, webview), the tests
  (`crates/core/kompoz/tests/kr`, the goldens, the compile-fail cases), the guide's examples (`docs/guide/examples/kr`),
  CI and xtask's globs. kompoz-lsp serves `.kr` files (language id `kompozr`); the VS Code extension's language is
  `kompozr` (`.kr`, the grammar's scope `source.kotlin.kompozr` as before), so it no longer claims `.kt` beside a
  Kotlin extension; the JetBrains plugin's file type and Kate's new "KompozR Kotlin" highlighting (`*.kr`, Kate's
  Kotlin rules) follow. kompoz-tool's `new` template writes `src/app.kr`. Android's real Kotlin stays `.kt`.
- Rust: `kompoz_kotlin::FILE_EXTENSION` (`"kr"`) and `kompoz_kotlin::check_file_name` are new.

### Kotlin imports are under `dev.kompozr` (stage 20, breaking: deprecated now, removed later)

- The Kotlin syntax imports KompozR's names from `dev.kompozr.<crate>`, by the same rule as before (the crate's name
  without `kompoz-`, each `-` a `.`): one root for the imports and for the Android parts' Kotlin classes, which have
  been under `dev.kompozr` since 0.4.0. `kompoz-motion`'s `dev.kompozr.motion` was the one package there already.

  | Crate | Until 0.4.0 | Now |
  | --- | --- | --- |
  | kompoz-material3 | `import plyg.kompozr.material3.Text` | `import dev.kompozr.material3.Text` |
  | kompoz-foundation | `import plyg.kompozr.foundation.*` | `import dev.kompozr.foundation.*` |
  | kompoz-media-player | `import plyg.kompozr.media.player.VideoPlayerSurface` | `import dev.kompozr.media.player.VideoPlayerSurface` |
  | kompoz-motion | `import dev.kompozr.motion.SunThumb` | unchanged |

- Deprecated: a `plyg.kompozr` import still translates, as the same import of `dev.kompozr`, with one warning on its
  line naming the new import: "`plyg.kompozr.material3` is now `dev.kompozr.material3` (`plyg.kompozr` imports are
  deprecated and removed in a later release): use `import dev.kompozr.material3.Text`". rustc shows it as the front
  end's other warnings (at the `kompoz! { }` line, or the `kompoz_file!` line of a `.kr` file); kompoz-lsp on the
  `.kr` line, with a quick fix writing the new import (and `source.fixAll` for the whole file). A later release
  removes the `plyg.kompozr` imports: they are errors then.
- What prints a package says the new one: the import checks' errors, "needs the `media` library" and its import's
  form, the suggested imports for Compose's (`import androidx.compose.material3.Text` → `import
  dev.kompozr.material3.Text`), kompoz-lsp's completion, auto-import and hovers, the editors' grammars. The guide,
  the examples and the tests import from `dev.kompozr`. A third party's library still takes its own reverse domain
  as its Kotlin package, never `androidx.*` or `dev.kompozr.*` (nor `plyg.kompozr.*`).
- Rust: `kompoz_kotlin::names::ROOT` is `"dev.kompozr"`; `LEGACY_ROOT` (`"plyg.kompozr"`) and `legacy_imports` are
  new; `OWN_ROOT` is `ROOT`, and `OWN_PACKAGES` says what the rule gives.

### The web's IME, clipboard and session storage tested end to end (stage 20)

- `cargo xtask web test` drives the browser's own input in headless Chrome and Firefox (CI's web-gpu job, both
  browsers): the page asks its server (`POST /drive`, xtask's drive.rs), which acts through Chrome's DevTools protocol
  (devtools.rs) or Firefox's WebDriver BiDi (bidi.rs, new; Firefox opened with `--remote-debugging-port=0` and
  `MOZ_REMOTE_ALLOW_SYSTEM_ACCESS=1` for its TextInputProcessor, and the asynchronous clipboard's testing prefs).
  - The showcase's e-mail field: a Japanese input method's composition (composing text grown, its caret moved inside
    it, committed as its conversion, another called off), the field's text, caret and composing span checked at each
    step; then Ctrl+A, Ctrl+C (the clipboard holds the app's copy), another part of the page's copy, Ctrl+V, and the
    text toolbar's Copy and Paste clicked as a user's gesture.
  - A new run, `session`: the Counter's count back after a reload (sessionStorage), not in a new tab.
- Fixed: a composition's caret on the web. The browsers send `compositionupdate` before the text area holds the new
  text, so the caret was read from the old one (Chrome's old composing text selected: a selection inside the composing
  text, or the caret at its start). The caret is now after the composing text, then where the text area's is once its
  `input` event follows (an input method's caret inside its composition).
- The web page keeps the focused field as the app last told it (`web_field_state`: its text, selection and composing
  span), what the tests read.

### Video export on Windows and macOS (stage 20)

- The media transformer (`kompoz-media-transformer`) exports on Windows and macOS, not only on Android: kompoz-media
  installs the platform's side of kompoz-media-engine's `export` contract as the platform starts, as it does
  Android's — the headless platform too, unless a test set its own (an app's UI tests export on every desktop). Windows: Media Foundation — the media decoded frame by frame by an `IMFSourceReader` (Windows'
  decoders, KompozR's own registered for AV1, VP9 and VP8 where Windows has none) into NV12 or P010 in memory, its
  sound into float samples; the encoders `MFTEnumEx` lists (H.264; HEVC with the HEVC Video Extensions or a GPU's
  encoder, HDR as HEVC Main 10 where an encoder takes P010; AAC, other rates resampled to 48 kHz); an
  `IMFSinkWriter` writing the MP4 (a GPU's encoder where it takes the pictures, Windows' own otherwise). macOS:
  AVFoundation — an `AVAssetReader` decoding into 8 or 10-bit 4:2:0 (the IOSurfaces themselves where the transformer
  takes hardware frames), VideoToolbox's H.264 and HEVC (Main 10 for HDR, HDR10's metadata with each picture) and
  AudioToolbox's AAC, an `AVAssetWriter` writing the MP4 (a QuickTime movie for a `.mov` path). Everything runs on
  the transformer's thread; the transformer's HEVC → H.264 fallback follows what each platform encodes.
- Rust: `kompoz_media::windows::export` (`WindowsExport`, `video_encoders`, `audio_encoders`, `EncoderInfo`) and
  `kompoz_media::macos::export` (`MacExport`, `video_encoders`, `aac_encoder`, `EncoderInfo`) are new: the platforms'
  exports and what they encode with.
- Tested for real on CI's Windows and macOS runners (kompoz-media's `platform_export`): the bundled clip trimmed and
  exported to H.264 and AAC, then to HEVC (H.264 where the runner has no HEVC encoder), each output checked by its
  MP4 boxes — length, picture count, codecs, sound — and decoded again. The transformer's probe
  (`Transformer::is_supported`, `supported_output_mime_types`, `is_hdr_output_supported`) reports these platforms'
  encoders (no Opus on either: an Opus output falls back to AAC) and is checked against them there.

### ExoPlayer is a library of its own (stage 20, breaking)

- `media` alone no longer brings Media3 on Android: since 0.4.0 the MediaCodec engine's Java side
  (`KompozMediaCodecSupport`: `content://` media, HTTP reads, the audio focus) was in `:kompoz-media` beside Media3's
  ExoPlayer, datasource, database and session, so an app that left the module out to carry no Google library lost
  `content://` media (a gallery's MediaStore videos) and the audio focus. `:kompoz-media` now holds
  `KompozMediaCodecSupport` alone and lists no Maven artifact: an app with `media` and nothing else ships no
  androidx.media3 class and plays through KompozR's own MediaCodec engine.
- `kompoz-media-exoplayer`, a new KompozR library (feature `media-exoplayer` of `kompoz`; `full` has it): Media3's
  ExoPlayer as Android's engine — the engine's Rust (`media3`, the player, KompozR's decoders as its renderers, the
  offline downloads) and its Kotlin in `dev.kompozr.media.exoplayer` (`KompozMediaPlayer`, `KompozVideoRenderer`,
  `KompozAudioRenderer`, `KompozMediaDownloads`, …), its Gradle module `:kompoz-media-exoplayer` with
  media3-exoplayer, -datasource and -database. It registers its engine with kompoz-media as it is linked
  (`kompoz_media::android::register_exoplayer_engine`, from its JNI hook once its classes are found):
  `AndroidEngine::Auto` is ExoPlayer with it, KompozR's MediaCodec engine without it. Elsewhere it builds to its
  plain `media3` module and registers nothing.
- `media-streaming` enables `media-exoplayer` (Android plays HLS, DASH and Smooth Streaming through Media3's modules
  in ExoPlayer; kompoz-media-hls, -dash and -smoothstreaming depend on kompoz-media-exoplayer on Android). Without
  ExoPlayer, what only it does says so instead of failing quietly: `AndroidEngine::ExoPlayer` fails naming the library
  and feature to add, an HLS, DASH or Smooth Streaming URI opened on the MediaCodec engine fails at once with a source
  error saying it is ExoPlayer's, and `MediaDownloads.download` is refused with a log line saying the same. The media
  check (`cargo xtask android media-check --engine mediacodec`) checks the stream's error.
- The media session moved to `media-control`'s crate: `kompoz-media-session` has an Android module of its own,
  `:kompoz-media-session` (media3-session, and media3-exoplayer for the playback service's own player that resumes
  playback with the app's process gone), with `KompozMediaSession`, `KompozMediaLibrary`, `KompozMediaLibraryCheck`,
  `KompozPlaybackService`, `KompozArtworkProvider` and Android Auto's description, in `dev.kompozr.media.session`. It
  shows either engine's playback. The showcase's Android Auto entry moved to
  `app/src/media-session/AndroidManifest.xml`.
- Breaking:
  - Kotlin: `dev.kompozr.media.KompozMediaPlayer` and the engine's other classes are in `dev.kompozr.media.exoplayer`;
    `dev.kompozr.media.KompozPlaybackService`, `KompozMediaSession`, `KompozMediaLibrary`, `KompozMediaLibraryCheck`,
    `LibraryNode` and `KompozArtworkProvider` in `dev.kompozr.media.session` (an app's manifest naming the service
    names the new class; the system's media browsers find it by its intent filters as before).
  - Rust: `kompoz_media::android::media3` is `kompoz_media_exoplayer::media3` (`kompoz::media_exoplayer::media3`);
    what both engines hand Java — `VideoDescription`, `headers_bytes`, `texts_bytes`, `named_ogg_video` — is
    `kompoz_media::android::wire`, re-exported by `media3`.
  - An app with `media` alone on Android plays through the MediaCodec engine where it played through ExoPlayer
    (add `media-exoplayer` to keep ExoPlayer); an app with `media-control` but not `media-exoplayer` keeps its media
    session and Android Auto on the MediaCodec engine.

### Video export on Linux (stage 20)

- The media transformer (`kompoz-media-transformer`, Media3's Transformer) exports on Linux, through GStreamer as
  the player loads it (kompoz-media's `LinuxExport`, installed as the Wayland and X11 platforms start, as Android's
  MediaCodec export is): each track decoded by a `uridecodebin` of its own (the decoder's dmabufs where the renderer
  takes them, else planes in memory), the pictures encoded by the system's encoders (VA-API, NVIDIA's, Quick Sync or
  V4L2 first where one works, else x264, x265 or OpenH264; AAC from fdk-aac, gst-libav, VisualOn or FAAC; Opus) and
  written by `mp4mux`, the turn in the file's matrix, HDR10 and HLG kept in HEVC Main 10. A missing plugin is named in
  the error; nothing of it blocks the UI thread.
- An app asks whether exports work, and to what: `Transformer::is_supported()`,
  `Transformer::supported_output_mime_types()` (`video/avc`, `video/hevc`, `audio/mp4a-latm`, `audio/opus`) and
  `Transformer::is_hdr_output_supported()`, on every platform (false and empty where there is no export).
- The headless platform (`KOMPOZ_HEADLESS=1`: an app's UI tests, a server) installs Linux's export too, unless a
  test set its own platform: an export draws nothing on the screen.
- A format the device lacks falls back to the other of its kind: HEVC and H.264 as before, now AAC and Opus too
  (`AUDIO_OPUS`, `on_fallback_applied`); neither of a kind is `ERROR_CODE_ENCODING_FORMAT_UNSUPPORTED` before any
  file is written, and an item whose file isn't there is `ERROR_CODE_IO_FILE_NOT_FOUND`. The error of a platform
  without exports says "this platform has no media export" (it said "Android only for now").
- CI's linux job installs gst-plugins-ugly (x264) and runs the export for real (kompoz-media's `gstreamer_export`
  test: a clip trimmed and transcoded to H.264 and AAC, read back; a turned picture; HDR10 kept where the system
  encodes HEVC Main 10).

### CI's budgets (stage 20)

- The release build's time (`build-seconds` in `xtask/budgets.txt`) and CI's times per kind of change
  (`xtask/ci-times.txt`) fail on a repeated excess: over the limit is a warning, and a failure when the measurement
  before was over too — the run's earlier attempt, or the branch's earlier run that measured the same thing (for CI's
  times: of the same kind; the wall and the runner minutes each on their own). Each run prints its measurements as
  notice annotations of its job (`kompoz-budget`), kept by GitHub with the run; a later run reads them back through
  the API (`xtask/src/budget_history.rs`, `gh api`; the linux and ci-times jobs read `actions` and `checks`). One
  loaded runner never fails CI; where the history can't be read, an excess stays a warning.
- CI's `macos` job (about two hours) is split, like Windows: `macos-tests` runs the tests in three shards (showcase;
  kompoz and kompoz-gpu; the rest) and `macos-display` the real windows (Accessibility, VoiceOver, the WebView, the
  file panels, the native video layer), each building once. The macOS work takes about 27 minutes of wall time;
  `cargo xtask affected` and `xtask/ci-times.txt` name the two jobs.
- An APK-size budget: the counter's release APK for arm64-v8a, built by the kompoz tool with Gradle and without it,
  each held to its `apk` line (the bytes CI measured plus 3%, a failure past it where the line was measured, as the
  binary size is). `cargo xtask budgets --apk [--update]`; CI's android job runs it after the showcase's APKs and puts
  the numbers in its summary. Measured on CI: 16226015 bytes with Gradle, 16234476 without
  (15.5 MiB each).
- CI's time targets have runs measured on runners next to them: a docs-only change, a library-only change and a core
  change (wall and runner minutes: docs 2 and 2, against 10 and 10; library 68 and 238, against 75 and
  220; core 141 and 915, against 240 and 900). Both runner targets are under what such a run takes now.
- CI's jobs made shorter to meet those targets: the renderer is built optimized in tests (`kompoz-gpu` at opt-level 2
  in the dev profile, debug assertions kept: its blur and shadow tests four times faster), the showcase has no
  doctests to look for, macOS' steps share one package selection (no rebuild between steps, no test run twice; the
  workspace's tests run with Metal's validation), and windows-display takes its apps from the tests' builds. Measured:
  a library change 53 and 167 (wall and runner minutes, against 75 and 220), every job 109 and 822 (against 240 and
  900).

### Fixes

- Kotlin (Konrul's reports): `scope.launch { }` on a value that has no `launch` (an `ApplicationScope` parameter
  named `scope`) is that error, "`launch` isn't `ApplicationScope`'s: launch a coroutine on a `CoroutineScope`", where
  it was "`getClipEntry` suspends: call it from a coroutine" for each suspending call in its lambda (the lambda was
  taken as a plain one run in place); its lambda is a coroutine still. A `launch { }`/`async { }` with no receiver in
  a builder's block (`LaunchedEffect`, `launch`, `async`, `produceState`, `withContext`, `withTimeout`), in a lambda
  inside it too (`xs.forEach { launch { … } }`), is a child of that block's coroutine, as Kotlin's
  `suspend CoroutineScope.() -> …` makes it: the block's body runs in a `coroutineScope` whose scope those calls are
  on (they were a bare `launch(…)` rustc didn't find, or "`delay` suspends, in a lambda `launch` doesn't run in the
  coroutine").
- Kotlin: a value a member lends (`entry.clipMetadata()`'s `&ClipMetadata`, `getItemAt`'s `Option<&ClipItem>`) is
  owned where it outlives what lends it: in a `?.` chain (`entry?.clipMetadata()?.isSensitive() ?: false` was rustc's
  E0515, the safe call's closure returning a borrow of its parameter), a `?.let { it.clipMetadata() }`, a function's
  result and a property's value; used where it is otherwise (`entry.clipMetadata().isSensitive()`).
- `produceState(initialValue) { … }`, Compose's overload without keys, resolves: `kompoz_coroutines::
  produce_state_without_keys` (the producer launched once, as `produce_state` with keys `()`) is that overload of
  Kotlin's `produceState` in the API index. It was "no `produceState` takes 2 argument(s) like these".
- `cargo xtask android media-check`: KompozR's own decoders' steps no longer take the next step's decoder (CI run
  51160047367, ExoPlayer: "sw-av1.mkv OFF: the device's expected, KompozR's decoders: [vp9 (ExoPlayer)]" while the
  app said "passed"). The check read a copy of the app's log streamed by a second `adb logcat`, and that copy lacked
  the line of the next step (`own: sw-vp9-p2.webm PREFER`), which the device's log had in its place (the dump the
  check printed shows it, 57 ms before the VP9 decoder's line); so the VP9 decoder fell to the step before. The step
  lines are now numbered (`own #<n>: …`, logged on the check's thread before its player is made), a missing number
  is said as a lost line instead of giving its decoders to another step, and the log read is the streamed copy and
  the device's dump at the end merged in the order of the lines' times (microseconds: `-v epoch -v usec`), with the
  main log buffer made 16 MiB for the run (the device's size restored after) so that nothing of it is pruned.
- A value-based text field (`BasicTextField`/`TextField`/`OutlinedTextField` with a `String` or a `TextFieldValue`)
  takes keys, taps and typing that come in one frame, before it is composed again, each from what the one before
  did: a headless script's `click …; key ctrl+a; type yeni.txt` gave "yeni.txtdeneme.txt", the typing put at the
  cursor the field was composed with (its edit processor and its keys read the composed value until the next
  composition, as in Compose). The field's processor and input method are told each change at once, and its keys
  (moves, selections, the clipboard, undo) start from the value as it is now; the app's value still wins at the next
  composition. The key mappings were right (Ctrl+A selects all on Linux and Windows, Cmd+A on macOS, where Ctrl+A
  goes to the line's start); tests now try the common shortcuts on each platform's mapping in the three overloads.
  A script names Ctrl and Alt `control` and `option` too (`key control+a`, `click option 70 70`).
- macOS: the secret store tries an operation again when the keychain says its file had an I/O error (`errSecIO`, or
  `UNIX[Input/output error]` (100005) from securityd), up to four more times over 0.75 s (50, 100, 200 and 400 ms),
  unless the caller cancels; the error stays `SecretStoreError::Platform` after that. CI's macOS runners' login keychain
  refused writes so now and then (runs 51219302599 and 51363188173, `the_keychain_keeps_secrets`: a new item added, and
  one replaced by an empty value, the reads around them working; green on rerun). Locked, refused and missing keychains
  aren't tried again. CI's macOS job gives the tests a keychain of its own (unlocked, never locking, the default) and
  the test may no longer skip there (`KOMPOZ_KEYCHAIN_REQUIRED=1`).
- `kompoz-theora` refuses a frame whose data ends early: its tokens were read on past the packet's end, as zeros,
  for every block of the frame, so a few hundred bytes made a frame as large as its headers said (the weekly fuzz
  run's first timeout: a 48 × 1045104 frame, 111 million bits read from a 470-byte packet, 9 s a frame with
  AddressSanitizer). A frame's reads may now run at most 256 bits past its end (`Error::Corrupt`). Frames larger
  than `TheoraDecoder::DEFAULT_FRAME_SIZE_LIMIT` (8192 × 8192 luma samples) are refused with the headers
  (`Error::BadHeader`; the header can declare up to 1048560 × 1048560); `TheoraDecoder::with_frame_size_limit` sets
  another limit, as the fuzz target does (1024 × 1024).
- The weekly fuzz run's second findings (run 51679848052), each with a regression test whose file is a seed too:
  - The video layer's container probe (`kompoz_video::container::probe`, what reads an MP4's colours, Dolby Vision
    and HDR10+): a box whose size runs past the file's end (2^64 − 1 after a `moov`) made its walk's next place
    saturate, and the loop's `at + 8` overflowed. Such a box is the file's last now (a file cut short: what of it is
    there is read, a `moov` too), and a box's body is read into no more memory than the file holds.
    `Hdr10PlusIndex::at`/`exact` take their millisecond's window at the ends of time without overflow.
  - KompozR's own demuxers: an IVF's two frames `i64::MAX` µs apart overflowed its duration. A container's times are
    summed in `i128` and made µs once, a time no `i64` of µs holds refusing its frame or sample (an IVF's index ends
    there, as at a frame whose data runs past the end); the same in Matroska (a cluster's timestamp is the unsigned
    number it is, a block's time, its laced frames' and CodecDelay taken off, a cue's), MP4 (decoding times of 32 or
    64 bits, composition offsets and the edit list's start, PCM's chunk times, which overflowed in their product),
    Ogg (a granule position less Opus's pre-skip, packets counted on or back from a page, the seek's bisection in
    floating point) and Ogg Theora's frame times. An empty Matroska `DiscardPadding` was shifted by 64 bits; it is 0 (an
    empty EBML integer's value), and one over 8 bytes is none. Found fuzzing the fix: an MPEG audio header inside
    a file's ID3v1 tag (its last 128 bytes) was taken as the first frame, after the stream's end (where the tag
    starts), and the bytes between them underflowed; frames are looked for before the tag now.
  - DASH: `parse_date_time` overflowed on an offset of 3333333333333333 hours. It reads XML Schema's `dateTime` as it
    is written now: digits only (no sign, `inf` or exponent), months 1 to 12, the month's days, hours to 24:00:00,
    minutes and seconds below 60, offsets to 14:00, and a time past an `i64` of milliseconds is none. Audited with
    it: `parse_duration` gives none for a number of seconds past a double's range; a `SegmentTimeline`'s `t` and `d`
    are the unsigned integers the schema says (`-inf` made its open repeat's count overflow); a template's segment
    count and a segment's duration are worked out in floating point before they are integers (a period starting
    and lasting −10^19 s overflowed); `expand_template` leaves an identifier of a width over 64 as it is written (a
    width of 10^12 was as many bytes in each segment URL).
  - The D-Bus target's own round trip was wrong, not the decoder or the encoder: a message whose body is a NaN
    double (its sign and payload set) decodes and encodes back bit for bit, but no NaN is `==` itself, so the
    decoded message never equalled its copy. The target compares the encodings now; a unit test holds the NaN's bits.
  `cargo xtask fuzz` seeds the container targets from IVF files too.
- Kotlin: a name Kotlin imports into every file (`Unit`, `Map`, `List`, …) is Kotlin's even where a library the
  crate hasn't has an item of that name: `LaunchedEffect(Unit) { … }` said "`Unit` needs the `media` library"
  (kompoz-media-engine has a `Unit` and a `Map` of its own) in a crate without `media`.
- Kotlin: a platform type the prelude doesn't bring into scope is found by its name, as Compose code writes it:
  `clipboard: ClipboardManager` (the type of `LocalClipboardManager.current`), `FocusManager`, `HapticFeedback`,
  `UriHandler`, `WindowInfo`, `Clipboard`, `FocusDirection.Next`, … were "cannot find type" in rustc. The API index
  lists each public type of a library's Kotlin package that `kompoz::prelude` doesn't reach (`outside` records,
  read from the prelude's `pub use`s and globs by `cargo xtask kotlin-index`), and the generated Rust names those by
  their paths (`::kompoz::ui::platform::ClipboardManager`).
- Kotlin: a name a file binds is never taken for a library's: a loop's `for (i in …)`, a lambda's typed parameter
  `{ e: Event -> … }` (and every other binding: destructuring, `catch`, a `when`'s subject) said "`i` needs the
  `media` library" in a crate without it. The library check reads the bindings from the syntax tree.
- Kotlin: a `List<String>` given where the Rust takes a `&[String]` is its elements: a function's `List` parameter
  (a view) or a mutable list was made one element of an array, rustc saying "expected `String`, found
  `ListView<String>`"; a local of one was lent as a slice it isn't.
- Kotlin: a `vararg` the Rust takes as `impl IntoIterator<Item = S>` (`S: Into<String>`): none given is an empty
  list of what its elements convert to (`FileKitType.File()`, the default of `FileKit.openFilePicker(mode =
  FileKitMode.Multiple())`, was "cannot infer type for type parameter `S`"), and a list given to it is its elements
  (`FileKitType.File(listOf<String>())` was one element, "`From<Vec<String>>` is not implemented for `String`").
  A function's result inferred from an overloaded call is the overload its named arguments fit
  (`FileKit.openFilePicker(mode = FileKitMode.Multiple())` gives a list).
- Kotlin: a crate's `#[derive(KotlinProperties)]` struct, every field visible, is a Kotlin data class:
  `DeviceSettings(clipboard = c, batteryAlerts = b)` was E0423 ("cannot find value `DeviceSettings`") and
  `saved.copy(clipboard = c)` E0599 ("no method named `__kz_copy`"). Its constructor takes the fields named or in
  order, the rest from its `Default` (derived, or an `impl Default` anywhere in the crate; without one the error
  names the fields missing); `copy` is a clone with the fields given changed.
- Kotlin: writing a `#[kotlin(set)]` property of a `val` (`val changed = saved; changed.clipboard = c`) was E0596
  ("cannot borrow `changed` as mutable"). The `val` is a `let mut`: the struct is a value, as a data class is, so
  the write changes the `val`'s copy, not `saved` (the guide's Kotlin chapter says so).
- Kotlin: the API index of a crate whose KompozR comes from a `[patch]` in `.cargo/config.toml` is the patched
  checkout's: moving the patch to another checkout of the same version changes neither `Cargo.lock` nor a manifest,
  and the resolve kept in the temporary directory went on naming the old checkout's fragments (Konrul's
  `fun DeviceList(app: App, clipboard: ClipboardManager)` was "cannot find type `ClipboardManager`": the old
  fragments had no `outside` records). The kept resolve is stamped with cargo's configuration files above the
  package and in cargo's home, those not there too; a resolve kept before this is made again.
- Kotlin: a type outside the prelude is named by its path where the generator writes a type it inferred too: a
  function's result (`fun kept(c: ClipboardManager) = Kept(c)`), a captured local's field in an object expression,
  a closure's type from the API index's signatures. Every place a type is written is tested with such types
  (parameters of functions, composables, lambdas and constructors, results, properties and locals, generic
  arguments, nullable and function types, receivers, casts and `is`).
- Kotlin: `import dev.kompozr.ui.platform.ClipboardManager`, a name by its Rust module under its package, was
  "`dev.kompozr.ui` has no `platform`". A type outside the prelude, a free function or a value can be imported by
  the module its crate defines it in, as its Rust path is (a wildcard of such a module too); where several modules
  or crates have a type of the name outside the prelude, the import says which one the file means. Another module
  path is an error naming the right imports ("`ClipboardManager` isn't in `dev.kompozr.ui.focus`: use
  `import dev.kompozr.ui.platform.ClipboardManager` or `import dev.kompozr.ui.ClipboardManager`").
- Kotlin: a free function or value the prelude doesn't bring into scope is called by its name, as Compose code
  writes it: `Dialog(onDismissRequest = { … }) { … }` was E0425 ("cannot find value `Dialog`"), even with
  `import dev.kompozr.ui.window.Dialog`; so were `Popup`, `DialogProperties(…)`, `LocalInspectionMode.current`,
  `isRtlLanguage(…)`, `MIMETYPE_TEXT_PLAIN`, … The `outside` records cover every public type, free function and
  value of a library's package that `kompoz::prelude` doesn't reach (754 functions and 126 values besides 968 types,
  most in ui, foundation, media and graphics), each by the public module a path reaches it through: `window` for
  `Dialog`, which the private `window::dialog` defines (a record named the defining module before, and a type of a
  private module had none). The generated Rust calls them by their paths (`::kompoz::ui::window::Dialog(…)`), with
  trailing lambdas, named and defaulted arguments and type arguments as before; a text constant (`&'static str`)
  is Kotlin's `String`. An import by a private module's path (`dev.kompozr.ui.window.dialog.Dialog`) is an error
  naming the right one, and a function's or value's import by its module path takes its lowercase name
  (`import dev.kompozr.ui.strings.isRtlLanguage`).
- Kotlin: `!!` on a value known not to be null is the value, with Kotlin's warning ("unnecessary non-null
  assertion"): `if (c != null) { Card(app, c!!) }` was E0308 ("expected `Option<IncomingCall>`, found
  `IncomingCall`"). So is `?:` on one (Kotlin's warning too), and `?.` on one calls in `Some`, after `if (x != null)`,
  `if (x == null) return …` (now Kotlin's smart cast of `x` in the statements after it: `x.length` there was E0599),
  in a `when`'s branches (`when (x) { null -> …; else -> x.length }` too) and in `let`.
- Kotlin: `return mutableStateOf(x)` where the function's result is a `State<T>` (or `= mutableStateOf(x)`) was a
  type mismatch: the `MutableState` is converted to the `State`, Kotlin's subtype.
- Kotlin: a parameter of a receiver function type `f: C.() -> R` called on a value, `c.f()` or `f(c)`, was a type
  mismatch (`c.f()` a method call, `f(c)` the value where the closure takes `&mut C`): both call `f` with `c` lent as
  its receiver.
- Kotlin: a data class field of a `Copy` enum (`FocusDirection`) failed clippy's `clone_on_copy`: `Copy` was a fixed
  list of types. The API index records the types that are `Copy` (`copy` records: `#[derive(Copy)]` or `impl Copy`,
  not generic, no other crate's type of the name not `Copy`), and the generator copies their values where it cloned
  them: a local's reads, a data class's getters and fields, a smart cast's narrowing.
- Kotlin: an import by the module path of a type the prelude does bring into scope was refused
  (`import dev.kompozr.ui.focus.FocusRequester`: "isn't in `dev.kompozr.ui.focus`"), and one of a type a private
  module defines, reached through a public one, named an unrelated crate's method in its hint
  (`import dev.kompozr.ui.input.PointerEventType`: "`input` isn't in `dev.kompozr.ui`: use
  `import dev.kompozr.coil.input.PointerEventType`"), so `PointerEventType` needed a Rust `use`. The API index
  records the public module of each name the prelude reaches (`module` records, 1171), and private modules' types
  get their `outside` records: both imports resolve, `.onPointerEvent(PointerEventType.Scroll) { e -> … }` compiles
  with no Rust `use`, and the hint names the crate's own module. An API trait outside the prelude is written by its
  path where a class implements it too (`class N : Modifier.Node(), DrawModifierNode`, `: TextToolbar`; the file
  brings it into scope, `use … as _`, for its methods the class calls, `invalidateDraw()`), and so are
  the names in the trait's method signatures the class's impl copies from the index (`&mut ContentDrawScope`,
  `TextToolbarStatus`, `Option<Rc<dyn Fn()>>`: a file without `use std::rc::Rc` couldn't find `Rc`) and a free function
  Kotlin names qualified (`AnimatedImageVector.animatedVectorResource(…)`). The showcase's Rust `use`s of such
  types and functions are gone, as is the guide's testing example's `use kompoz::test::create_kompoz_rule`. Which
  modules an import may name is one rule now (`kompoz_api_index::importable_module`), which the front end and the
  catalog's lists of a library's submodules both follow: the catalog gives the Kotlin form of the submodules whose
  names the prelude reaches too (`dev.kompozr.material3.carousel`, `dev.kompozr.navigation3.scene`, …).
- Kotlin: a `u64` read from Rust and given back to a Rust method lost its high bits (Konrul's
  `TextButton(onClick = { app.respond(prompt.requestId, true) })` gave `respond` `0x1` for `(1 << 62) | 1`). Every
  property of another of Rust's integer types was read as Kotlin's `Int` through `as i32`, and an `Int` given to an
  integer parameter of another type through `as`: a `u64`, `u32`, `usize` or `i128` was cut to 32 bits on the way.
  Each of Rust's integer types is now kept as its own (`u64` Kotlin's `ULong`, `u32` `UInt`, `u8` `UByte`, `i16`
  `Short`, …; `usize` and `isize` the API's `Int`s; `i64` stays `Long`), from a property, a method's result, a
  lambda's parameter, a `?.` chain; where it meets another integer type — an argument, a declared local, a function's
  result, arithmetic, `?:`, `+=` — it is converted through `as` only where every value fits or both are as wide (the
  bits kept, as `toLong()`/`toULong()` keep them: an ARGB color's `Int`), and checked elsewhere (`kt::exact`: a value
  that doesn't fit throws Kotlin's `ArithmeticException`, a `usize` beyond `Int`'s range read as an `Int`, a negative
  `Int` given to a `usize`); two integers of different types compare by their values (through `i128`). A `u`
  literal too wide for `UInt` is a `ULong`, as Kotlin's; `ushr` of a `Long` shifts its 64 bits (it shifted 32);
  Kotlin's `toUByte()`, `toUShort()`, `toUInt()` and `toULong()` are there; a function's inferred result of such a
  type is that type (it was `_`). The guide's Kotlin chapter says how the types map.
- Android: a removed download is never played from the device again from the moment `MediaDownloads::remove`
  returns, as on the desktop and the web. Media3 removes it on a thread of its own, its index saying it is stored
  whole until that thread marks it removing and its cache keeping the files until they are deleted; a player opened
  right after the removal, asking that index only, could read the stored copy (offline, a removed Smooth Streaming
  stream played: a flaky media check on CI). The removal KompozR asked for is asked first now.

## [0.4.0] - 2026-12-22

### The core and the KompozR libraries (stage 20, first step)

- `kompoz-platform-sys`, a new crate: the platform internals the core platform and the KompozR libraries' own
  platform backends share — the log, the app's id and name, files and directories, the HTTP client (libcurl, WinHTTP,
  HttpURLConnection), the kernel's facilities and `dlopen` (Linux, Android), KompozR's D-Bus client and libcurl
  (Linux), Win32 helpers and WinHTTP (Windows), the system's log, run loop and Objective-C exceptions' catch
  (macOS), JNI, the NDK, the process's VM and the natives' guard (Android). `kompoz-platform` re-exports each at its
  old path (`kompoz_platform::system`, `image_loader::http_get`, `unix::sys`, `linux::dbus`, …).
- The libraries' link-time registry (`kompoz_platform_sys::library`): a library registers its installers by being
  linked (`library!`, gathered from the program's ELF, Mach-O and PE sections and the web module's exports); every
  platform calls them at fixed points — register once per process, Android's natives in `JNI_OnLoad`, start and stop
  per platform start — in a fixed order, each once whichever entry point reaches them (`App::run`, `JNI_OnLoad`,
  `KompozRuntime.ensureStarted`). The umbrella `kompoz` links its libraries; an app on the crates directly writes
  `kompoz_platform::link_libraries!(…)` once; `App::library(..)` registers one explicitly. `KOMPOZ_LOG_LIBRARIES=1`
  logs them.
- `kompoz-media-control` sets the app's identity through its own installer (the core no longer names it);
  `kompoz-mpv` is registered as a library. The previews' registry (`kompoz-preview`) uses the same linked sections.

### The API index per library

- Each library ships its own part of the API index, a fragment in its `kompoz-index/` (`macros.txt` for the macros,
  `kotlin.txt` for the Kotlin syntax; plain text, its format documented in `kompoz-api-index`), written by `cargo
  xtask kotlin-index` and checked by `--check`. At macro time the Kotlin syntax reads the fragments of the
  packages the crate being compiled depends on, the macros those of every package of the build's resolve (cargo's
  resolve, cached between macro calls); no index is compiled into a crate, and third-party libraries can ship
  fragments the same way. The
  34,566-line `index/generated.rs` and `api-index.txt` are gone.
- A name or an import of a library your crate hasn't added is an error that says what to add: "`VideoPlayerSurface`
  needs the `media` library (feature `media` of `kompoz`)". Through the `kompoz` crate, a library behind one of its
  features gets the same error when the feature is off.
- The umbrella's libraries table (`crates/kompoz/libraries.txt`): each crate's library and feature, and the one
  clash table the prelude's picks (Rust's `kompoz::prelude` and the Kotlin syntax's) are generated from. `cargo
  xtask kotlin-index --check` checks the prelude additive: enabling a feature only adds names, never changes what
  one means.

### Media and video leave the core (stage 20, second step)

- `kompoz-video`, a new KompozR library: decoded video frames (their pixel formats, colours and HDR metadata), the
  conversion pass the GPU draws them with — a plug-in of the renderer's (`kompoz_gpu::renderer::content`) — and the
  native video layers' plans, with the AV1, VP8/VP9 and Theora decoders as its features. The core keeps what images
  and devices need under general names (`kompoz_graphics::colorimetry`, `kompoz_graphics::external`).
- `kompoz-media`, a new KompozR library: every platform's media engine (GStreamer on Linux, Media Foundation on
  Windows, AVFoundation on macOS, Media3's ExoPlayer and the NDK's MediaCodec on Android, the web's `<video>`,
  KompozR's own player with WebCodecs or its decoders in a worker, adaptive streams over Media Source Extensions, the
  headless engine), the sound outputs and the downloads, installed by its own hooks. Its Android half is its Gradle
  module `kompoz-media/android` (`:kompoz-media`, with `KompozMediaCodecSupport`), its web half `media.js` and
  `decoder-worker.js`.
- `kompoz-media-control` holds MPRIS, System Media Transport Controls and Now Playing; `kompoz-media-session` Android's
  media session and library and the web's `navigator.mediaSession`; HLS, DASH and Smooth Streaming register their
  formats as they are linked, their Android modules beside their crates. Codecs are features of
  `kompoz-media-engine`, none by default; the umbrella `kompoz` enables them all and links every media library.
- The core platform names no media crate, in any configuration: an app without media builds none of it. What the
  libraries' backends need of it is the documented `kompoz_platform::backend` module (the display's peak and HDR
  headroom, the active media the picture-in-picture window's controls show and drive, the web page's records and
  turns); `kompoz-platform-sys` gains the cross-platform `dl` loader (kompoz-mpv's too) and Media Foundation's
  start-up.
- Web: a KompozR library ships a JavaScript module of its own (`[package.metadata.kompoz.web]` in its manifest);
  `cargo xtask web build` and `package web` put the linked libraries' modules beside the page and list them in
  `libraries.js`, which the page loads after the platform's part (`platform.js`'s `libraryPart`).
- Android: the app template's `settings.gradle.kts` finds every KompozR crate's folder through `cargo metadata`
  (`kompozCrate(name)`); the media modules moved (`crates/kompoz-media/android`, `crates/kompoz-media-hls/android`, …).
- Paths that moved: `kompoz::platform::android::media_session` → `kompoz::media_session::android`,
  `kompoz::platform::web::media_session` → `kompoz::media_session::web`; `PipMediaControl::command` returns the
  core's `MediaCommand`, `pip_media_controls` takes an `ActiveMediaState`. The media fixtures are in
  `crates/kompoz-media/tests/media`.

### WebView, file dialogs and previews leave the core (stage 20, third step)

- `kompoz-webview` carries every platform's WebView engine: WPE WebKit on Linux, WebView2 on Windows, WKWebView on
  macOS, Android's `WebView` and the web's `iframe` (its JavaScript `webview.js`), installed by its own start hook. Its
  Android half is the Gradle module `crates/kompoz-webview/android` (`:kompoz-webview`, with `KompozWebView`).
- `kompoz-filekit` carries every platform's file dialogs: the desktop portal (zenity or kdialog without one) on Linux,
  the common item dialogs on Windows, NSOpenPanel and NSSavePanel on macOS, the document and photo pickers on Android
  (`crates/kompoz-filekit/android`, `:kompoz-filekit`, with `KompozFiles` and its manifest entry) and the browser's
  pickers on the web (`filekit.js`). The dialogs are a `FileDialogs` set per UI thread (`set_file_dialogs`); the
  request and result types moved from `kompoz_ui::file_dialog` to `kompoz_filekit::file_dialog`, and
  `PlatformCallbacks::file_dialog` gave way to `PlatformCallbacks::portal_parent_window` (the portal's parent window).
  In Kotlin `FileKitType` is `plyg.kompozr.filekit.FileKitType`.
- `kompoz-preview` runs the previews instead of the app (`KOMPOZ_PREVIEW`, `KOMPOZ_PREVIEW_LIST`,
  `KOMPOZ_PREVIEW_RENDER`; `kompoz_preview::render`, was `kompoz_platform::app::preview::render`) through the core's
  new `kompoz_platform::backend::set_entry_hook`; without it linked, a `KOMPOZ_PREVIEW…` variable says so in the log.
- The core platform names none of the three, in any configuration. New public hooks: `backend::set_entry_hook`,
  `backend::web::{set_picked_files, save_file, transfer_items, transfer_data}`, `kompoz_ui::platform::visible_parts`
  (was `kompoz_webview::engine::visible_parts`, still re-exported there), and on Android `KompozRuntime.activity`
  and `KompozActivity.kompozView()`. The umbrella `kompoz` links all three.
- An app's Android project includes `:kompoz-webview` and `:kompoz-filekit` (the showcase's and the template's
  `settings.gradle.kts` do); without them a WebView or a file dialog says it can't be shown. Tests moved with their
  code: `-p kompoz-webview --test wpe_webview` and `--test webview_display`, `-p kompoz-filekit --test
  file_dialog_display` and `--test portal`.

### The system services leave the core (stage 20, fourth step)

- Each system service is a KompozR library of its own, carrying its platforms' backends and installed by its own
  hooks: `kompoz-secrets` (the secret store: Secret Service, Credential Manager, the Keychain, Android's Keystore),
  `kompoz-folder-watch` (inotify, ReadDirectoryChangesW, FSEvents), `kompoz-storage-volumes` (UDisks2, the Windows
  volumes, DiskArbitration, Android's StorageManager), `kompoz-authentication` (polkit, Windows Hello,
  LocalAuthentication, BiometricPrompt), `kompoz-haptics` (the haptics engine: Android's vibrator, the Vibration API,
  feedbackd, a Force Touch trackpad), `kompoz-camera` (Camera2, V4L2, Media Foundation, AVFoundation; `kompoz-qr`
  depends on it) and `kompoz-single-instance` (how a desktop app's launches find each other). The umbrella links them
  all and keeps their old paths (`kompoz::ui::authentication`, `kompoz::ui::haptics`, …) beside the new ones
  (`kompoz::authentication`, `kompoz::haptics`, `kompoz::camera`, …); the prelude's names stay.
- `PlatformCallbacks` loses `authentication_availability`, `authenticate`, `haptics` and `camera`: each library has
  its backend setter for tests (`set_authentication_backend`, `set_haptics_backend`, `set_camera_backend`, …).
- What the core keeps, and the hooks the libraries use: `LocalHapticFeedback` (the system's own feedback the
  components ask for) with a new hook on the hosts' lifecycle (`kompoz_ui::host::on_lifecycle_changed`); the run-time
  permissions, with a provider a library sets for a permission a desktop asks for itself
  (`kompoz_ui::permissions::set_permission_provider`: the camera's); the single instance's wish, queue and Android's
  and a macOS bundle's own ways, with the claim a library sets (`set_single_instance_claim`); whether a device has a
  camera (the media query's); Full Disk Access; secure windows; Windows' helper window, whose messages a library
  hooks (`kompoz_platform_sys::windows::helper`: the storage volumes' device changes). `kompoz_platform::backend`
  documents them.
- Android: each library's Kotlin is in its own Gradle module beside its crate (`:kompoz-secrets`,
  `:kompoz-storage-volumes`, `:kompoz-authentication`, `:kompoz-haptics`, `:kompoz-camera`), its class in its own
  package (`dev.kompozr.haptics.KompozHaptics`, …), declaring its own permissions (`USE_BIOMETRIC`, `VIBRATE`, `CAMERA`
  with the optional camera feature) and activities; the app's manifest no longer declares them. Their Kotlin reaches
  the app through `KompozRuntime` only (`applicationContext`, and `activity`, the app's activity while there is one).
- Web: the haptics engine's Vibration API is `kompoz-haptics`' own JavaScript (`haptics.js`); the core keeps the
  short pulse of `LocalHapticFeedback`.
- The D-Bus tests of polkit, feedbackd and the single instance moved with their libraries
  (`crates/kompoz-authentication/tests/polkit.rs`, …).

### The app's notifications leave the core (stage 20, fifth step)

- The app's notifications, their channels, buttons and progress, and the long jobs with Android's foreground service
  are the KompozR library `kompoz-notifications` (`LocalNotificationManager`, `NotificationManager`,
  `NotificationActionHandler`, `startForegroundJob`, `launchForegroundJob` …), carrying their backends: the desktop's
  notification server and the portal on Linux, toasts on Windows, the Notification Center on macOS, Android's
  NotificationManager and the job's foreground service, the web's Notification API. The umbrella links it as
  `kompoz::notifications` and keeps `kompoz::ui::notifications`; the prelude's names stay.
- `PlatformCallbacks` loses `notifications`; a test sets its own (`set_notifications_backend`, or
  `NotificationManager::with_backend`). On the headless platform the library writes the app's notifications
  down, allowed, as the platform did (a `RecordingNotifications` each time one starts).
- The core's line: the data a notification carries (`Notification`, `NotificationType`, `NotificationAction`,
  `NotificationProgress`) stays kompoz-ui's, as the tray icons' `sendNotification` still sends it. On a desktop and the
  web `POST_NOTIFICATIONS` is the library's permission provider's (`PermissionProvider::request` now takes an answer
  given from any thread). On macOS the Notification Center, whose one delegate the tray icons' notifications share,
  stays the platform's, the library showing the app's through `kompoz_platform::backend::macos`.
- Android: `KompozNotifications` is `dev.kompozr.notifications.KompozNotifications` in the Gradle module
  `:kompoz-notifications`, whose manifest declares `POST_NOTIFICATIONS`, `FOREGROUND_SERVICE`,
  `FOREGROUND_SERVICE_DATA_SYNC`, the job's service and the buttons' receiver; neither the core's nor the app's
  manifest declares them any more. A notification that opened the app reaches it through a new core hook,
  `KompozRuntime.addOpenedHandler`. `KompozService` (the app's own services) stays the core's.
- Web: the notifications are `kompoz-notifications`' own JavaScript (`notifications.js`), their records (a click, the
  permission's answer) the library's through `backend::web`. This also brings back web notifications for apps without
  `kompoz-media-session`, whose `session.js` had taken the page's notification methods with it in the second step.
- `kompoz::ui::file_dialog` is back, as a re-export of `kompoz::filekit::file_dialog`.
- The D-Bus test of the app's notifications moved with the library
  (`crates/kompoz-notifications/tests/notifications_bus.rs`).

### The tray leaves the core (stage 20, sixth step)

- The desktops' tray icons are the KompozR library `kompoz-tray` (`Tray`, `rememberTrayState`, `TrayState`,
  `TrayRequest`, `isTraySupported`), carrying their backends: the StatusNotifierItem and its watcher on Linux (its own
  D-Bus connection), the notification area on Windows (hooked on the platform's helper window), the status bar's
  items on macOS. The umbrella links it as `kompoz::tray` and keeps the old paths (`kompoz::ui::window::Tray` …); the
  prelude's names stay. The tray has no Android or web side.
- The data a notification carries (`Notification`, `NotificationType`, `NotificationAction`, `NotificationProgress`,
  `DEFAULT_CHANNEL_ID`, `rememberNotification`) moved from kompoz-ui to `kompoz-notifications`, which the tray uses;
  `kompoz::ui::window::Notification` and `kompoz::ui::notifications` stay. On macOS the Notification Center (one
  delegate for the process) moved with it (`kompoz_notifications::macos_center`: the tray icons' notifications sent
  through `notify_tray`, their clicks heard through `set_tray_click_handler`).
- `Platform` loses `tray_supported`, `sync_trays` and `send_notification`, `Event` loses `TrayAction` and
  `TrayMenuItem`, `ApplicationControl` loses `tray_supported`, `WindowRegistry` its tray list (`kompoz::tray::trays()`
  lists them now). The library's events reach their `Tray` through a coroutine of its own, not the app's event loop.
  A test sets its own backend (`set_tray_backend`); the headless platform's is the library's `RecordingTray`.
- New core hooks (`kompoz_platform::backend`): `paint_image`, `menu_item`, `linux::dbusmenu` (the dbusmenu the window
  menus and the tray icons' menus share), `windows_popup_menu`, and on macOS `menu_item`, `image_of_sizes`,
  `primary_screen_height`, `bundle_identifier`, `bundle_registered`; kompoz-ui's
  `WindowRegistry::{hold_keep_alive, release_keep_alive, keeps_alive}` keeps the app running without a window.
- Linux: the window menus exported for the global menu stay the core's (`linux::global_menu`, the desktop's option
  `global_menu`, before `tray`). The D-Bus test of the tray icons moved with the library
  (`crates/kompoz-tray/tests/tray_bus.rs`), and the headless tests of a tray icon too (`crates/kompoz-tray/tests/headless.rs`).

### Android without Gradle (stage 20)

- `kompoz package android` builds an app with no Kotlin or Java of its own (its activities extending KompozActivity
  with nothing in them, as `kompoz new --android` writes them) without Gradle and without a JDK: from KompozR's
  prebuilt Android bridges, the SDK's aapt2, and the kompoz tool's own dex writer (the R classes of each module and
  library package, written after aapt2 gives the ids, and the app's activities), zip writer (4-byte aligned dex and
  resources, 16 KiB aligned native libraries) and APK signature (v2 and v3, RSA with SHA-256; the debug key made by
  the tool when there is none, PKCS12 and JKS keystores read). `--bundle` adds the app bundle (JAR-signed),
  `--release` a release build, `--keystore` its key (passwords from `KOMPOZ_KEYSTORE_PASSWORD` and
  `KOMPOZ_KEY_PASSWORD`). `--gradle` builds with Gradle as before; it is chosen by itself where the app has code of
  its own or the bridges aren't there. The bridges must be of the KompozR the app links: each module's version, and
  where the app's graph has a module's sources, their hash (carriage returns left out).
- `cargo xtask android bridges` makes the bridges: each module's AAR and the Maven libraries they use (the
  showcase's release classpath, one version of each), dexed by d8 with no R class inside, their manifests,
  resources, assets and native libraries laid out with an index (`kompozr-android-bridges.txt`).
- `KompozResourcesCheck`: a debuggable app's launch intent with `dev.kompozr.check.resources` (packages) checks at
  run time that every R field of those packages names its own resource and every string resolves in every locale of
  the APK; `cargo xtask android resources-check --apk <apk>` asks for it with every bridge package that has resources
  and reads the verdict from the log. CI builds the showcase both ways and runs the check on the emulator on both
  APKs, and the media check on the one built without Gradle.
- The Counter and the Kotlin Counter are Android apps too (`kompoz package android -p counter`): their UI is a
  library (`src/lib.rs`, with `android_app!`) that the desktop program runs as before. Measured (arm64-v8a, release,
  without Gradle): 16.3 MB APK, of which 13.7 MB is the stripped native library and 2.6 MB the dex of the platform's
  bridge with kotlin-stdlib (7.6 MB gzipped); Gradle's APK is the same within 9 KB.

### GPU lightness: shaders per target, Direct3D 11's cache (stage 20)

- A binary includes only the shader forms its target's backends read, no longer all four (803 KB in every binary:
  SPIR-V 369 KB, MSL 153 KB, WGSL 148 KB, HLSL 134 KB): SPIR-V where Vulkan is (Linux, Android, Windows), MSL on
  macOS and iOS, WGSL on the web, HLSL on Windows. `ShaderSource`'s and `ShaderCode`'s fields are under those
  targets' cfgs (`cargo xtask shaders` writes them so); `ShaderSource::code()` makes a device's `ShaderCode` of the
  target's forms. A Linux release build of the counter example is 334 KiB smaller stripped (16,345,248 → 16,002,928
  bytes; `.rodata` 3,566 KiB → 3,233 KiB).
- Direct3D 11's compiled shaders are kept for the KompozR version, the build of `d3dcompiler_47.dll` (its PE headers)
  and the compile flags they were compiled with: an update of either, or other flags, makes the whole cache stale
  (compiled again, and the file written again with the new bytecode alone, not growing with each update); an entry
  cut short or not a whole DXBC container is a miss. `KOMPOZ_GPU_TRACE=1` logs the cache's hits and misses and the
  time spent compiling, to measure a Windows cold start.

### The first frame sooner; the start's diagnostics (stage 20)

- The parts of a start and of a frame are timed (`kompoz_runtime::timing`): with `KOMPOZ_FRAME_TIMES=1` or
  `KOMPOZ_PROFILE=1` a `start-parts` line as the app starts and a `frame-parts` line after a frame that had any —
  the window, the GPU device, the system's font scan, font files and matching, text layout, shaping, line-break
  segmenting, glyphs, the hinter, path splitting, pipelines made in the frame, waited for, and made ahead.
- What the Counter's first frame waited for, measured: the system's font scan (fontconfig's list read by fontique,
  ~23 ms of the ~25 ms composing a 6-node UI) and, on a first start, two pipelines made in the frame (~48 ms each on
  an Intel laptop's GPU). The font scan now starts on a thread of its own as the app starts (beside the window's and
  the GPU device's making; `KOMPOZ_FONTS` set: none), and the frame takes its result.
- A first start, before the app has its own pipeline list, warms a built-in list of the pipelines a first frame
  usually needs (`renderer/first_start_pipelines.txt`); the pipelines listed are made on up to four threads in
  parallel (the cores less two). The list file is written on a first start too: its directory is made if nothing
  had made it yet (before, a first start's list was lost and the second start warmed nothing).
- An app of windows (`application { Window { … } }`, as the showcase is) warms and keeps the pipeline list in its
  windows, which draw, no longer in its root, which draws nothing (before, its windows made every pipeline in their
  first frames at every cold start: the showcase's 15, ~440 ms on an Intel laptop's GPU). The built-in first-start
  list holds the showcase's first screen's pipelines too (11, the Counter's two first): the showcase's cold first
  frame 746 → 315 ms; a Counter's first start pays ~13 ms for the others compiled beside its own.
- macOS: an app's next start no longer dies of a SIGTRAP before its window shows when it needs a pipeline the
  pipelines it kept don't hold. Compiling a pipeline into the Metal binary archive read from the file, its shader's
  function specialized in a way the archive didn't hold, broke Metal's own bookkeeping on macOS 26 ("Unbalanced call
  to dispatch_group_leave()"); nothing is compiled into the archive read any more: the first pipeline it doesn't
  have puts a new archive in its place, which the pipelines made from it are compiled into too.
  `KOMPOZ_GPU_TRACE=1` logs the Metal archive read or made, each pipeline not in it, and the read one replaced.
- `KOMPOZ_INFO=1` logs one block as the app starts (`kompoz: info: …`): KompozR's version and the system, the GPU
  (backend, adapter and what chose them), the window system (Wayland or X11 and the desktop, Win32, AppKit, Android,
  the browser, headless), the media engine, the libraries registered and the dynamic libraries loaded
  (`kompoz_platform_sys::loaded::loaded_libraries`: `/proc/self/maps`, the process's modules on Windows, dyld's
  images on macOS). A library adds its own line with `Library::on_info`; kompoz-media's says its engine.
- Windows: kompoz-platform enables only the windows crate's modules it calls (no longer the Storage, Storage
  Streams, Enhanced Storage, Appx packaging, property system and WinHTTP modules the media controls, the
  notifications and the media library use: each declares its own); Media Foundation's start
  (`kompoz_platform_sys::windows::media_foundation`) is behind kompoz-platform-sys's `media-foundation` feature, which
  the camera and the media library enable. The windows crate's modules a Counter compiles: 48 → 42, 22.8 → 18.0 MB of
  source.
- CI's windows job measures Direct3D 11's cold start with its bytecode cache (the Counter on WARP, three runs without
  the cache and three with it: the first frame, its parts and the cache's hits, misses and compile time in the job's
  summary).

### OpenGL ES 3 and WebGL 2 for old hardware (stage 20)

- `kompoz-gpu-gles`, a new KompozR library (the umbrella's `gles` feature): a GPU backend of OpenGL ES 3.0 through EGL
  on Linux (Wayland, X11, and Mesa's surfaceless platform without a window) and Android, and WebGL 2 on the web (its
  JavaScript, `webgl.js`, a part of the page's glue). It draws with the same shaders as the other backends: `cargo
  xtask shaders` writes their GLSL ES 3.00 too (Slang to SPIR-V, then SPIRV-Cross from its pinned tag, checked by
  glslang's validator), which a binary holds only with kompoz-gpu's `gles` feature (134 KB; the library turns it on:
  an app without it carries none of it, its crate count and size unchanged).
- `Backend::Gles` and `GpuBackend::Gles` (`KOMPOZ_GPU=gles`, also `webgl2`); a backend of another crate registers
  with the device layer (`kompoz_gpu::device::register_backend`, `BackendFactory`; `has_backend` asks it). The
  platforms' automatic order takes OpenGL ES after their own: Linux Vulkan on a GPU, then OpenGL ES, then Vulkan on
  the CPU (lavapipe); Android Vulkan, then OpenGL ES; the web WebGPU, then WebGL 2; the headless platform keeps its
  native backend first (its pictures the tests' and shots'). The Wayland, X11, Android, web and headless platforms
  open their windows for it (`Surface::gles`: `GlesSurface`, `GlesWindow`). A device makes its context current on
  its thread before each use, so two (an app's windows) share the render thread.
- What it hasn't (docs/limits.md): HDR, zero-copy video, GPU timing, pipelines made on another thread or kept between
  runs; 16-bit normalized textures and float targets only where the driver has them.
- The GPU tests run through it (`KOMPOZ_GPU=gles`; `cargo xtask web-gpu-test` passes `KOMPOZ_GPU` to the page): CI's
  gpu job on Mesa's llvmpipe through EGL, the web-gpu job through WebGL 2 in Chrome and Firefox (Firefox on Xvfb,
  `KOMPOZ_FIREFOX_HEADLESS=0`: headless Firefox on Linux has no GL to make a WebGL context with; told to take WebGL
  on the CPU: `webgl.force-enabled`, `webgl.forbid-software` off). A context the browser refuses says its reason
  (its `webglcontextcreationerror` message).
- Linux's automatic order takes OpenGL ES ahead of lavapipe on a GPU only: `GpuAttempt::gpu_only` (and
  `Surface::gpu_only`, which the OpenGL ES device reads) makes it refuse a renderer on the CPU (llvmpipe, softpipe,
  swrast, SwiftShader), the log saying so ("gles (a GPU's only) didn't start: vulkan next"); OpenGL ES on the CPU is
  tried after lavapipe, for a system without any Vulkan driver. Chosen (`GpuBackend::Gles`, `KOMPOZ_GPU=gles`), it
  takes what the system has.
- OpenGL ES windows show a native video layer under them: their frames' alpha is presented while the window shows
  what is behind it (`GlesSurface::transparent`, asked each frame: Wayland's while a layer is under the window,
  Android's while KompozView is translucent; the web's canvas, always with alpha, while the page has a layer under
  it); an X11 window's EGL configuration is its visual's (`GlesWindow::X11`'s `visual`). CI's linux-display job runs
  the Counter (`--features gles`) and the showcase's native layer on Weston and Xvfb through OpenGL ES too.
- OpenGL ES picks its GPU as Vulkan does: a device without a window draws on the GPU EGL's devices rank first
  (`EGL_EXT_platform_device`): the one `KOMPOZ_GPU_DEVICE` names, else the screen's on Auto (an Optimus laptop's
  NVIDIA GPU left asleep: Mesa's surfaceless platform went to libglvnd's first vendor, NVIDIA's), the other on
  `GpuPriority::Discrete`, llvmpipe with `KOMPOZ_GPU_SOFTWARE=1` or `LIBGL_ALWAYS_SOFTWARE=1`; a window's GPU is the
  window system's unless one is asked for (`KOMPOZ_GPU_DEVICE`, Discrete: `EGL_EXT_explicit_device`, its own GPU
  where that one can't draw for the display). Checked in real windows on a laptop's Intel iGPU and NVIDIA RTX 4060
  under KDE Plasma's Wayland session and its Xwayland.
- Fixed: a Wayland window on OpenGL ES presented its first frame in a 1x1 buffer on Mesa (its `wl_egl_window` was
  made before the window's size was known; now made at it), and on Mesa's llvmpipe a resized window's next frame at
  the old size (its EGL surface is made again then). With `KOMPOZ_GPU_VALIDATION=1` a Wayland buffer of another size
  than the frame's is logged as an OpenGL ES error (CI's Weston runs fail on it).

### `kompoz` is the core; each library is a feature (stage 20, breaking)

- **Breaking:** the umbrella crate `kompoz` alone is now KompozR's core — the runtime, the UI, foundation, graphics,
  text, animation, lifecycle and navigation events, the platform, the GPU renderer and the macros. Each KompozR
  library is a feature of `kompoz`, its crates optional: an app builds, links and packages only what it enables. An
  app adds what it uses, for example
  `kompoz = { …, features = ["material3", "icons", "navigation"] }`, or `features = ["full"]` for every library (as
  before this change). The features: `material3`, `material-ripple`, `material3-adaptive`, `icons` (the core set,
  filled) with `icons-filled`, `icons-outlined`, `icons-rounded`, `icons-sharp`, `icons-twotone` (every icon of the
  theme), `navigation`, `navigation3`, `resources`, `coil`, `vico`, `markdown`, `richtext`, `chiptextfield`,
  `placeholder`, `shimmer`, `sonner`, `unstyled`, `reorderable`, `splitpane`, `jewel`, `datatable`, `zoomable`,
  `ratingbar`, `kotstep`, `fluent`, `colorpicker`, `qr`, `scaling`, `motion`, `webview`, `filekit`, `preview`,
  `video`, `mpv`, `media` with `media-codecs-av1`, `-vpx`, `-theora`, `-opus`, `-vorbis`, `-flac`, `-mp3` (KompozR's
  own decoders one by one; `media-codecs` all of them; `media` alone has none, the platform's engines only),
  `media-streaming`, `media-control`, `secrets`, `folder-watch`, `storage-volumes`, `authentication`, `haptics`,
  `camera`, `single-instance`, `notifications`; `test` as before. The guide's part 1 has the table ("Features").
- A library's feature enables those of the libraries it builds on (`qr` → `camera`, `media` → `video` and `filekit`,
  `material3` → `material-ripple`). The umbrella anchors only the enabled libraries' installers
  (`link_libraries!`), re-exports only their crates (`kompoz::media`, `kompoz::ui::camera` …) and their prelude names.
- Enabling a feature only adds names (U15): every name the prelude has means the same item whatever else is enabled.
  The names several crates have are picked in `crates/kompoz/libraries.txt` (`Image`, `Font`, `Job`, `Node`,
  `Content` … the core's; `Contrast`, `Presentation` the media effects'; `Posture`, `WindowSizeClass` Material 3
  Adaptive's …), and a library's pick without its feature is a placeholder whose deprecation note says which feature
  to enable. `cargo xtask kotlin-index --check` checks it in the core alone, each feature alone (with what it
  enables), the key combinations and all of them.
- Kotlin's syntax: a name of a library whose feature is off is the error "`Surface` needs the `material3` library
  (feature `material3` of `kompoz`)"; `Icons.Outlined` and the other themes' modules are empty without their feature
  (their doc says which).
- No KompozR crate takes another's default features any more: the components' libraries take the icons' filled
  theme only (the icons crates' defaults are every theme), the media engine and kompoz-video name kompoz-av1's
  assembly and bit depths. `cargo xtask features --check` checks it, and that each library's feature enables the
  features of the libraries its crates depend on, that `full` is every feature.
- `cargo xtask features` builds the matrix without any tool to install: `cargo check -p kompoz` with no feature,
  each feature alone, the key combinations (`material3` + `icons`; `media` + `media-streaming` + `media-control`; the
  template's `material3`; an adaptive app's), `full`, each example alone, and a crate without features whose Kotlin
  and Rust uses of gated names must fail with the messages above. CI runs it in chunks (the `features` job).
- Budgets: `cargo xtask budgets --check` fails when the counter example (106 crates) or the umbrella's core (108)
  builds more crates than `xtask/budgets.txt` says (`cargo tree -e normal,build`); `full` is 185.
- `cargo xtask new` makes the app with `features = ["material3"]`, which its template uses; the examples enable
  what they use (the showcase and the guide's examples `full`).

### Memory safety: Miri over the pure crates (stage 20)

- CI's `miri` job is a matrix: the runtime as before, and the decoders' own tests on every push: `kompoz-av1`
  (DisjointMut, aligned buffers, atomics), `kompoz-vpx` (the scoped workers), `kompoz-graphics`' JPEG decoder (its
  SSE2 code against the plain code), `kompoz-vorbis`, `kompoz-mp3`, `kompoz-flac` and `kompoz-cpus`. A new weekly
  workflow, `miri-weekly.yml` (and by hand), runs the slower set: AV1 on a real stream on one and two threads (Miri's
  data race checks over the decoder's threads) and its tests in a release build, VP8 and VP9 at 10 bits on one and
  two threads and frame-parallel, `kompoz-gpu`'s pure parts, Theora and Opus. Tests too slow under Miri take
  smaller inputs under `cfg(miri)`, the unsafe paths still taken.
- `kompoz-av1` leaves its assembly out under Miri by itself (`KOMPOZ_AV1_NO_ASM` is no longer needed for it).
- Fixed: two of `kompoz-av1`'s DisjointMut tests were undefined behaviour in release builds (Miri's `--release` run
  flagged them): one made overlapping borrows on purpose where nothing checks them (now run in debug builds alone,
  where the overlap panics), one read through a guard after a raw pointer write into the guard's range (now reads
  through a slice taken before the write, the rule written down). The decoder itself was not affected.
- CONTRIBUTING (both languages) says how to run Miri locally.

### Fuzzing: the parsers and decoders of untrusted input (stage 20)

- A `fuzz/` crate (its own workspace: nobody else builds it) of 20 cargo-fuzz targets in five groups: `kotlin`
  (the Kotlin lexer and parser, the translator), `linux` (D-Bus messages, encoded back the same; the Wayland events'
  decoders), `graphics` (XML, vector drawables, SVG, path data, images), `codecs` (AV1, VP8, VP9, Theora, Opus,
  Vorbis, MP3, FLAC) and `media` (the container probes, the demuxers, HLS/DASH/Smooth Streaming manifests).
- `cargo xtask fuzz list`, `cargo xtask fuzz run <target>… | --group <g> | --all [--time <s>]`: each target for a
  bounded time with ASan and overflow checks, its corpus seeded from the tests' fixtures (a few small seeds are
  committed under `fuzz/seeds/`); `cargo xtask fuzz --check` holds the table and `fuzz/Cargo.toml` together.
- A weekly workflow, `fuzz-weekly.yml` (and by hand: its seconds and group), runs each group's targets; crashes are
  kept as artifacts for 7 days. Changes to `fuzz/` alone start no job of CI.
- Under `cfg(fuzzing)` FLAC's and Ogg's (Theora) checksums are not checked, so mutated input reaches the decoders.
- Fixed, all found by the fuzzing, each with a regression test: an overflow reading an ASF object's length (and the
  four-character-code readers' offsets); a hang of the FLAC demuxer's frame search on its last 16 bytes; a panic on
  a Smooth Streaming `CodecPrivateData` with non-ASCII characters; an overflow of an AVI stream header's duration; HLS
  playlists' overflows on the largest sequence numbers, durations and byte ranges; an overflow on a DASH byte range
  that runs backward; Smooth Streaming's and DASH's
  repeat counts and durations asking for gigabytes of segments (each track now lists at most `MAX_SEGMENTS`,
  200,000).
- CONTRIBUTING (both languages) says how to run the fuzzing locally.

### One Kotlin package scheme for the Android parts (stage 20, breaking)

- The core's Android classes (`KompozRuntime`, `KompozActivity`, `KompozService`, …) stay in `dev.kompozr`; each
  library's are in `dev.kompozr.<library>`, a dot for each word of its crate's name, the same as its Gradle module's
  namespace. Breaking for Kotlin of an app's own that names these classes:
  - `dev.kompozr.KompozWebView` is `dev.kompozr.webview.KompozWebView` (`:kompoz-webview`);
  - `dev.kompozr.KompozFiles` is `dev.kompozr.filekit.KompozFiles` (`:kompoz-filekit`; its manifest entry and keep
    rule follow, so an app's manifest that overrides the activity names the new class);
  - `dev.kompozr.KompozMediaCodecSupport` is `dev.kompozr.media.KompozMediaCodecSupport` (`:kompoz-media`, now with
    the rest of the media's classes);
  - `dev.kompozr.storage.KompozStorageVolumes` is `dev.kompozr.storage.volumes.KompozStorageVolumes`, and the
    `:kompoz-storage-volumes` module's namespace `dev.kompozr.storage.volumes` (its R class's package too).
- `cargo xtask android-packages --check` (in CI) keeps it so: each `crates/<crate>/android` module's namespace, its
  Kotlin and Java files' `package` lines and folders, its manifest's components and its keep rules follow the
  scheme, and every class the Rust side names (`find_class`, a JNI signature's `Ldev/kompozr/…;`, a
  `Java_dev_kompozr_…` symbol) is a class of the Android parts.

### Packaging follows the app's features (stage 20)

- An app ships only the KompozR libraries it added. xtask reads them from the app's own dependency graph for the
  target (`cargo tree -p <app> --target <target> -e normal`: its features as its Cargo.toml enables them, not the
  workspace's unified resolve; a library's crate depended on directly counts too) and maps the crates to libraries
  through `crates/kompoz/libraries.txt` (xtask's `linked.rs`).
- Android: the Gradle settings (the showcase's, and the ones `cargo xtask new --android` writes) find the app's
  modules themselves (`cargo tree`, `cargo metadata`): `:kompoz` and each linked KompozR crate's `android/` module,
  the app depending on each. No fixed list any more, and `./gradlew` alone still builds; the list is written to
  `build/kompozr-modules.txt`, which `cargo xtask package android --check` compares with xtask's own, and it checks
  that no left-out module's permission is in the merged manifest. The counter gets `:kompoz` alone, an app with
  `camera` `:kompoz-camera` and CAMERA, the showcase every module. The showcase's Android Auto entry moved to
  `app/src/media/AndroidManifest.xml`, added with `:kompoz-media` (another crate built in its project has no media).
- The web: a library's JavaScript is in the page only when the app's wasm32 graph has its crate (it followed the
  workspace's unified resolve before: a workspace member got every library's script).
- Linux: the .deb, .rpm and AUR package recommend GStreamer with `media` and WPE WebKit with `webview` (new), libmpv
  only with `mpv` (where the manifest doesn't say), polkit only with `authentication`; the Flatpak's permissions are
  the libraries' (the tray's StatusNotifierWatcher and notification server, before given to every app; new: the
  Secret Service with `secrets`, the MPRIS name with `media-control`, feedbackd with `haptics`, every device with
  `camera`).
- macOS: the bundle's Info.plist has `NSCameraUsageDescription` with `camera` (without it macOS gave no camera).
  Windows: `--no-mpv` where the app has no `mpv` and the manifest doesn't say.
- The guide's packaging part says what's packaged follows the features.

### Icon themes' messages; the binary size an enforced budget (stage 20)

- The Kotlin syntax's icons of a theme whose feature is off say what to enable: `Icons.Outlined.Search` without
  `icons-outlined` fails with "`Icons.Outlined.Search` needs the `icons-outlined` library (feature `icons-outlined`
  of `kompoz`)", the same for `Icons.Rounded`, `Icons.Sharp`, `Icons.TwoTone` and their `Icons.AutoMirrored` forms,
  for an extended filled icon without `icons-filled` (`Icons.Filled.Alarm`, `Icons.Default.Alarm`) and for a core
  set's icon without `icons`. The themes are a table (`icon-theme` lines of `crates/kompoz/libraries.txt`; the
  umbrella's `umbrella.txt` has each theme's feature and the core set's 56 filled icon names), not an item an icon:
  the thousands of extended icons add nothing to a build. In Rust, a theme whose feature is off is a deprecated
  placeholder: `Icons::Outlined::Search()` warns "`Icons::Outlined` needs the `icons-outlined` library …" beside
  rustc's error.
- Fixed: Kotlin's backing `field` (in a property's accessor) was taken for the tray library's `field` and failed to
  build without the `tray` feature.
- The features matrix has a crate with `icons` only, whose Kotlin and Rust icons of other themes must fail with
  those messages and which builds with the themes' features (no false positive; Kotlin's `List`, a core icon's
  name too, isn't one).
- `cargo xtask budgets --size`: the counter's release binary, stripped, against its target's budget in
  `xtask/budgets.txt` (15,870,720 bytes on x86_64 Linux, measured locally until CI records its own) plus a 3%
  tolerance, failing above it where the number was measured (CI against CI's, a machine of one's own against its);
  the release build's time (a clean build's) a warning above 1.5 times the recorded one, never a failure. CI's `linux` job runs it and writes the size, the delta and the lines to record
  into its summary; `--size --update` rewrites the host's lines. CONTRIBUTING (both languages) says what the budgets
  are and how one is changed on purpose.

### Change-based CI (stage 20)

- CI tests what a change touches. A first job, `changes`, runs `cargo xtask affected`, and every other job runs only
  if its answer names the job. The answer comes from the changed files: the packages whose folders hold them (or
  that read them from another package's folder), then the packages whose builds have those, with cargo's own
  feature rules. A library's change tests the library, the umbrella and the apps that enable it.
- A job runs when a package it tests or builds is affected, in its build for the job's platform (that target's
  dependencies). What a job tests or builds comes from its steps: every `-p`, example and xtask command that builds
  an app. The gpu and web-gpu jobs compare the showcase's pages with approved pictures, and the showcase shows every
  library, so a change to any library, such as kompoz-sonner, runs them and they catch its broken look.
- The OS jobs (Windows, macOS, Android and its emulator, cross, the Linux display and the packages) run when a
  changed package carries that OS's code (the core carries every platform), or when a file of their own changes.
  Their tested sets are declared and checked too, but don't select them: a library without an OS's code compiles
  to the same code on every OS, and what differs by OS (fonts, the GPU backend, windowing) lives in the core or in
  the platform libraries, whose changes run these jobs.
  A change to the core, to xtask or to the build (`ci.yml`, the root manifest and lock file, the toolchain,
  `.cargo/`) runs everything. Docs-only changes run the new `docs` job only (`docs --check`,
  `components-list --check`, moved out of the linux job).
- The linux job's clippy and tests run on the affected packages (`-p …`), and so do the cross, Android, Windows,
  macOS and web-check jobs' workspace steps when their jobs run. A full run keeps `--workspace`. A change that
  reaches no app gpu or web-gpu render and carries no OS's code, such as a guide example, runs the Linux jobs only.
- Everything runs on a push to main, on a tag, and on a run by hand by default. The new `selection` input
  (`gh workflow run ci.yml -f selection=affected`) runs only the branch's change against main, or against the
  `base` input's branch or commit (`-f base=stage20`: a branch made from a stage's branch, whose own change to
  `ci.yml` would run everything against main).
- One table, `JOBS` in `xtask/src/affected.rs`, says what each job tests or builds, and `PLATFORMS` says which
  platforms each package carries. `cargo xtask affected --check` (in the linux job) fails on a `ci.yml` job missing
  from the table, on a package a job's steps build that its entry doesn't list (or one it lists that no step
  builds), on an undeclared step over the affected packages, and on a platform the code gates but the table doesn't
  declare.
- `ci-ok` is the one check branch protection should require. It needs every job and passes when none failed (a
  skipped job passes).
- `xtask/ci-times.txt` holds the jobs' times on five full runs before this change. A full run had a median of 192
  minutes of wall clock and 747 runner minutes; Windows took 183 minutes and macOS 140. It also holds targets for
  each kind of change: full 240/900, platform 240/800, packages 75/180, docs 10/10, other 60/90 (wall/runner
  minutes). `cargo xtask affected` estimates a change's time from them; for example, kompoz-sonner's change runs 9
  of 23 jobs, about 59 minutes of wall clock and 161 runner minutes; kompoz-webview's runs 18, about 184 and 765 (a
  core change runs all 23: 184 and 781); a guide example runs 6 jobs in about 59 minutes, and a docs page runs 4
  jobs in about a minute (the selection's own jobs measured on CI: changes, docs and ci-times half a minute each).
  The last job, `ci-times`, measures each run against its kind's target and warns above it.
- The lsp job runs `cargo xtask check -p counter-kotlin` too: the Kotlin Counter checked through the language
  server's shadow project, its errors and warnings on the .kt lines, so it also runs when the Kotlin Counter is
  affected (material3's change, for example).
- The Windows job is split in four, side by side on six runners: clippy; the workspace's tests in three shards
  (the showcase, the core's kompoz and kompoz-gpu, the rest); the app in real windows and on Direct3D 11's WARP; the
  showcase packaged on lavapipe and for Direct3D 11. The runner's lavapipe, validation layer and Media Foundation are
  one composite action. A full run's Windows part takes 54 minutes instead of 2h20m-3h30m; no check was dropped.


### The repository's layout: the core and the libraries (stage 20)

- One workspace, the crates in two folders: `crates/core/*` is the core every app gets (`kompoz`, the runtime, the
  coroutines, the UI, foundation, graphics, text, animation, lifecycle, navigation events, the platform and
  `kompoz-platform-sys`, the GPU renderer, the web's glue, the core count, the macros, the Kotlin syntax and its
  macro, the API index, the test support); `crates/libs/*` are the add-on libraries (Material 3 and its ripples,
  the icons, navigation and Navigation 3, resources and animated vectors, Coil, the components' libraries, WebView,
  FileKit, previews, video, mpv, media with its streaming, controls and codecs, the decoders' threads, the web's
  decoding module, the system services, the tray). The language server is `editors/kompoz-lsp`, beside the
  editors' plugins that start it (`cargo install --path editors/kompoz-lsp`).
- The crates moved with their history (`git mv`); nothing else changed. Every path follows: the workspace's
  members and the path dependencies, the tests' fixtures, `include_str!`/`#[path]`, xtask's commands (`crate_dirs`:
  the Android modules, the features' manifests, packaging's left-out modules, `new`'s paths), CI's artifacts, the
  docs. An app depending on a checkout by path changes `crates/kompoz` to `crates/core/kompoz`; an app depending on
  the repository by git needs no change.

### Versions and compatibility; ready for crates.io (stage 20)

- Every package says what it is and which core it works with, in `[package.metadata.kompoz]`: `part` (`core`,
  `library`, `tool`) and a library's `core` (Cargo's requirement syntax). The core's crates have one version, the
  workspace's; each library has its own (the crates of one library one), written in its manifest. Every dependency
  on another KompozR package has a version — a library's on the core its `core`, any other the package's version —,
  so each package can be published on its own.
- What Cargo doesn't resolve is declared beside it: `[package.metadata.kompoz.android]` (the Android module's
  namespace, SDK levels and Maven artifacts, written from its `build.gradle.kts`), `[package.metadata.kompoz.web]`,
  and `[[package.metadata.kompoz.system]]`, the system libraries a package loads at run time with the versions that
  work (libmpv 0.35 or later, GStreamer 1.22 or later, WPE WebKit 2.5x, the WebView2 runtime, the Vulkan loader,
  OpenGL ES, libcurl, Wayland's and X11's libraries).
- The tested set (a BOM), `kompoz-set.txt`, and the compatibility matrix, `compat-matrix.txt`, published with the
  umbrella: every package's version and declaration, and every (package version, core version) pair CI built.
  kompoz-api-index's new `compat` module reads them (versions and Cargo's requirements, the set, the matrix, an
  app's check with what to use instead) for the `kompoz` tool.
- One core per app: `kompoz-runtime` `links` to `kompozr-core`, so a library made for another core fails as Cargo
  resolves the dependencies, before anything is built, instead of building two cores and failing on their types.
  A library whose declaration doesn't take the app's core is an error at the build's first macro, saying which
  version to use.
- `#[deprecated]` reaches the user: `#[kompozable]` and `#[named]` put it on what callers name (the composable's
  constant, the function, the builder of a call by name, the method and its builder, an extension trait's
  declarations) instead of the hidden function, where only the crate's own generated call saw it. A use from Rust or
  from the Kotlin syntax now warns with the note; Kotlin's `@Deprecated(message, ReplaceWith(…))` becomes
  `#[deprecated(note = …)]`. An API is deprecated for at least one minor version before it is removed.
- xtask: `cargo xtask versions [--check | --set <core|library|crate> <version>]` writes and checks all of the above;
  `cargo xtask compat` builds the matrix's pairs crossed with the releases (`v*` tags with a set); `cargo xtask
  publish --list | --dry-run [--verify] | --yes` orders the packages by their dependencies and checks what
  crates.io would get (each package's files, its `.crate`), or publishes on a maintainer's decision. CI's linux job
  runs `versions --check`, `publish --dry-run` and `compat`.
- kompoz-macros compiles its own copy of kompoz-resources' XML reader (a `#[path]` out of the package wouldn't be
  in it once published; `cargo xtask versions` keeps the copy the same).

### The `kompoz` tool (stage 20, breaking)

- The app-facing commands moved out of xtask into `kompoz`, a command-line tool of its own repository
  ([kompoz-tool](https://github.com/kasimtmc/kompoz-tool); `cargo install --locked --git
  https://github.com/kasimtmc/kompoz-tool kompoz-tool` until it is on crates.io): `kompoz new | dev | check | preview
  | package | windows-dist | web build|serve` work on any app in its folder (`-p`, `--manifest-path`), with KompozR
  from a path, Git or crates.io (`new --framework`), so `cargo kompoz` is gone; an app without its own `android/` gets
  a Gradle project made in its target directory.
- New commands: `kompoz add`/`remove` (a library's feature or crates in Cargo.toml, comments kept; the resolved
  KompozR packages checked to go together; the Android modules and permissions said; the prebuilt parts fetched,
  asking first), `kompoz doctor` (the toolchain per platform, an app's compatibility, `--install`/`--update` after a
  yes, `--sysinfo`), `kompoz licenses` (what the app ships and its licenses, `--out`, `--json`) and `kompoz packages`
  (GStreamer, WPE WebKit, libmpv, lavapipe and the Vulkan loader, prebuilt, SHA-256 checked, in a per-user store).
- `cargo xtask new | package | windows-dist | dev | check | preview | web build|serve` stay for KompozR's CI and
  release: they run the tool (xtask/src/tool.rs) at the revision `xtask/kompoz-tool.toml` pins (`cargo xtask tool
  install`; `cargo xtask tool test` runs the tool's tests on this checkout).
- The editors run `kompoz`: VS Code's **KompozR: New App / Add Library / Remove Library / Doctor / Package App**
  (tasks in the terminal; `kompozr.tool.path`), RustRover's and CLion's Tools, KompozR actions (the Run tool window;
  adding downloads prebuilt parts only when the user says so), and Kate's external tools that `kompoz-lsp --kate`
  installs (New App, Add Library and Remove Library from the selected text, Doctor, Package).

### The language server: warnings, Kotlin's signatures, ranked completion, `--check` (stage 20)

- kompoz-lsp puts rustc's warnings on the Kotlin's own lines as it does its errors (a deprecated name, an unused
  value), in the editors and on the command line.
- Signatures are written as Kotlin declares them — `fun Text(text: String, modifier: Modifier = Modifier, …)`, with
  Kotlin's types and defaults where the API index has Rust's (`impl Into<String>`, `Option<Rc<dyn Fn()>>`,
  `Color::Unspecified`) — in hovers and completion details, and in signature help, which is new: the parameters of
  the call being written, the current one marked.
- Completion is ranked by relevance: a name that starts with what is typed before one whose humps match it (`fMS`
  gives `fillMaxSize`, `LC` `LazyColumn`), composables first where one can be called, then by where a name comes
  from (locals, the crate's own Kotlin and Rust, the libraries the package depends on, the others; a library the
  app doesn't have is last and named). The list is cut to its best 150 with `isIncomplete`, so the editor asks
  again as more is typed (it was the first 400).
- Each package of a workspace is checked in a target directory of its own shadow project (the first package's was
  used for all), honouring `CARGO_TARGET_DIR` and cargo's configuration.
- `kompoz-lsp --check [-p NAME | DIR] [-- cargo's arguments]` runs a package's `cargo check` and prints rustc's
  errors and warnings at the Kotlin's lines, rustc's way, the Rust place as a note; it exits with 1 when there were
  errors. `kompoz check` and `cargo xtask check` run it.

### The guide: pixels and dp; how typed text arrives (stage 20, docs)

- Two new parts of the guide, in English and Turkish, with examples CI compiles and runs: "Pixels and dp" (Layout)
  and "How typed text arrives" (Text and input: key events, and a text input session of one's own).
- What their examples needed: the prelude has `LocalTextInputService`, `TextInputService`, `TextInputSession`,
  `ImeOptions`, `TextEditState` and `PointerInputScope`; a `TextInputSession` is clonable (a handle, as Kotlin's
  reference). Kotlin's syntax: `TextEditState()`, `ImeOptions()`, `EditProcessor()`, `Int.toChar()`.

### The stable API: the MSRV, the API-break check, the manifest standard, third parties' libraries (stage 20)

- **The MSRV is Rust 1.95**, the workspace's `rust-version`, inherited by every package: the newest `rust-version`
  of the dependencies (parking_lot's `lock_api` 0.5). Raised only by a minor release (0.x: a minor one). `cargo
  xtask msrv --check` (the linux job) holds it to the dependencies, CI and the docs; CI's new `msrv` job checks the
  affected packages with Rust 1.95 itself. The one newer API our code used (`isolate_lowest_one`, Rust 1.97, in
  Kotlin's `Random.nextInt`) is written out.
- **The API-break check**: `cargo xtask api` (CI's new `api` job) compares every package's public API with the last
  release's (the newest `v*` tag) under each feature set of the umbrella's matrix, from rustdoc's JSON on the web's
  pinned nightly (nothing to install), the re-exports followed across the crates. A removed, gated or changed path
  must be deprecated in the release or acknowledged with its reason in `xtask/api-breaks.txt`; a package with breaks
  must take a breaking version. The breaks since 0.3.0 (the libraries out of the core and behind features, the
  platform crates' split) are acknowledged there.
- **cargo-semver-checks' lints** beside it: `cargo xtask semver` (the api job's next step, cargo-semver-checks 0.52.0
  pinned in CI) runs them on the api check's rustdoc JSON of both trees, each package configuration under each
  feature set, for what a signature doesn't show (auto traits and trait impls lost, exhaustive structs and enums
  grown, traits gaining required items or sealed, `#[must_use]`, `#[repr]` …). Their breaks are acknowledged in
  `xtask/api-breaks.txt` as the api check's, or per lint (`semver:<lint> <path pattern> <why>`).
- **The manifest standard**: what an app's and a KompozR package's `[package.metadata.kompoz]` carry, their types and
  values, as data (kompoz-api-index's `manifest` module) and as a reference page
  ([docs/reference/en/manifest.md](docs/reference/en/manifest.md): the keys, Cargo's fields, the version,
  permissions, file types, signing). `cargo xtask manifests --check` (the linux job) checks every manifest of the
  repository against it, unknown keys with the nearest known one suggested.
- **Libraries on top of KompozR**: the rules a third party's library keeps (name, manifest, `part = "library"` and
  its core, `kompoz` without default features, Compose's API shape and a `prelude`, Kotlin packages and index
  fragments, platform parts, licences, tests): [docs/reference/en/libraries.md](docs/reference/en/libraries.md); the
  `kompoz` tool's `kompoz new --library` makes one that keeps them.

### Android's accessibility leaves out what is covered (stage 20)

- Android's accessibility tree and content capture (and the translations shown) leave out the nodes covered by the
  siblings drawn over them, as Compose's Android `getAllUncoveredSemanticsNodesToIntObjectMap` does: a window's
  unmerged tree walked from each node's last-drawn child (`z_index` counted), a node that tells accessibility
  something (not hidden nor transparent; merging, or with an accessibility property) covering its touch bounds for
  those below it; a node with nothing uncovered is left out with everything in it, and each node shown is told with
  the box around its uncovered part (`SemanticsNode::uncovered_nodes`). A button under a surface is no longer
  reachable by TalkBack. The desktops' and the web's trees keep covered nodes, as Compose Desktop's do.

### VoiceOver on CI's Mac (stage 20)

- The macos job reads a test window from another process through the macOS Accessibility API, as VoiceOver reads
  it (`kompoz-platform`'s `macos_assistive`): roles, subroles, role descriptions, labels, titles, values and ranges,
  frames on the screen, parents up to the window, the actions offered, the element at a point, presses, a slider
  stepped and set, a field focused with its selection and value set, Tab moving the focus, AppKit's notifications
  through an AXObserver. Then VoiceOver itself, made scriptable on the throwaway runner
  (`scripts/macos-voiceover-setup.sh`, as guidepup's setup does): its cursor moved over the window, what it says
  read back, its action on a button and a switch. The runner image grants the Accessibility permission to the
  runner's agent; without it, or without VoiceOver's AppleScript, the tests skip, and CI requires both.
- Fixed on macOS: VoiceOver said every element was collapsed, and every element offered every action — AppKit lists
  an attribute or an action for each method an element implements unless the element says which apply
  (`isAccessibilitySelectorAllowed:`, now answered from the node); a field's label was said twice (its description
  and its title; now its title alone).

### Touch selection on the web: the text toolbar, the keyboard kept up (stage 20)

- A touch selection on the web shows the text toolbar (Compose's TextToolbar: Copy, Paste, Cut, Select all, the
  items the field or the SelectionContainer offers), where before nothing showed. A page can't open the browser's
  own menu over a canvas, so the page draws one over the selection, in the platform's look and order (Android's
  floating toolbar; Apple's edit menu: Cut, Copy, Paste), its texts the framework's in the app's language (the
  browser's, or the one the app asks for with `KOMPOZ_LANGUAGE`, as the app's own texts are). Copy and
  Cut write the clipboard inside a copy or cut event of the page's own, as Ctrl+C does, so they work in a page served
  over plain http too (a phone opening `kompoz dev web`'s address), where the Clipboard API isn't there; Paste reads
  the clipboard through the Clipboard API, asked within the tap (Chrome's permission prompt, Safari's and Firefox's
  paste button), else pastes what the app copied. The clipboard can't be read without asking, so a field taking the
  typing is always offered Paste, as the browser's own fields are.
- The on-screen keyboard no longer closes and opens again each time the selection changes (a handle dragged, a new
  long press): the hidden text area's keyboard attributes (`inputmode`, `enterkeyhint`, `autocapitalize`,
  `autocorrect`, `spellcheck`) and its place were written again at each move, to the same values, and a phone's
  browser restarts its keyboard as an attribute of the focused field is written. Only what changed is written now,
  `aria-multiline` (written at each move of the caret) too.
- Nor at the end of a long press on a field: Chrome on Android shows its context menu as the finger lifts, and
  first moves the focus as a mouse's press there would, taking it from the hidden text area (the keyboard closed,
  then opened again as the app gave the focus back). A finger's or a pen's press on the canvas while a field is typed
  into now calls off its pointerdown, as a mouse's mousedown already was: the browser makes no mouse events of the
  touch and leaves the focus where it is. The app's touches, its scrolling and the tap's click are unchanged.
- The web's languages begin with the browser's own (the one it speaks to the user in, its default locale), then
  the ones it asks websites for (`navigator.languages`), as an Android app follows the system's language: a phone's
  Chrome in Turkish whose content languages began with English (they are set apart from its own language) showed the
  framework's texts in English — the text toolbar's Copy, Paste beside Chrome's own Turkish clipboard prompt, and
  the date picker's, the menus', the screen readers' names. The list is read again when the browser says it
  changed (`languagechange`), and the document's language (`<html lang>`, what a screen reader reads the mirror in)
  is the app's, no longer always English.
- `cargo xtask web test`: the showcase's script on the web adds a finger's long presses on a field, the toolbar's
  items, Copy and Paste tapped, and that the text area's attributes were not written again nor its focus lost
  meanwhile (app.js's new `touchdown`, `touchup`, `toolbar`, `toolbarclick`, `watch` and `watched` actions). In
  Chrome the fingers are a touch screen's, sent through the DevTools protocol (Chrome opened with a DevTools port;
  xtask's devtools.rs, std alone), so the browser's own gestures follow them.
  Chrome runs in Turkish asking websites for English, the page's query naming no language: the toolbar's and the
  mirror's Turkish are the browser's language's.

### Video effects' colours on frames in memory: OpenGL ES on Android (stage 20)

- A player's video effects' colours (`set_video_effects`: `HslAdjustment`, `RgbMatrix` and its filters, `Contrast`,
  `Brightness`, `RgbAdjustment`, `SingleColorLut`) and its colour transform (log footage, a LUT) are now drawn on
  frames that come in memory too, where before they were drawn only on decoders' frames. On Android with OpenGL ES
  (no hardware buffer imported: ExoPlayer's frames drawn into RGBA) black and white showed the video in colour, while
  the geometry and the overlays were drawn. The surface now draws such a frame as a decoder's frame of its pixels
  through the same LUT (no copy), and draws the paused frame again when the effects or the transform change.
- `video_surface` (kompoz-media-player): each colour effect, several at once and with a quarter turn, set while
  paused, on frames in memory and on decoders' frames, the colour the effects' model gives; it runs on OpenGL ES
  too (`KOMPOZ_GPU=gles`).

### NVIDIA's decoded frames on the GPU without a trip through the CPU (stage 20)

- Linux's GStreamer engine (kompoz-media): NVIDIA's own decoders (`nvh264dec`, `nvh265dec`, `nvav1dec`, `nvvp9dec`…:
  NVDEC's, gst-plugins-bad's nvcodec) gave each frame in memory — copied out of the GPU by the decoder, uploaded again
  by the renderer. Where the renderer draws on that NVIDIA GPU with Vulkan, the app sink now asks for CUDA's memory
  (`memory:CUDAMemory`: NV12, P010, P012, 4:4:4 and G'B'R' at 8 bits) and hands each frame over as it is
  (`VideoBuffer::Cuda`): the renderer makes images of its own, one per plane, in memory exported as opaque file
  descriptors (VK_KHR_external_memory_fd), which CUDA imports (`cuImportExternalMemory`) and copies the frame into,
  inside the GPU (CUDA's memory can't be given to Vulkan as it is: one copy in video memory, none through the CPU or
  across the bus). A few image sets per video size are taken in turn, never one a frame in flight still reads; a
  frame drawn again (a paused video) isn't copied again.
- The CUDA driver API (`libcuda.so.1`, NVIDIA's driver's) and GStreamer's CUDA library (`libgstcuda-1.0.so.0`) are
  loaded at run time, only when the renderer's GPU is an NVIDIA one (never linked; nothing for an app or a machine
  without them, and a laptop's sleeping NVIDIA GPU isn't woken when the integrated one draws). Elsewhere — another GPU
  drawing, OpenGL ES, no CUDA, `KOMPOZ_NO_CUDA=1` — the frames come in memory as before; a renderer that can't take a
  CUDA frame draws it read back, and a copy that fails turns the path off for later players (logged).
- Measured on an RTX 4060 laptop GPU (release build, each frame drawn): 1080p60 H.264 from about 37 % of a core to
  19 %, 4K30 10-bit HEVC from about 76 % to 34 %.
- Where the renderer draws on the GPU of the VA-API decoders GStreamer picks (the dmabuf path), those decoders now
  rank above NVIDIA's (GStreamer ranks both primary + 1; NVIDIA's came first by name): a laptop drawing on its
  integrated GPU decodes there and imports the frames where they are, its NVIDIA GPU left asleep, rather than having
  NVIDIA's decoder copy each frame out and the renderer upload it (here 1080p60 from about 66 % of a core to 38 %,
  4K30 10-bit from 148 % with dropped frames to 69 %). A codec the VA-API driver doesn't decode still goes to
  NVIDIA's; a rank set with `GST_PLUGIN_FEATURE_RANK` is kept.
- kompoz-graphics/kompoz-video: `ExternalBuffer::Cuda` (`VideoBuffer::Cuda`), the `CudaFrame` trait and
  `CudaTarget`, `ExternalImports::cuda_device_uuid`; kompoz-gpu: `Device::cuda_device_uuid`; kompoz-media:
  `linux::player::cuda_frames_copied()`. CUDA is listed among kompoz-media's optional system libraries.
- The `nvidia_cuda` test (kompoz-media) draws NV12 and 10-bit frames of NVIDIA's decoders on the NVIDIA GPU, each
  copied once by CUDA and the same as the frame read back, a playing video's frames through the image sets, clean
  under Vulkan's validation; it is skipped without an NVIDIA GPU (CI has none). `KOMPOZ_CUDA_MEASURE=<video>` measures
  the CPU time of playing a video so.

## [0.3.0] - 2026-12-19

### Direct3D 11 on Windows

- A Direct3D 11 backend in `kompoz-gpu` beside Vulkan, with everything Vulkan draws (paths, clips, layers, effects,
  shadows, stretch, text and colour glyphs, images in their colour spaces and HDR, meshes, read-backs), the same
  goldens passing: feature level 11_0 or later on a GPU, else WARP; a DXGI flip-model swapchain (HDR10 and scRGB
  while Windows' HDR is on, the content's HDR10 metadata told), DirectComposition under native video layers (its
  shared textures drawn into directly), video frames from Windows' decoders shared without a copy (NV12, P010 and
  RGB), GPU timing, the debug layer (`KOMPOZ_GPU_VALIDATION=1`), and a device Windows removes (TDR, a driver update)
  made again with the window drawn again. Its shaders are HLSL that `cargo xtask shaders` writes from the Slang
  sources (committed, checked by `--check`), compiled at run time by Windows' `d3dcompiler_47.dll` and kept in the
  app's pipeline cache.
- Choosing the GPU backend: `App::gpu_backend(GpuBackend, GpuFallback)` and Kotlin's `application(gpuBackend =
  GpuBackend.Direct3D11, gpuFallback = GpuFallback.Fail)` (also `singleWindowApplication`): `Auto` (Vulkan on a GPU
  with a Vulkan driver, else Direct3D 11 on the GPU or WARP, then lavapipe), `Vulkan`, `Direct3D11`, `Software` (WARP,
  then lavapipe); `GpuFallback.Auto` (the default) or `Fail` when the choice can't be had. `active_gpu()` and
  `active_gpu_name()` (Kotlin's `activeGpuName()`) say what draws. `KOMPOZ_GPU=d3d11|vulkan|software|auto` overrides,
  `KOMPOZ_GPU_BLOCK` tries the known-bad-driver list's path.
- `cargo xtask windows-dist … --gpu-backend auto|vulkan|d3d11|software`: a package built for one backend; a Direct3D
  11 one ships no lavapipe or Vulkan loader.
- The showcase: `--gpu-backend <name>`, and what draws it in its about dialog (F1).

### Smooth scaling

- `kompoz-scaling` (in the facade's prelude; Kotlin's `plyg.kompozr.scaling`), KompozR's own, beside Compose's APIs:
  `SmoothScaling(policy) { … }` with `SmoothScalingPolicy` and the `standard`, `phone`, `desktop` and `dense`
  profiles; `fluid(min, max)` for dp and sp (CSS `clamp()` by the window's width; text never under the policy's floor,
  the font scale on top); `currentSmoothWindowSizeClass()` and `rememberBreakpointIndex` with hysteresis;
  `Modifier.smoothReflow()` (an element moved by a layout change glides there through `LookaheadScope`; the window's
  own resizing isn't animated); `AdaptiveRow` with `Overflow.Wrap`, `Menu`, `Scroll` and `HideByPriority`
  (`Modifier.overflowPriority`); `Modifier.minimumTargetSize()` (48 dp under a finger, 24 dp under a mouse) and
  `Modifier.readableWidth(maxCharacters)`. Content larger than the window scrolls instead of being cut off; what
  belongs to the window stays in it as the content scrolls under it (a `Scaffold`'s bars, button and snackbar, a
  `NavigationSuiteScaffold`'s bar or rail and primary action: `LocalShownArea`), so a phone narrower than a screen
  needs still shows every tab.
- The window's minimum size from its content (`WindowMinSize.FromContent`, `Fixed`, `Unset`), set on Wayland, X11,
  Windows and macOS: the smallest width at which no label wraps and the smallest height at which each scroller's
  content shows whole and no floating action button covers it (worked out once after each layout pass, a walk of the
  laid-out tree); a window under it grows to it. `SmoothScalingInfo.minimumSize()` reads it.
- `smoothNavigationSuiteType()` for `NavigationSuiteScaffold`: Compose's bar or rail with the size classes'
  hysteresis, an expanded rail on an expanded window and a rail only where the content fits beside it; the window's
  least size is the bar's. Under a `SmoothScaling` a `NavigationSuiteScaffold`'s change of form glides (the old
  form's room eases into the new one's, the new component slides in; the animator duration scale and reduced motion
  respected). `NavigationSuiteScaffoldLayout` has intrinsic measurements.
- Asking a content's intrinsics for its least size changes nothing and costs no frame: what layouts write as they
  measure for it is discarded (`TabRow`, `Slider`, `RangeSlider` and text fields also keep their state and caches
  to their real measure), lazy lists and pagers need nothing along the axis they scroll, a default minimum size
  (`defaultMinSize`) yields where words may wrap, and the least size follows a change of the content once it has
  settled (at most five times a second), not at every frame of an animation or a scroll. What fits any width needs
  none of it there: a column asks its children's widths with all the height they want (a flow row's items wrap), a
  picture scales (a bitmap, Coil's images; an icon keeps its size), a text field scrolls its
  text, a chart (Vico) fits its width, a button group can put its items in its menu, a chip text field wraps its
  chips, and a required size (`requiredWidth`) overflows its parent as in its layout; an "at least" bound
  (`widthIn(min = …)`) yields where words may wrap.
- Live resizing: X11 windows take part in `_NET_WM_SYNC_REQUEST` (the window manager waits for each size's frame);
  macOS draws a frame during a live resize and no longer stretches the previous one; `KOMPOZ_RESIZE_LOG=1` logs how
  long each resize took to be drawn.
- The showcase's "Akıcı ölçekleme" section and the guide's "Smooth scaling" (layout). The showcase scales smoothly
  as a whole: its window can't be made smaller than its home screen needs, its navigation glides between bar and rail.

### Smooth text transitions

- `SmoothText(transition) { … }` (KompozR's own, in `kompoz-foundation`; Kotlin's `plyg.kompozr.foundation`): every
  text under it (`BasicText` and so every design system's `Text`, through `LocalTextTransition`) glides to its new
  height when it wraps to more lines or fewer or its text or size changes, and what is below it moves with it, instead
  of jumping. `TextTransitionDefaults.standard()` (the height; Material 3's standard spatial spring),
  `crossfade()` (the old words fading out as the new ones come in; its effects spring), `none()`, and
  `TextTransition(sizeAnimationSpec, fadeAnimationSpec)`. A change of the room a text has (the window resized) is
  followed at once, its first layout isn't animated, it is clipped only while it glides, and with animations off
  (reduced motion, a duration scale of 0) texts change at once.
- `Modifier.animateContentHeight(animationSpec, alignment)` (KompozR's own, in `kompoz-animation`, on
  `animateContentSize`'s machinery): only the height animates, only for a change of the content.
- The showcase's list screen shows its scrolling state in its status line again ("· kayıyor"), the line's wrap on a
  narrow phone gliding instead of making the list below jump. The guide's "Text that changes smoothly" (text and
  input).

### Images decoded smaller

- A PNG (interlaced, 16-bit, palette, transparency and gamma as before) or a WebP (lossy, lossless, with alpha, an
  animated one's first frame and its frames) asked for smaller is scaled down a row at a time as it is decoded, never
  held whole: a 3000 x 2000 one decoded to 1/8 holds 0.7 to 2.2 MB at most instead of 24 MB, its pixels those of the
  whole picture averaged, to the bit. WebP is decoded by KompozR's own decoders, made from image-webp's.
- Coil's `precision`: `Precision.EXACT` (a request's default; `ImageLoader.Builder.precision`) makes the image exactly
  the size resolved, `FIT` or `FILL`, scaled up too; `Precision.INEXACT` (`AsyncImage`'s when its request says
  nothing) keeps the power of two. `ImageRequestSize::with_exact`, `exact_image_size`, `resize_exact`,
  `decode_exact_size` without Coil. `Precision`'s entries are `EXACT` and `INEXACT` in Kotlin.
- HEIC and AVIF load on Windows (WIC, with Microsoft's HEIF and AV1 extensions) and macOS (ImageIO), decoded smaller by
  the system's own scaling; on every platform a HEIF's thumbnail at least as big as asked is decoded in its place
  (`heif_thumbnail`): a 4000 x 3000 HEIC shown at 250 px, 65 ms and 36 MiB instead of 254 ms and 158 MiB on one PC.
  The web scales a browser-decoded image with high smoothing quality.

### QR codes and the camera

- `kompoz-qr` (in the facade's prelude; Kotlin's `io.github.alexzhirkevich.qrose` and `plyg.kompozr.qr`): qrose's
  `rememberQrCodePainter(data) { … }` and `QrCodePainter`, with `QrOptions` and its builders (`shapes`, `colors`,
  `logo`, `background`), the pixel, ball, frame, logo and code shapes (`QrPixelShape.roundCorners()`,
  `QrBallShape.circle()`, `QrCodeShape.hexagon()` …), solid, built, random and image brushes, logo paddings, `Auto`'s
  error correction level; KompozR adds a quiet zone (`quietZone`, 4 modules).
- A QR encoder and decoder of KompozR's own in pure Rust (ISO/IEC 18004: versions 1–40, levels L/M/Q/H, numeric,
  alphanumeric, byte and ECI segments, the mask of least penalty; finder and alignment patterns under perspective,
  Reed–Solomon's correction, UTF-8 and Latin-1 text, light-on-dark and mirrored codes): `QrCode.encodeText`,
  `decodeQrCode(bitmap)`, `decodeQrCodes`, `decodeQrCodesLuminance`.
- `QrScanner(onResult, onCancel)`: the camera's preview under a viewfinder, each frame read off the UI thread, each
  code reported once while it stays in view; the camera's permission asked inside (the rationale after a no, the
  system's settings after a no for good, looked at again as the app resumes), no camera said, close and back cancel;
  English and Turkish texts (`QrScannerStrings`). No Play services or ML Kit.
- kompoz-ui's `LocalCamera` (`Camera`: `permission`, `requestPermission`, `openSettings`, `start`): Camera2 on
  Android (the permission asked from a transparent activity of KompozR's), AVFoundation on macOS, Media Foundation on
  Windows, V4L2 on Linux (YUYV and Motion JPEG); frames as luminance and a picture, with their turn and mirroring.
- The showcase's "QR kodları" section (the code of what is typed; a scan button where there is a camera) and the
  guide's "QR codes and the camera" (platform services).

### Secret store

- `SecretStore`: small secrets (tokens, keys) kept in the system's secret store under the app's id (or a service of
  the app's choosing): `set`/`setString`, `get`/`getString` (null when nothing is kept), `delete`, all suspending and
  giving a `Result` whose `SecretStoreError` says why (`Locked`, `UserCanceled`, `Unavailable`, `TooLarge`,
  `InvalidKey`, `Platform`). Linux: the Secret Service over KompozR's own D-Bus (the default collection, unlocked or
  made by the service's prompt; a cancelled coroutine dismisses it). macOS: the login keychain's generic passwords.
  Windows: the Credential Manager's generic credentials (at most 2560 bytes a secret). Android: files of the no-backup
  storage sealed with AES-GCM by a non-exportable Android Keystore key. Not on the web (`Unavailable`). Tests set a
  `MemorySecretBackend`.

### Navigation

- `navigateUp()` goes up as Compose's Android controller does: with one destination on the stack (the app opened at
  it by a deep link, or the stack popped to it), the stack starts over at its nearest graph that doesn't start with
  it (that graph's start destination, with the graphs and start destinations below it), instead of giving false;
  false only on the start destination of every graph it is in.
- `NavController.deepLinkTo(route)` (Rust: `deep_link_to`) builds the link that opens the app at a destination: its
  deep link's pattern filled with the route's arguments (a typed route's value too). `androidIntentUri(link,
  applicationId)` writes it as Android's intent URI (`Intent.parseUri` makes the intent a notification's
  `PendingIntent` takes), `webAddress(page, link)` as the web app's address; on the desktop it is the program's
  argument.
- Decided, in docs/limits.md: Navigation 2's Android-only API (XML graphs, Safe Args, `ActivityNavigator`,
  `NavDeepLinkBuilder`) is not ported; its useful ideas are.

### Kotlin syntax

- An app's Rust function takes a Kotlin `vararg`: its doc comment's `Kotlin:` line declares it
  (``/// Kotlin: `joinWith(separator: String = "-", vararg parts: String): String` ``), its parameters' Kotlin names
  and defaults too, and the Rust takes a `Vec<T>` or a `&[T]`. The Kotlin gives it values, a spread array (a Kotlin
  function's own `vararg` passed on, `*words`) or an array by name; `vararg args: Any?` takes each value as Kotlin's
  object (`Vec<Option<Rc<dyn KtObject>>>`).

### Android

- `kompoz_platform::android::jni` reads and makes Java strings as the UTF-16 they are (`Env::string`,
  `Env::new_string`: emoji and every other character outside the BMP intact, never JNI's modified UTF-8), string
  arrays (`Env::strings`, `Env::new_strings`) and calls static methods returning an int (`Env::call_static_int`).
  The file dialogs and `content://` files (KompozFiles) and the input method's text, private options and hint
  locales cross as strings and string arrays with them instead of UTF-8 byte arrays and NUL- or newline-joined lists.
- An app built for x86_64 (the emulator, Chromebooks; with nasm installed) or 32-bit Arm (armeabi-v7a) links: the AV1
  decoder's assembly referred to Rust tables a shared library exports, which the linker refused ("relocation
  R_X86_64_PC32" or "R_ARM_REL32 cannot be used against symbol 'kompoz_av1_sgr_x_by_x'; recompile with -fPIC");
  they are hidden from the library now, so `KOMPOZ_AV1_NO_ASM` isn't needed.

### Tools

- `cargo xtask dev` (desktop, web, Android) and `cargo xtask preview` take an app made with `cargo xtask new` outside
  KompozR's workspace: `--manifest-path <Cargo.toml>`, or its own folder's Cargo.toml where `cargo kompoz dev` runs.
  It is built and watched in its own workspace, its session's files kept in its own target directory, and `dev android`
  builds its own Android project (`new --android`'s `android/`), its id and activity its own.
- An app whose package name has a `-` (`my-app`) builds for Android: the Gradle build asked cargo for the package
  `my_app` (cargo has none) and an application id with a `-` (Android takes none); the package is asked by its name,
  the library and the id's suffix have a `_`.
- On Windows, `cargo xtask new` outside KompozR's workspace wrote its KompozR dependencies' paths with the verbatim
  prefix (`//?/D:/…`), which cargo refuses, and `package --manifest-path` gave cargo such a manifest path: both plain
  paths now.
- CI checks every generator's output: `wayland`, `material3-tokens`, `material3-strings`, `adaptive-strings`,
  `compose-ui-strings` and `material-icons` beside the others, on Compose's sources fetched at pinned versions and
  checksums (`.github/compose-sources.sha256`); `KOMPOZ_COMPOSE_SOURCES_REQUIRED=1` makes a generator whose sources
  aren't there fail its `--check` instead of skipping.
- On Windows the mpv player had no libmpv: `cargo xtask windows-dist` and `package windows` shipped none (Linux's
  AppImage and Flatpak ship it, its .deb, .rpm and AUR package need the system's). Where the program plays with
  libmpv (Linux's detection: its name in the program; the manifest's `mpv = true`/`false`, `--needs-mpv`/`--no-mpv`
  override) they now need `--mpv <libmpv-2.dll or the folder holding it>` (or `KOMPOZ_MPV_WINDOWS`: shinchiro's
  mpv-winbuild-cmake's `mpv-dev-x86_64-*.7z`), copied beside the program with its GPL-2.0-or-later notice
  (`licenses/mpv/libmpv.txt`, naming its source), else refuse saying where to get it; `--no-mpv` makes a package
  without it. CI's and the release's Windows packages pass `--no-mpv`.

### Documentation

- The known limits name Android 14's own dynamic scheme colors as not read (every version takes Android 12's
  mapping); the API docs that still pointed open Android work at a past stage say what is there now.

### Clipboard changes

- `ClipboardChangedEffect { … }` runs each time the clipboard changes, in this app or another. `Clipboard` gains
  `addPrimaryClipChangedListener` / `removePrimaryClipChangedListener` (Android's `OnPrimaryClipChangedListener`),
  `changeCount()` and `watchSupport()` (`InBackground`, `WhileFocused`, `Unsupported`). The platform follows the
  clipboard only while someone listens.
- Wayland follows it through ext-data-control-v1 or wlr-data-control where the compositor has one (in the
  background), else through `wl_data_device` while the app has the keyboard focus.
- X11 follows CLIPBOARD through XFixes. Windows uses `AddClipboardFormatListener` (`WM_CLIPBOARDUPDATE`), and macOS
  reads the pasteboard's change count twice a second.
- Android uses ClipboardManager's listener (Android 10 and later: only while the app is in the foreground). The web
  has no event: `Unsupported`. The headless platform has `set_clip_entry_from_another_app` for tests.

### A single instance

- `App::single_instance(true)` and `application(singleInstance = true)` / `single_window_application`'s
  `single_instance`: launched again while it runs, the new process hands its arguments, its directory and its
  activation token to the running one and ends.
- The running app brings its window to the front with the launch's token and opens a `scheme://` address among the
  arguments as a deep link. It then gives the launch to `SecondInstanceHandler { launch -> … }` (`SecondInstance`:
  `args`, `cwd`, `activationToken`; `LocalSecondInstances`).
- Linux uses the app's id on the session bus (`org.freedesktop.Application`'s `Activate`, `Open` and KompozR's
  `CommandLine`), else an abstract Unix socket. The token is Wayland's xdg-activation, or X11's startup id with its
  `_TIME`.
- Windows uses a named mutex and pipe of the session, with `AllowSetForegroundWindow` for the running app.
- macOS uses a Unix socket and a lock file. A reopen (`applicationShouldHandleReopen`) and opened URLs
  (`application:openURLs:`) always come as a later launch.
- On Android each new intent of the activity is a later launch.
- `AppConfig` has a new field, `single_instance`: code that builds an `AppConfig` literal adds it.

### Motion components

- `kompoz-motion` (in the facade's prelude; Kotlin's `dev.kompozr.motion`, the first of KompozR's own APIs under
  `dev.kompozr` rather than `plyg.kompozr`): animated components that are KompozR's own, not Compose's.
- Progress indicators, each determinate (`progress: () -> Float`) and indeterminate (Kotlin's overload without
  `progress`; Rust's `Indeterminate…`), in the theme's colors by default (`MotionIndicatorDefaults`):
  `StripedLinearProgressIndicator` (stripes running along the bar; a barber pole), `SegmentedLinearProgressIndicator`
  (`segments` pieces; a light going along them), `PulsingLinearProgressIndicator` (breathing, its head a swelling dot;
  growing from the middle), `GradientCircularProgressIndicator` (a sweep gradient ring; a turning comet) and
  `DotsProgressIndicator` (dots filling; a wave of rising dots). They tell accessibility their progress as Compose's.
- Slider thumbs for a slider's `thumb` slot (`MotionThumbDefaults`): `SunThumb` (a disc with rays: `rayCount`,
  `rayLength`, `rayWidth`, `rayGap`; `SunRayMotion.Static`, `Rotate`, `Pulse` or `RotateAndPulse`), `HaloThumb` (a
  halo rippling out) and `MorphThumb` (a Material shape turning slowly, morphing into `pressedShape` while held). Each
  grows while it is pressed or dragged (the sun's rays reach further), is drawn in the slider colors' thumb color and
  shows a hand pointer.
- Marks on a track without steps: `SliderDefaults.MarkedTrack(sliderState, marks)` and its range slider overload, with
  `SliderMarks.evenly(count)`, `SliderMarks.at(vararg fractions)` and `SliderMarks.values(values, valueRange)`. The
  value still moves freely; a mark in the thumb's gap is left out. Compose's `SliderDefaults.Track` is unchanged.
- Where the system's animations are off (a `MotionDurationScale` of 0, Android's animator duration scale 0), each of
  them stands still in its resting pose.
- The showcase's last group of components, "Hareket", has their three sections; the guide has them under "KompozR's
  own motion components".

### Showcase

- The components tab ends with a clipboard history section ("Pano"), which also shows the app's later launches. On
  the desktop the showcase runs as a single instance (a scripted run excepted).
- The picture-in-picture section shows a small player of the shared video (the bundled clip at 16:9, play / pause,
  its title and time), the one the window's picture-in-picture shows.

### Changed

- No opt-in annotations in the Kotlin syntax: an API experimental in Compose (`@ExperimentalMaterial3Api`,
  `@ExperimentalFoundationApi`, …) is used as any other, with no `@OptIn(…)`. The opt-in markers are gone from
  KompozR's packages (`plyg.kompozr.material3.ExperimentalMaterial3Api`, `ExperimentalKompozUiApi`, …); the crates'
  docs say which of their APIs Compose marks experimental. Code ported from Compose keeps compiling: an `@OptIn(…)`
  of any class (Compose's `ExperimentalComposeUiApi` too, as written), `@file:OptIn(…)`, a marker annotating a
  declaration and a marker's import are accepted and ignored.

### Fixed

- Android: an http(s) subtitle track (`SubtitleTrack(src = "https://…/x.vtt")`) shows: the media modules fetch their
  side files with KompozContent's HTTP client, as the desktops do with theirs (before, the file read as empty and no
  cue was drawn).
- A filled path's nearly upright side covers the pixels right of it wholly on every GPU: the path renderer's
  coverage of an edge across a pixel no longer divides the two nearly equal differences it made of the edge's ends
  (the pixel wholly right of the edge is covered, wholly left of it not, without them; an edge nearly upright across
  the pixel by its middle). A driver that rearranges that arithmetic (Vulkan lets it) made the ratio far from 1: on an
  Android phone (an Adreno 750) `Modifier.background(color, MaterialShapes.Sunny.toShape())` at 26 dp showed a darker
  row from the shape's middle to its first point.
- Android: a clip copied in another app while the app was in the background is told (`ClipboardChangedEffect`) as
  the app's window gets the focus back, as on the web and Wayland without data-control (Android 10 and later call the
  listener only for the focused app; the clip's time stamp tells it changed, without reading it).
- Android: a focused field's keyboard hidden before the app went no longer comes back with it: the showcase's and
  `cargo xtask new`'s manifests say `stateUnchanged|adjustResize` (with no state, Android shows a focused editor's
  keyboard whenever the app is brought forward), and a field's session told to an activity made again no longer asks
  for the keyboard (Android restores it as it was).
- Showcase: a storage volume's line leaves out what the platform doesn't say (Android has no file system type:
  "/storage/emulated/0 ·  · Mounted" before).
- Android: the app's id (`app_id()`: the secret store's default service, a later launch's first argument) is its
  package name, not the process's program, `app_process64`.
- Showcase (Android): picture-in-picture without a video shows a small card (the app's name, the screen it is on), not
  the whole app squeezed into the small window; the video's picture-in-picture says it has no actions of its own, so
  its play / pause button is the media session's (Android kept the window's earlier toggle, with a stale icon).
- A paused video's picture shows again in a surface made anew (the page's after picture-in-picture: black before,
  until it played): the video output keeps the decoder's frame showing now for it.
- `smooth_navigation_suite_type` no longer turns a bar into a rail and back as a long list scrolls (found on Windows,
  after picture-in-picture): a lazy layout asked for its content's needs answers with the widest of every item it has
  had (an item scrolled away still counts), not with the items in view. (Before picture-in-picture it didn't show:
  a `SmoothScaling` whose window grew since its needs were asked keeps them; picture-in-picture composed the app anew
  at the window's full size, whose needs follow its content.)
- A `SmoothScaling`'s least window width no longer asks for a line twice or more as long as the content's longest
  label (the showcase's components screen asked for 1213 dp, then 1042, once its layout and text sections had been
  shown — every item a lazy list has had counts now): a label kept whole is at most a readable line of characters
  (`max_line_length`, 75), not every text no wider than 75 of its "0" (a proportional font's letters are narrower
  than its "0": a 92-character paragraph passed for a label); and texts in a row's weighted shares wrap in them (the
  room is the row's, divided by the weights: two halves of 70 characters each asked for twice the longer line), a
  sole weighted child (a title between an icon and a switch) keeping its label whole. A scroller asked for its
  content's needs needs nothing along the axis it scrolls at most either (its max intrinsic size there, as at least
  before): a row that scrolls in a column as wide as its content (`width(IntrinsicSize.Max)`) asks for none of its
  items' width.
- Showcase: the app bar's title and the navigation's labels stay on one line, cut short in a very narrow window (as
  Compose's samples have them; KompozR, as Compose, wrapped them a glyph a line there, the title over the actions).
- Showcase: the uncontained carousel's items round their corners along their mask (`maskClip`, as Compose's sample
  has them): clipped as whole items, the item cut off at an end, masked narrower, showed the mask's straight edge
  through its corners, which looked squashed.
- Web: a progressing notification's updates (which Chrome on Windows was seen to stop showing at 10%): each is the
  notification shown again under its tag, silently (`renotify: false`), at most once a second by id and its last
  state always (web.js's `WebNotifications`, checked headlessly by `cargo xtask web notifications-check`, also `web
  test`'s first step);
  taking it away closes every notification the page made under its id (one closed before the browser had shown it
  never showed, and left the one it replaced in place). Before, each step was a new notification at once, every
  one of them closed only through the last made.
- A long job's last progress and text are shown as it ends, however quick its updates were (before, those within the
  quarter second after the last shown were dropped). On the web, where a job runs to its end in one turn of the
  page's, its notification now pops up once with where the work ended and is taken away four seconds later (before:
  silent, as an ongoing one, and closed in the same turn: never popped up, its last state never shown, its first
  left in Windows' notification center).
- Web: a hidden page's coroutines stood still (the browser runs no animation frames then, and the turns that came
  without one ran no timers), so a progressing notification stopped where the page was left — at 20% (10% before the
  updates were gathered a second), as seen on Windows; reproduced in headless Chrome with the showcase, its tab put
  behind another. A turn without a frame now runs what needs none (the tasks, the coroutines woken, the timers due:
  `run_stopped`, as a stopped phone app's), composed and laid out, not drawn, and the page is woken as the next timer
  is due by a worker's timer (a hidden page's own fire on whole seconds, after five minutes once a minute).
  `notifications-check` checks a hidden page's turns too, its fakes doing what Chrome was seen doing (a replaced
  notification told `close`; the page's timers slowed while hidden, a worker's not). The showcase's progressing
  notification keeps its 100% a moment before it goes (the web shows an update at most once a second).
- A long job as a coroutine: `NotificationManager::launch_foreground_job` (Kotlin's `launchForegroundJob(id,
  notification, cancelTitle, serviceType) { … }`, a suspending lambda on `ForegroundJobScope`): the same ongoing
  notification, Cancel button and Android foreground service, run on the UI thread's dispatcher, its waits `delay`s;
  cancelled, it stops at its next suspension. On the web, where a job's thread is the page's and `sleep` can't wait
  (a `startForegroundJob` there runs to its end in one turn, only its end shown), its progress now lands over time
  as on the desktops; the showcase's long job is one.
- `cargo xtask web build|serve --release`: the module has no functions' names (`strip = "symbols"`: the showcase's
  139 MB module loses its 36 MB `name` section; a stack trace says `wasm-function[…]` instead). `web serve` sends
  the modules gzipped to a browser that takes it (the showcase's a sixth of its size), compressed once as it starts.

### Notifications and long jobs

- `LocalNotificationManager` (Android's `NotificationManager`): `notify(id, Notification)` shows the app's own
  notification or updates the one shown under its id in place, `cancel(id)` / `cancelAll()` take them away,
  `createNotificationChannel`, `areNotificationsEnabled`, `requestPermission()` (suspends for the user's answer).
  `Notification` gains `actions` (`NotificationAction`), `progress` (`NotificationProgress`: determinate or
  indeterminate), `channelId` and `ongoing`. What the user presses (a button, or the notification itself) comes to
  `NotificationActionHandler` as a `NotificationActionEvent`, from any thread.
- `startForegroundJob(id, notification, cancelTitle, serviceType) { … }`: long work on a thread of its own with an
  ongoing progress notification (`setProgress`, `setIndeterminate`, `setMessage`, `setTitle`, throttled) and a
  Cancel button that cancels it (`isCancelled`, `sleep`); `ForegroundJob` gives its `state()` and `join()`. On
  Android it runs in KompozR's foreground service (`dataSync`, or `shortService`), cancelled where the system's time
  limit stops the service.
- Linux: `org.freedesktop.Notifications` over KompozR's own D-Bus (actions, the `value` hint where the server draws
  it, `replaces_id`, `CloseNotification`), the portal's `org.freedesktop.portal.Notification` inside Flatpak.
  Windows: WinRT toasts with the app's AppUserModelID (buttons, a bound progress bar updated through
  `NotificationData`, removal from the history). Android: channels, buttons through broadcasts back to Rust,
  progress, `POST_NOTIFICATIONS` asked on Android 13+, the foreground service declared in KompozR's manifest (the
  app's manifest declares the permissions). macOS: UNUserNotificationCenter (authorization, buttons through
  categories, update and removal by identifier). The web: the Notification API (no buttons, no progress bar).
- The showcase's new last group, "Bildirimler", shows a notification with two buttons, a progress updated in place
  and removed, and a long job with its Cancel; the guide's platform services chapter and docs/limits.md describe it.

### Picture-in-picture on desktops and the web

- Android's picture-in-picture API (`enterPictureInPictureMode`, `setPictureInPictureParams` with aspect ratio,
  auto-enter and `RemoteAction`s, `rememberIsInPipMode`, `isInPictureInPictureMode`,
  `maxNumPictureInPictureActions`, the lifecycle `STARTED` in it and `ON_STOP` as it is closed, `framesPaused`,
  `lifecycleState`) now puts a desktop's or the web's window in picture-in-picture: a small window above the others,
  out of the taskbar, at the aspect ratio, in the screen's bottom right corner; KompozR's controls over it (close,
  back to the app, the first three actions), moved by a drag, resized from its edges at its aspect ratio; entered by
  itself as the window is minimized when auto-enter is on.
- Without actions of the app's own, the picture-in-picture window's controls are its media session's, as Android's
  system shows them from the app's `MediaSession`: play or pause as the session plays, previous and next where it has
  them, each sending the session its command (Windows, macOS, Linux and the web's Document Picture-in-Picture, whose
  window KompozR draws in alike). The session is the latest open `MediaSessionBinding`'s (a `MediaSessionEffect`
  composed), `activeMediaSession()` in `kompoz-media-session`; the app's actions, given, win over it. `Strings`
  gains `play`, `pause`, `next` and `previous` (English and Turkish).
- A video player made outside a composition (a ViewModel's `createVideoPlayerState()`) is told its activity by the
  `VideoPlayerSurface` showing it (`VideoPlayerState.setActivity`), so its picture-in-picture is the window's where
  the video has none of its own (`isPipSupported` was false for it on Windows and Linux).
- Windows: a frameless `WS_EX_TOPMOST` tool window, its aspect kept by `WM_SIZING`. macOS: a borderless floating
  window on every Space. X11: `_NET_WM_STATE_ABOVE`, on every desktop, skip taskbar and pager, aspect size hints. Wayland: an
  overlay layer surface where wlr-layer-shell exists (KDE Plasma, Sway, Hyprland), else a small frameless toplevel.
  The web: Document Picture-in-Picture (Chromium), auto-entered by the media session's `enterpictureinpicture`.
- The video player's own picture-in-picture (Nucleus's `isPipSupported`, `isPipEnabled`, `isPipActive`, `enterPip`):
  AVKit's `AVPictureInPictureController` on macOS, the `<video>`'s in Chromium and Safari, the activity's elsewhere;
  `MediaPlaybackState.pictureInPictureSupported`, `isInPictureInPicture`, `setPictureInPicture` below it.
- The showcase's components screen ends with a picture-in-picture section; its video section's button shows wherever
  the platform has picture-in-picture.

### Desktop

- Wayland: a minimized window keeps composing (its effects and lifecycle run, frames paused) although the
  compositor stops its frame callbacks.
- `Tray(actionOnSingleClick = true)`: the action on a single click in Windows' notification area (a double click by
  default, as Compose Desktop's); Linux's StatusNotifierItem and macOS's status item act on a single click already.
- `KOMPOZ_SCRIPT`'s `window minimize`.

### Kotlin

- A method returning `Pin<Box<dyn Future<…>>>` is a suspend function (`VideoPlayerState.enterPip()`).
- A lowercase nested object the index names (`Manifest.permission.CAMERA`) is read as its type, and a text constant
  (`&'static str`) is a `String` where one goes.

### Run-time permissions, all files access and storage volumes

- `LocalPermissions` (`Permissions`): `status(permission)` (`PermissionStatus`: `Granted`, `NotDetermined`,
  `Denied` — the rationale is due —, `DeniedPermanently`, `Unavailable`), `request(permissions)` and
  `requestPermission(permission)` (suspend for the user's answers), `openAppSettings()` /
  `openAppSettingsAndWait()`, any of Android's manifest permissions by name (`Manifest.permission.*` for the usual
  ones). Accompanist's `rememberPermissionState(permission) { granted -> }` and
  `rememberMultiplePermissionsState(permissions) { result -> }` (`status`, `launchPermissionRequest()`,
  `allPermissionsGranted`, `revokedPermissions`, `shouldShowRationale`, `launchMultiplePermissionRequest()`), read
  again as the app comes back to the foreground. Android: `KompozPermissions` (one transparent activity of KompozR's
  for any number of permissions; a no for good told apart from one never asked); the camera's and the notifications'
  permissions go through it (their own activities are gone). Desktops: what the platform really asks (the camera, the
  notifications), the rest granted.
- All files access: `isExternalStorageManager()` and `requestAllFilesAccess()` (suspends until the user is back from
  Android 11's `ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION` page; Android 10 asks the storage permissions; macOS's
  Full Disk Access pane, read again as the app is resumed; Linux and Windows: the user's own rights).
- `LocalStorageManager` (`StorageManager`: `storageVolumes`, `primaryStorageVolume`, `storageVolumeOf(path)`),
  `rememberStorageVolumes()` and `StorageVolumeChangeHandler { change -> }`: each `StorageVolume`'s id, UUID,
  description, directory, primary / removable / emulated, state, kind (internal, SD card, USB, network, optical),
  file system and sizes. Android: StorageManager's volumes, `StorageVolumeCallback` on 11+ (the media broadcasts
  before it). Linux: the mounts a file manager shows (GIO's rules: the root, what is mounted under `/media`,
  `/run/media`, `/mnt` and the home folder, removable media and network shares, not the system's own mount points;
  labels from `/dev/disk/by-label`, the bus from sysfs), `/proc/self/mountinfo` watched by `poll`. Windows: the logical drives
  (label, serial, file system, read-only, USB or SD bus), told again by `WM_DEVICECHANGE`. macOS: NSFileManager's
  mounted volumes, NSWorkspace's mount, unmount and rename notifications.
- The showcase's new last group, "İzinler ve depolama": four permissions asked alone or together, the app's settings,
  all files access, and the volumes with their sizes and changes (its manifest declares the permissions and
  `MANAGE_EXTERNAL_STORAGE`, which Google Play allows only to some kinds of app: see the guide).

### Android: running without an activity, and the activity made again

- `KompozRuntime.ensureStarted(context)`: KompozR's native side for the process — the app's library, its assets,
  cache and files, the media engines' context, a queue on the main looper — started by an activity, by
  `KompozApplication`, by a `KompozService` or by the notifications' receiver and service, with no activity needed.
  `android_app!(app, Content, process = f)` runs `f` once as it starts; `run_on_main_thread`, `spawn_on_main_thread`
  (kompoz-platform's `android::runtime`) run Rust work on the main thread, an activity there or not.
- `KompozService`: a service of the app's whose life is a Rust `BackgroundService` registered under its class's name
  (`register_service`): made, its commands (action, data, plain extras, start id), a foreground service's timeout,
  destroyed; `ServiceHandle::stop_self`.
- `set_background_notification_action_handler`: a notification's button pressed while no `NotificationActionHandler`
  is composed (the app's UI closed, its process started for the button) is handled without opening the app.
- An activity destroyed while the process lives (a configuration change the manifest doesn't take, "Don't keep
  activities", the system reclaiming it) no longer ends the app: the next activity gets the same composition with all
  its state (remembered values, view models, coroutines, the back stack, text fields), the input method's session told
  again.

### Popups' window focus

- Following Android, each popup and dialog has its own `LocalWindowInfo`: `isWindowFocused` is true in the topmost
  focusable popup or dialog only (the content under a dialog isn't focused, nor a non-focusable popup), as each is an
  Android window of its own; the desktops' popups stay layers of their window, which their content reads.

### mpv in the window

- `kompoz::mpv` (`kompoz-mpv`): mpv as an alternative to KompozR's own media engine. libmpv is loaded at run time
  (never linked: an app builds and runs without it, and says so), `KOMPOZ_MPV_LIBRARY` naming another file and
  `KOMPOZ_NO_MPV=1` loading none.
- `rememberMpvPlayerState(options)` / `createMpvPlayerState(options)` and `MpvPlayer(state, modifier, contentScale,
  surfaceType)`, in both syntaxes. The state follows mpv's properties as states (`timePos`, `duration`, `progress`,
  `isPaused`, `isPlaying`, `eofReached`, `isIdle`, `isBuffering`, `isSeekable`, `volume`, `isMuted`, `speed`,
  `videoWidth`, `videoHeight`, `mediaTitle`, `path`) and any other one by `property(name)`; its controls are `load`,
  `append`, `play`, `pause`, `togglePause`, `stop`, `seekTo`, `seekBy`, `seekToPercent`, `next`, `previous`; mpv's own
  API is there for the rest: `command`, `setProperty`, `getProperty`, `commandAsync`, `events` (mpv's events as a
  flow), `MpvNode` values, and the instance itself (`Mpv`: options, properties, commands, log messages, hooks).
- `MpvSurfaceType.Texture` (the default): mpv's render API draws each frame at its shown size into a picture KompozR
  draws as content — on Linux with OpenGL into dmabufs KompozR's Vulkan renderer imports (no copy), else read back;
  on Windows and macOS with mpv's software renderer. `MpvSurfaceType.NativeLayer`: on X11 mpv's own window in the
  window's native layer (`wid`), on Wayland a subsurface mpv's render API draws into through EGL.
- Android and the web have no mpv: the state says why (`mpvUnavailableReason()`).
- The showcase has an mpv section, the last of its components screen; the guide's platform-services chapter has
  "mpv in the window".

### Scrolling with a mouse

- KompozR's own `DesktopScrollType` (`Wheel`, `Swipe`, `WheelAndSwipe`) says how a mouse scrolls something: by the
  wheel, by a press-and-drag of the primary button with its fling, or both. `LocalDesktopScrollConfig` provides a
  `DesktopScrollConfig(horizontal, vertical)` for the app or a part of it; `Modifier.desktopScrollType(type,
  orientation = null)` sets it for one component and what is inside it (the nearest one wins over the local). By
  default horizontal scrollables (`LazyRow`, `horizontalScroll`, `HorizontalPager`, the carousels, horizontal lazy
  grids) take both and vertical ones the wheel only, as Compose for desktop. Fingers, pens, a trackpad's pans and the
  keys scroll as before. Rust: `desktop_scroll_type`, `DesktopScrollModifiers`.
- A mouse's drag starts past the touch slop: a click without a move still clicks an item inside, a drag cancels it;
  a text's selection, a text field and a drag-and-drop source inside keep their own mouse drags.
- A horizontal scrollable taking the wheel scrolls by a vertical turn where nothing under the pointer scrolls
  vertically (a dialog, a screen that fits), the content moving as the reading direction goes; inside a vertical page
  that scrolls, and over a pager's page that scrolls, the page keeps the wheel. Shift and the wheel scroll sideways on Windows and Linux (macOS and the browsers turn it
  themselves). `Scrollable2D` is unchanged.
- `NestedScrollInput` with `currentNestedScrollInput()` (KompozR's own) tells a nested scroll connection whether a
  `UserInput` scroll is a mouse wheel's, a trackpad's or another's.
- Fixed: Material's pull to refresh is pulled by a mouse's drag (the list inside it takes a mouse's drags), never by
  the wheel; before, a wheel's turn past the list's start showed its indicator and left it there (the user's Windows
  test). Touch and trackpads pull as before.
- The showcase's new last group, "Fareyle kaydırma", chooses the type for a row and a pager, lets a vertical list
  take a mouse's drag by the local, and opens a dialog where the wheel scrolls rows; the guide's layout chapter
  describes it.
- Fixed (the user's Windows test, the showcase in a narrow window): a mouse's drag on a row inside a modal drawer's
  content opened the drawer: the row waits for the touch slop, the drawer for a mouse's (a 36th of a pixel). A
  draggable around a scrollable a mouse drags (a drawer, a sheet, a swipe to dismiss, a pager) now waits while the
  scrollable waits for its slop and can scroll that way (`DraggableGestureConnection.descendantAwaitsSlop`); at the
  row's start, dragged towards it, the drawer still opens. Touch is as Compose's.
- Fixed: a page under an app bar that scrolls away (`enterAlwaysScrollBehavior`) got stuck once scrolled down by the
  wheel where it fitted without the bar: it could scroll neither way, so no turn reached the bar. A turn no
  scrollable can take now goes to the nested scroll chain.
- Fixed: a vertical turn went to a horizontal scrollable (a `HorizontalPager`) over a vertical one inside it that
  could scroll (the pager turned its page at a page's end), and a horizontal scrollable scrolling by a vertical turn
  kept the next turns from a vertical one that came under the pointer.

### Desktop services from content

- Folders watched: `FolderWatchEffect(path, recursive, debounceMs, onError) { events -> … }` and `FolderWatcher`
  (Rust: `FolderWatchEffect`, `FolderWatcher::start`) tell what is created, removed, modified and renamed in a folder
  (`FolderEvent.Created`, `Removed`, `Modified`, `Renamed(from, to)`, `Overflowed`), a burst at once after a quiet
  moment with a file's events joined: KompozR's own inotify watcher on Linux and Android (new subfolders of a
  recursive watch followed, a rename's halves paired), `ReadDirectoryChangesW` on Windows, FSEvents with file events
  on macOS; the web has none (`FolderWatchError.Unsupported`).
- The user's folders: `userDirectory(UserDirectory.Pictures)` (Rust: `user_directory`) — Linux's `user-dirs.dirs`
  read by KompozR (names in the user's language; `$HOME` alone means none), Windows' Known Folders, macOS's
  `NSFileManager` folders, Android's shared public folders.
- `showInFolder(paths)` shows files selected in the file manager: Linux's `org.freedesktop.FileManager1.ShowItems`
  over KompozR's own D-Bus (else the parent folder opened), Explorer's `SHOpenFolderAndSelectItems` (a window per
  folder), Finder. `openUriForResult(uri)` opens a link or a file and says whether it opened: `xdg-open`'s answer,
  `ShellExecuteExW`'s error, `NSWorkspace`, an Android intent (a local file as a `content://` URI of KompozR's new
  `KompozFileProvider`, granted to the app that opens it), `window.open` (a blocked pop-up told). Both suspend and give
  a `Result` with a `ShellError` (`NotFound`, `NoHandler`, `Unsupported`, `Failed`).
- Full screen from content: `LocalWindowFullscreen.current` (`isFullscreen`, `toggle()`, back to the placement before)
  and `FullscreenEffect()` (full screen while composed), on every desktop's windows, the web (the Fullscreen API) and
  Android (the system bars hidden, immersive). The main window's full screen follows the user's own too.
- The facade's prelude has them; the showcase's new last group, "Masaüstü hizmetleri", tries each; the guide's
  platform-services chapter has "Folders watched, the user's folders, files shown, full screen".

### Linux packages

- `cargo xtask package linux` makes a .deb (dpkg-deb), an .rpm (rpmbuild) and an AUR package (`<package>-bin`: its
  PKGBUILD and .SRCINFO beside the .tar.gz, built by makepkg on Arch) besides the .tar.gz, AppImage and Flatpak, each
  where its tool is (`--deb`, `--rpm`, `--aur` require it; `--no-deb`, `--no-rpm`, `--no-aur` leave it out), checked
  with `--check` by unpacking it and running the program. They install under /usr and name what the app needs of
  the system (the Vulkan loader, the display's libraries, libmpv for an app that plays with it; libcurl, a Vulkan
  driver and polkit recommended), the glibc version from the program's own symbols; their description starts with the
  app's name.
- The desktop entry says what the app opens: `mime_types` in `[package.metadata.kompoz]` (its `MimeType`), and
  `opens = "files" | "uris"` the Exec field code (`%F`, `%U`: several files at once from "Open with"); an Exec path
  with spaces is quoted.
- An app that plays with libmpv (found in its program, or `mpv = true`) ships it in its AppImage and Flatpak with the
  libraries it needs that a desktop doesn't have (`lib/<package>/mpv/`, each after those it needs); kompoz-mpv loads
  an app's own libmpv beside its program first, those libraries before it, so the system's are not mixed in.
- CI's Linux package job builds the .deb and the .rpm too.

### Headless tests

- kompoz-test's mouse scope presses modifier keys (`key_down`, `key_up`, `with_key_down`, `with_keys_down`): a
  Ctrl+click, a Shift+wheel; a key let go is no longer in its own event's modifiers. A script's mouse commands take
  modifiers first (`click ctrl 70 70`, `wheel shift …`, `mdrag meta …`), and its keys name `=`, `+`, `-`, the other
  punctuation keys and `meta+` (`key ctrl+=`).
- Media play headless: where no platform engine plays one (a test's rule, `KOMPOZ_HEADLESS=1`), a video or a sound
  plays on the UI dispatcher's clock (`kompoz_media_engine::clocked::ClockedEngine`): length, picture size and tracks
  from KompozR's header reader, the position moving with the test's clock (pauses, seeks, rates and the end as a
  player has them), KompozR's own decoded frames where it decodes the codec, else a dark frame of the picture's
  shape; `ClockedEngine::with_media` describes a URL no file is behind.

### What a media is

- `probeMedia` reads AVI (OpenDML's extended frame count too), MPEG program streams (their first and last time
  stamps), FLV (`onMetaData`, else its last tag) and ASF/WMV itself, and local Ogg, FLAC, MP3, WAV and IVF files
  through KompozR's own demuxer, rather than asking the platform: a gallery has their lengths on every platform.

## [0.2.0] - 2026-12-14

### Video player

- `kompoz-media-engine` and `kompoz-media-player`, Nucleus's media-engine and media-player (ComposeMediaPlayer's
  successor) with their API: `rememberVideoPlayerState`, `VideoPlayerSurface` (an overlay of the app's, content
  scales, fullscreen), `createMediaPlaybackState(audioOnly)`, `MediaPlaybackState` with Nucleus's contract (the state
  a call sets shows at once, a storm of calls costs a few engine calls, a seek's position is the one asked for, a
  paused position is the frame on screen, errors in four kinds, a replaced source's events dropped).
- Playlists: `MediaItem` (with HTTP headers), `setPlaylist`, `next`/`previous`/`skipTo`, `repeatMode`, `shuffle`,
  `onItemChanged`, `currentIndex`, `hasNext`, the next item opened ahead of the end and swapped in.
- `openUri(uri, headers)`, `openFile` (FileKit's files), `openAsset`; tracks (`MediaTrack`, `selectTrack`,
  `clearTrackSelection`), the media's own subtitles (`cues`) and SRT / WebVTT files (`SubtitleTrack`, `SrtParser`,
  `WebVttParser`, `ComposeSubtitleLayer`) drawn over the picture; `seekMode`, `seekToMillis`, live windows
  (`isLive`, `seekableStartMs`/`EndMs`), `stats`, `preservesPitch`, `onError`, `metadata`, `loadVideoThumbnail`,
  `PreviewableVideoPlayerState`.
- Linux's engine: GStreamer's `playbin3` through our own FFI, loaded at run time; frames drawn as ordinary content,
  audio and subtitle tracks, native loops, HTTP headers, thumbnails.
- The web's engine: an HTML `<video>` per session, its frames copied into the WebGPU content on the GPU
  (`copyExternalImageToTexture`; through a 2D canvas in Firefox), the app's files through blob URLs (`Res.getUri` on
  the web is one), CORS for other origins, headers through a fetch, text tracks and their cues, timed metadata, key-
  frame seeks where the browser has `fastSeek`, seekable ranges, `preservesPitch`, `getVideoPlaybackQuality`'s
  stats, errors by `MediaError` code, thumbnails, side files (subtitles) fetched by the page. `cargo xtask web
  media-check [--firefox]` checks it in headless Chrome and Firefox on the showcase's clips (CI's web-gpu job).
- Windows' engine: Media Foundation's media engine in frame-server mode (frames through a Direct3D 11 texture read
  back), Nucleus's seek handling (one seek in flight, the newest queued, a paused seek's missing frame sought again),
  exact seeks and key-frame seeks to the key frame found in the source (Media Foundation's approximate mode lands
  where it was asked), audio streams and the media's own subtitles as tracks (read from the container by KompozR:
  Matroska's SubRip, SSA and WebVTT, MP4's timed text and WebVTT — Media Foundation's sources list none; the audio
  tracks' names and the file's default one from it too), native loops, the rate kept across `Play()`, live windows,
  stats, a turned picture shown upright, errors in their kinds, HTTP headers through a loopback proxy, thumbnails from
  a source reader.
- macOS's engine: AVFoundation's `AVQueuePlayer` (a playlist's next item queued in it: gapless), frames from
  AVPlayerItemVideoOutput turned as the track says, key-frame seeks from the video track's sample cursors, media
  selection groups (audio, subtitles with their cues from AVPlayerItemLegibleOutput; AVFoundation's made-up
  forced-only options left out), HLS variants capped, the pitch kept or not (spectral or varispeed), timed ID3
  metadata, live windows, stats, errors in their kinds, HTTP headers with AVFoundation's own requests, thumbnails from
  AVAssetImageGenerator. AVFoundation changes its players' states on the main thread: the headless platform's loop
  runs the main run loop while it waits (`kompoz_platform::macos::run_main_loop`, what a program of its own runs too).
- Audio effects on every engine (`loudnessGainDb`, `equalizer` with `EqualizerBand`s, `outputLevelDb`): Nucleus's
  processing (peaking filters, a gain, the RMS level) as KompozR's own `kompoz_media_engine::audio`, run in
  GStreamer's audio filter, a Media Foundation transform, an AVFoundation audio tap and an ExoPlayer audio processor
  (the same sound and the same level everywhere); a WebAudio graph on the web. `skipSilence` on every engine:
  ExoPlayer's own on Android; elsewhere the decoded audio is watched ahead of what is heard and the player jumps over
  silences of 450 ms and more (where nothing is seen ahead — the web, AVFoundation's tap — they play 4× faster). Checked on GStreamer locally,
  Media Foundation and AVFoundation on CI, the API 34 emulator and headless Chrome and Firefox.
- Android's engine: Media3's ExoPlayer (1.11) through JNI, from the new `:kompoz-media` Gradle module (the showcase's
  and `cargo xtask new --android`'s projects include it): one player per source, the playlist's next item queued in
  the same player (gapless), native loops, HTTP headers on every request (a refusal not retried), audio, video and
  subtitle tracks through ExoPlayer's overrides with their cues, exact and key-frame seeks, live windows, the speed
  with or without the pitch, skipped silence, statistics, timed metadata, errors in four kinds, audio focus (ducking
  others too), the disk cache (`CacheConfig`), `openAsset` from the APK's assets and thumbnails
  (MediaMetadataRetriever). Frames are drawn by GLES into RGBA on a thread of the player's own. `cargo xtask android
  media-check` plays the showcase's clips on a device or an emulator (CI's emulator job runs it).
- `Res.getUri` on Android writes a bundled file out into the app's cache (it tried the shell's `/data/local/tmp`).
- Pictures at the shape they are shown: a frame says how wide its pixels are (`VideoFrame::pixel_aspect_ratio`,
  `display_width`; GStreamer's caps, a macOS pixel buffer's attachment), and `VideoPlayerSurface` scales it at that
  shape with every `ContentScale`, as Compose's `Image` places a picture (an anamorphic video was drawn as stored,
  4:3 for 16:9, on Linux and macOS); the size a player reports (`aspectRatio`, `videoWidth`, a variant's track) and
  thumbnails are the shown ones on every platform. Fullscreen shows the frame the page showed (a paused video's
  fullscreen was empty until a new frame came). Checked for each `ContentScale`, an upright phone's fullscreen
  included, by the surface's tests and on the GPU (`video_surface`), and by every engine's test of an anamorphic
  clip and of a stream with variants of three shapes (`tests/media/streams/make-aspect.sh`).
- `VideoSurfaceType::NativeLayer` honours `ContentScale` as the drawn frames do (every engine fitted the video into
  its layer: `FillBounds` was letterboxed, `Crop` showed as `Fit`): the layer is as big as the picture, centred, cut by
  the surface where it goes past, the hole only where the picture is, and every engine stretches the video to its
  layer (Media Foundation's frames and KompozR's own on Windows, AVPlayerLayer's gravity, the `<video>`'s
  `object-fit`, GStreamer's sinks, Android's SurfaceView). A Wayland subsurface isn't cut by its window: it is the
  part that shows, and a videocrop in front of waylandsink cuts the rest away (a crop meta shown through the sink's
  viewport, no copy) — which also fixes a native video scrolled partly out of view, which was squeezed into the part
  that showed. On Windows Media Foundation's `TransferVideoFrame` keeps the video's shape (it letterboxed
  `FillBounds` into its layer): its frames go into buffers of the video's shape, scaled to the layer by
  DirectComposition (one to one where the shapes agree), KompozR's own drawn stretched. Checked for each
  `ContentScale` by the surface's tests; the showcase's native check lays its `FillBounds` (4:3) and `Crop`
  surfaces out in the window, logs where they and their pictures are, and `scripts/check-native-layer.py --layout`
  checks the screen's pixels against that (each bar where the picture puts it: a letterboxed picture fails).
- A video stored turned (a phone's portrait clip: an MP4's display matrix, GStreamer's `image-orientation` tag) shows
  upright in a `NativeLayer` surface on Linux and Windows too (GStreamer's sinks and Media Foundation's frames showed
  it on its side): waylandsink turns it itself from GStreamer 1.24 (the buffer's transform, no copy), the part that
  shows cut from the stored picture before it turns; a videoflip in front of the X sinks and of older waylandsinks;
  Windows draws Media Foundation's stored frames turned with its renderer. The Linux engine now reports a native
  layer's video size from its sink (the app sink, out of the pipeline then, gave none) and as it changes.
- Wayland's `NativeLayer`: `FillBounds` really stretches (waylandsink took `force-aspect-ratio` only into a window it
  already had, and the layer's is made as the first frame comes: it kept the picture's shape), and a video a software
  decoder decodes plays (its frames in memory, in a YCbCr format waylandsink can't take, failed to negotiate on the
  dmabuf path: a videoconvert in front converts them, and passes a hardware decoder's dmabufs through untouched). A
  turned picture is turned as its tags say from its first frame on, a looping one's after each wrap too. Those
  frames in memory are no longer sheared where `/dev/udmabuf` is there and the compositor takes them as shared
  memory (KWin on NVIDIA): waylandsink 1.28 handed out buffers with padded rows and showed them with unpadded ones;
  videoconvert now writes into buffers of its own and waylandsink copies them (a hardware decoder's dmabufs keep the
  sink's allocation).
- Every platform's native layer is pixel-checked against the native check's layout
  (`scripts/check-native-layer.py --layout`): on Weston (Wayland) and Xvfb (X11) in CI's Linux job, macOS's
  screen, Chrome's composited page (`scripts/web-native-check.py` keeps the page's console for it), as on Windows.
- The variant marked selected while an engine adapts is the one on screen, two variants of one size told apart (it
  was matched by size: both were marked): by the bitrate its stream's tags give on Linux, AVFoundation's access log
  on macOS, the video stream's current type (stored size, pixels' shape, bitrate) on Windows.
- Linux: a chosen variant of a stream whose next one is at most twice its bitrate is the one played (the demuxer's
  connection speed, which replaces its bitrate range, was set to twice the chosen bitrate).
- Kotlin's syntax: `plyg.kompozr.media.engine`, `plyg.kompozr.media.player`; Nucleus's `dev.nucleusframework`
  imports name them. The showcase has a video section.
- Android's own engine (stage 17 V8): `AndroidEngine` (`Auto`, `ExoPlayer`, `MediaCodec`;
  `createMediaPlaybackState(androidEngine)`, `setDefaultAndroidEngine`) — KompozR's MediaCodec engine on the NDK's
  MediaExtractor, MediaCodec and AAudio, for apps without Google or AndroidX libraries (`Auto` picks it when the app
  leaves `:kompoz-media` out): files, `fd:`, `content://`, assets and http(s) with headers; hardware buffers on the
  GPU, the native layer, tracks and container subtitles, speed with the pitch kept (`TimeStretch`, WSOLA), loops,
  exact and key-frame seeks, audio focus, thumbnails. CI runs the media check on both engines. A video whose size isn't
  a multiple of 16 is shown at its shape (its hardware buffer's own size is read), and the stretched sound stays on
  time at every speed.
- Colour beyond the stream's tags: `ColorTransform` (camera log footage — S-Log3, V-Log, Canon Log 3, LogC3, Apple
  Log, F-Log — shown as log, made viewable to SDR or HDR; `.cube` LUTs, `Lut3d`), applied by the renderer's LUT
  stage; HDR10+ scene peaks in the tone mapping; Dolby Vision played by its decoder or its compatible base layer
  (profile 5 refused without one). ASS/SSA subtitle files (`AssParser`).
- Advanced colour on every engine (stage 17 V9): what the container says (`video::container`: a camera's log in
  MP4/MOV and Matroska metadata, Dolby Vision's record, HDR10+ read from the file's samples at each frame's time) is
  read the same way by ExoPlayer, GStreamer, Media Foundation, AVFoundation and the web; Dolby Vision decided by
  `DolbyVisionConfig::decide` everywhere (the platform's decoder — Windows with Dolby's extension, AVFoundation, the
  browser's — else the base layer, profile 5 refused); Apple Log from AVFoundation's tags; the web's SDR video takes
  `ColorTransform`s (the LUT pass after the browser's copy).
- `probeMedia(uri, headers)` (stage 17 P1): what a media is without playing it, on every platform — duration, container,
  the video's size as shown, rotation, frame rate, codec (MIME type and RFC 6381 string), bitrate, bit depth, dynamic
  range (SDR, HLG, HDR10, HDR10+, Dolby Vision with its profile), colours and a camera's log, the audio and subtitle
  tracks. One reader of KompozR's own for MP4/QuickTime, Matroska/WebM and MPEG-TS (188- and 192-byte packets) headers
  (files, `content://`, `fd:`, assets, http(s) by ranges); other media from Android's MediaExtractor or a silent session
  of the platform's engine.
- `MediaTrack.sampleMimeType` (Rust `sample_mime_type`): each track's codec in Media3's names (`video/hevc`,
  `video/av01`, `audio/ac3`, `audio/eac3`, `audio/vnd.dts`, `audio/vnd.dts.hd`, …), filled by both Android engines,
  GStreamer, Media Foundation, AVFoundation and adaptive streams on every platform; `probeMedia` gives it for what a
  paused session probes too. `kompoz_media_engine::codec_mime` names codecs from each platform's terms.
- `MediaTrack.playable`: a sound track no decoder on the device plays is listed with `playable` false (both Android
  engines, GStreamer, Media Foundation and AVFoundation); selecting it does nothing. A media whose only sound has no
  decoder and that shows no picture (a DTS-only file on most phones) fails alike with `VideoPlayerError.CodecError`
  ("format not supported: …" naming the formats) in both Android engines and GStreamer; a film with such a sound plays
  silent.
- Android's MediaCodec engine plays the sound tracks MediaExtractor leaves out: AC-3, E-AC-3 and DTS in Matroska, DTS
  and further sound tracks in MPEG-TS, read from the file by KompozR itself; DTS in MP4 is no longer taken for AAC. Its
  surround sound keeps its centre on stereo devices (a channel mask from API 32, a mix to stereo before). ExoPlayer
  plays MPEG-TS DTS of stream type 0x82 (as ffmpeg writes it) where the device has a decoder.
- Subtitles a media shows by default (Matroska's default or forced flag) show in the MediaCodec engine too, as in
  ExoPlayer's; ExoPlayer's engine reports a subtitle track's own MIME type, not `application/x-media3-cues`.

### Video and sound decoders

- `kompoz-av1`: KompozR's AV1 software decoder, ported from rav1d (commit 2e7216c2, itself a Rust port of dav1d) and
  kept in KompozR: no C API, a Rust API (`Av1Decoder::new(Av1DecoderSettings)` with threads, film grain, operating point
  and all layers; `send_data(&[u8], pts)`, `get_picture() -> Result<Option<Frame>>`, `drain`, `flush`;
  `parse_sequence_header`). Its frames have the shape of the other decoders' (`data`, `planes` with each plane's offset,
  stride and size, `visible`, `bit_depth`, `subsampling`, `color` with the H.273 codes and chroma siting, `keyframe`,
  `repeated`): planar YCbCr in the decoder's pooled buffer (8/10/12 bits, 4:2:0, 4:2:2, 4:4:4, monochrome), `Send`
  and `Sync`, for the renderer's planes path without a CPU conversion, with HDR10's mastering display and content
  light levels and ITU-T T.35 (HDR10+) metadata passed through. Stable Rust everywhere; dav1d's assembly on x86-64
  (nasm) and Arm (the C compiler; it links into Android apps' shared libraries), the Rust code where there is no
  assembler and on wasm32. Bit-exact with dav1d on its 792 test streams and on libaom, SVT-AV1 and rav1e streams.
  `docs/reference/en/av1-decoder.md` says what is known of AV1's patents.
- `kompoz-vpx`: KompozR's own VP8 and VP9 decoders in Rust, written from RFC 6386 and the VP9 bitstream specification
  (no libvpx code): VP8 complete; VP9 profiles 0-3 (8/10/12-bit; 4:2:0, 4:2:2, 4:4:0, 4:4:4, sRGB), every intra and
  inter mode, compound and scaled-reference prediction, segmentation, loop filter, lossless, tiles, superframes,
  show_existing_frame, intra-only frames, size and format changes. Frames are planar Y'CbCr in one shared, pooled buffer
  (8-bit, or 16-bit samples for 10/12-bit), with no CPU colour conversion. Safe code (one run-time AVX2 choice aside),
  bit-exact with libvpx on every frame of its test streams at every thread count; 1080p VP9 and VP8 decode faster than
  real time on one core. Docs: [software video decoders](docs/reference/en/software-video-decoders.md), with the licence
  and patent facts.
- `kompoz-vpx` on threads: the loop filters run as a wavefront of rows beside the decoding and work a whole superblock
  (macroblock) edge at once, lane-wise as libvpx's SIMD filters (AVX2 on x86-64, NEON, simd128); VP9 tile columns and,
  with more threads than tile columns, superblock rows are decoded on several threads at once; VP8 decodes macroblock
  rows on threads when the stream has several token partitions (`Vp8Decoder::with_threads`). VP9 frame-parallel decoding
  overlaps frames as libvpx's frame workers do, each prediction waiting for the reference rows it reads; it is
  `Vp9Decoder::new`'s and `Vp9Decoder::with_threads_auto`'s way from two threads (2–4× as fast as plain threads on an
  8-core phone, as fast or faster on a desktop), `with_threads` keeps plain decoding and `with_frame_parallel` asks for
  it. `decode_tagged`/`flush_tagged` pair frames with their packets (a frame-parallel decoder gives a frame a packet or
  two late), `is_frame_parallel` says whether a decoder holds frames back. A decoder keeps its threads from frame to
  frame, so Android's scheduler keeps them on the fast cores.
- `kompoz-theora`: KompozR's own Theora decoder in safe Rust, written from the Theora I specification (no libtheora):
  the three headers, key and inter frames, 4:2:0, 4:2:2 and 4:4:4, the loop filter, any frame size and picture region,
  aspect ratio and colour space; frames as planar Y'CbCr in one pooled buffer for the video renderer's planes path; a
  minimal Ogg reader (CRC-checked pages, packets across pages, resync). Bit-exact with libtheora's own decoder; 1080p
  decodes faster than real time on one core.
- KompozR decodes sound itself: Opus (`kompoz-opus`: SILK, CELT, hybrid, every bandwidth, stereo, multistream families
  0, 1 and 255, FEC and loss concealment; RFC 6716 and RFC 8251), Vorbis (`kompoz-vorbis`: every floor, residue and
  mapping), FLAC (`kompoz-flac`: every subframe, 4–32 bits, up to 8 channels; in FLAC, Ogg, Matroska and MP4), MPEG
  audio (`kompoz-mp3`: Layers I, II and III; MPEG-1, 2 and 2.5; free format; its tables in the standard's own forms) and
  PCM (WAV/RF64, Matroska `A_PCM`, MP4 and QuickTime `lpcm`/`ipcm`/`sowt`/`twos`/`in24`/`in32`/`fl32`/`fl64`, A-law,
  μ-law) — pure Rust, no C. FLAC and PCM give the reference decoders' samples exactly; Opus matches libopus's final
  range on every packet and passes RFC 8251's `opus_compare`; Vorbis is within 6e-7 of libvorbis; MPEG audio has ISO/IEC
  11172-4's full accuracy against mpg123. Damaged, truncated and random input returns an error or decodes, never panics.
  Docs: `docs/reference/en/software-sound-decoders.md`.
- `kompoz_media_engine::software_video`: KompozR's decoders in the player (features `av1`, `vpx`, `theora`, `opus`, on
  by default) — `SoftwareVideoDecoder` over the three video crates, demuxers of its own (Matroska/WebM with cues or
  without, MP4 and fragmented MP4, QuickTime, Ogg, FLAC, MP3, WAV, IVF; Ogg opened and sought by ranges, never read
  whole), a presenter on a clock (late frames dropped to the next key frame, as Media3 does), `SoftwareEngine` and
  thumbnails (`decode_frame`). An exact seek between two frames shows the frame on screen at that time.

### KompozR's decoders in the player

- The video player plays AV1, VP9, VP8 and Theora on every platform, whatever decoders the device has: where the
  platform has none for a video (its codec, profile or depth), KompozR decodes the picture with its own decoders on
  worker threads, the sound in sync, seeks exact or to key frames, thumbnails and `playable` tracks as the platform's.
  `ExtensionRendererMode` (Media3's `OFF`, `ON`, `PREFER`; `create_media_playback_state(extension_renderer_mode = …)`,
  Kotlin `extensionRendererMode`) chooses per player: `ON`, the default, uses KompozR's decoders only where the
  platform's can't; `PREFER` always; `OFF` never (such a track is then not playable).
- Windows: `ON` also uses KompozR's decoders for AV1 and VP9 streams Windows' own decoders (the Store's AV1 and VP9
  extensions) take but decode wrong — 4:2:2, 4:4:0, 4:4:4, G/B/R planes, 12 bits, AV1's 10-bit luma alone (the
  picture came out garbled) —, read from the file's headers as it opens. KompozR's decoders are registered for a
  subtype of their own given only to the sessions that use them, so players of different modes side by side each get
  their own decoder.
- Windows: thumbnails of HDR10 and HLG videos are tone mapped as the player shows them (they came washed out), in every
  mode (and SDR's are converted by KompozR from the decoder's own frame, stage 18 s18-winsdr); a BT.601 video decoded by Windows' AV1 or VP9 decoder shows with BT.601 colours (it showed as BT.709); a
  Matroska stream's BT.709 transfer is read as BT.709 (Windows' source names it gamma 2.2).
- KompozR's own engine plays sound: the sound tracks of Matroska/WebM, Ogg, MP4, QuickTime, FLAC, MP3 and WAV files,
  decoded on a worker, with the session's equalizer, loudness, volume, speed (pitch kept or not) and silence skipping,
  on the platform's output (Core Audio on macOS, WASAPI on Windows, an `AudioContext` on the web, none headless); the
  sound is the clock and the picture follows it, as ExoPlayer's does. Exact seeks land on the sample of their time;
  gapless trimming (Ogg pre-skip and end granule, Matroska `CodecDelay`/`DiscardPadding`, MP4 edit lists, LAME/Xing) is
  applied. Sound tracks of these codecs are `playable` and can be chosen; audio-only players use it.
- The platforms' own engines decode Opus, Vorbis, FLAC and MPEG audio with KompozR's decoders as the player's
  `ExtensionRendererMode` says (AAC, AC-3, E-AC-3, DTS and TrueHD stay the platform's): GStreamer elements, a Media
  Foundation audio decoder transform, ExoPlayer's `KompozAudioRenderer` (a Media3 extension renderer) and the MediaCodec
  engine.
- Android: both media engines play AV1, VP9, VP8 and Theora with KompozR's decoders as `extensionRendererMode` says
  (`ON`: where the device has no decoder of the video's codec, profile or depth — a 10-bit AV1 on a phone whose AV1
  decoder is 8-bit, a VP9 profile 2). ExoPlayer gets them as a Media3 extension renderer; the MediaCodec engine shows
  them on its own clock. Theora (Ogg, Matroska), which Android's extractors don't read, plays with its sound (an Ogg's
  Vorbis or Opus read and decoded by KompozR, in an audio-only player too; `OFF`: the same codec error from both
  engines); key-frame seeks land on the last key frame before the position as the bitstream marks it, whatever
  MediaExtractor says; thumbnails decode them too. The MediaCodec engine's exact seeks and thumbnails show the frame
  whose interval holds the position where the container gives no frame rate (WebM) too; a Matroska or WebM picture
  decoded by KompozR is demuxed by KompozR there (VP9's HDR10+ in WebM's BlockAdditional with its frames); its paused
  position is the frame on screen; with `PREFER` a FLAC file's sound is KompozR's (MediaExtractor gives it decoded),
  and PCM — a WAV's — plays as it is (it failed: "no decoder for audio/raw"). ExoPlayer's thumbnails are decoded as
  the MediaCodec engine's (MediaMetadataRetriever only where that fails: its "closest" frame of a WebM was the first).
  A seek in the MediaCodec engine flushes AAudio once its pause is done (asked while it was still pausing, the flush
  was refused: the sound from before the seek was heard after it, the position going back meanwhile — on Bluetooth
  for most of a second); where AAudio gives no timestamps after a flush, the position follows what the device has
  read, less what lies before the speaker as learned from the timestamps before (it stood still or went back), and
  timestamps whose frame stands still are not believed. ExoPlayer's frames carry their colours from the first one
  (told on the main thread only after the first frames, a paused HDR video's first frame was shown as SDR, its HDR10+
  not read). Where the MediaCodec engine reads a device decoder's frames in memory (the renderer importing no
  hardware buffers), a 10-bit picture's are read as P010 whatever its colours — an SDR 10-bit AV1, VP9 profile 2 or
  HEVC Main 10 (as its configuration or profile says); the image reader of 8-bit YUV refused them, and no frame came.
  KompozR's frames in ExoPlayer find their HDR10+ in the container by their media time where Media3 hands none over
  with the sample (a WebM whose track header doesn't say MaxBlockAdditionID and its BlockAdditional mapping): looked
  up by the renderer's time, a trillion microseconds on, every frame had the clip's last one's.
- Windows: AV1, VP9 and VP8 play where Windows has no decoder (no Store extension, no GPU decoder) through a Media
  Foundation decoder of KompozR's, each player in its own mode. IVF files, and Ogg files where Windows reads no Ogg,
  play on KompozR's own engine with their sound; Ogg Vorbis, Opus and FLAC sound files play too.
- macOS: videos whose picture VideoToolbox doesn't decode (VP8; VP9 and AV1 without the Mac's hardware decoder or beyond
  its profiles) in MP4/QuickTime show their picture through KompozR's decoders, AVPlayer still playing the sound;
  `PREFER` uses them for every AV1, VP9 and VP8 picture. WebM, Matroska, Ogg (`.ogg`, `.oga`, `.opus`) and IVF files
  play on KompozR's own engine with their sound, and so does a local file whose sound AudioToolbox can't decode (Vorbis
  in MP4…) where that engine plays all of it. Audio tracks' `playable` says whether their sound is decoded.
- Linux: GStreamer gets `kompozav1dec`, `kompozvp9dec`, `kompozvp8dec`, `kompoztheoradec`, `kompozopusdec`,
  `kompozvorbisdec`, `kompozflacdec` and `kompozmpadec` elements in the process, each session's mode deciding whether
  they open; their frames go to the GPU as decoded. The app sink takes 4:2:2, 4:4:4, 10 and 12 bits, planar G'B'R' and
  grey without conversion (any software decoder's).
- The web: the video player shows AV1, VP9, VP8 and Theora pictures the browser doesn't decode (Theora on Chrome, an Ogg
  or AV1 on Safari, IVF anywhere) — through WebCodecs where the browser has the decoder, else KompozR's decoders —, the
  browser still playing the sound where it can (the picture follows it); where it can't, KompozR decodes the sound too
  and plays it on an `AudioContext`, a sound-only file included. Exact and key-frame seeks, statistics, thumbnails,
  tracks' `playable` (see Web).
- Headless: plays AV1, VP9, VP8 and Theora files, and sound files, by KompozR's own engine (the same on every machine;
  the sound decoded, not heard).

### Video renderer

- Every frame layout of KompozR's decoders is drawn on the GPU, with no CPU colour conversion: three-plane Y'CbCr 4:2:0,
  4:2:2, 4:4:0 and 4:4:4 at 8, 10 and 12 bits (new `VideoPixelFormat`s I012, I422, I210, I212, I444, I410, I412, I440,
  I440_10, I440_12), RGB coded in planes (VP9's sRGB, AV1's identity matrix: a 4:4:4 format with
  `YCbCrMatrix::Identity`) and luma alone (`Gray8`, `Gray10`, `Gray12`, `Gray16`). Chroma is placed from the planes'
  sizes, so odd-sized frames put chroma sample k at luma 2k as H.273 says. `kompoz_graphics::video::software` (features
  `av1`, `vpx`, `theora`) turns the decoders' frames into `GpuVideoFrame`s without copying their planes
  (`SoftwareFrame::into_video_frame`, `StreamHints` for what the container says).
- Every H.273 matrix is converted as it says: new `YCbCrMatrix` variants for the FCC's, SMPTE 240M, YCgCo (limited range
  as H.273 says), BT.2020's constant luminance (through the transfer, G from linear light), ST 2085's Y'D'zD'x, the
  chromaticity-derived ones, ICtCp in its PQ and HLG forms (feeding the HDR tone mapping) and YCgCo-R (lossless and
  exact); `VideoColor::matrix_step` (`MatrixStep`, `StepCurve`), `VideoColor::kr_kb`, `cpu::ycbcr_to_rgb`,
  `cpu::matrix_step`.
- Every H.273 primaries and transfer is shown as it says; only "unspecified" and reserved codes are guessed. Primaries:
  BT.470 M, film, XYZ (SMPTE ST 428 / ST 2085), DCI-P3 with its own white and EBU 3213, whites adapted to D65 with
  Bradford. Transfers: gamma 2.2 and 2.8, SMPTE 240M, the two log curves, xvYCC and BT.1361 (with their extended gamut),
  sRGB and SMPTE ST 428. `ColorTransfer::Curve(SdrCurve)`, `ColorPrimaries::from_h273`. Pictures (PNG's cICP, an ICC
  profile's `cicp`) take them too. GPU tests compare each with zimg's conversion (or BT.2100's and H.273's equations
  where zimg differs).
- KompozR's decoders' frames keep everything their decoder knows on every native engine: GStreamer gets them with a
  buffer meta of KompozR's (any H.273 colour, every layout — 4:4:0, 12- and 16-bit grey — and the frame's dynamic HDR
  metadata); Media Foundation sessions show them as decoded instead of the media engine's RGB conversion (no more 10-bit
  cap on 12-bit RGB, no averaged chroma); Android shows them in a native SurfaceView with their data space and HDR10
  metadata.
- Windows' HDR media (PQ, HLG: HEVC, VP9 and AV1 through Windows' decoders) come to the renderer as the decoder gave
  them — 10-bit P010 (12-bit P016) Direct3D 11 textures with their colours and HDR10 metadata, kept by a video effect
  of KompozR's in the media engine (`IMFMediaEngineEx::InsertVideoEffect`), shared with the renderer (imported as
  multi-planar Vulkan images) or read back where it is on another adapter —, so only KompozR tone maps them: the
  engine's scRGB conversion tone mapped them to the display Windows shows (a Radeon on Windows 11: 1000 cd/m² came out
  as ~270 with Windows' HDR off, as the panel's 400 with it on) and KompozR then mapped them again. Native layers draw
  them too.
- Windows' SDR media too come to the renderer as Windows' decoders gave them, in every mode, on a texture, in a native
  layer and in thumbnails: NV12 shared on the GPU (one copy a frame), the packed 4:2:2 and 4:4:4 formats (YUY2, Y210,
  Y216, AYUV, Y410, Y416), luma alone and RGB read back into KompozR's planes; only their visible part (the type's
  display aperture), their colours as the stream's own headers and container say (AV1's sequence header, VP9's colour
  config, Theora's identification header: Windows' decoders' types say no siting, VP9's no matrix, Theora's no
  colours). The media engine's conversion filled the last chroma row of padded AV1 and VP9 frames from their padding,
  stretched an odd size, sited chroma as MPEG-2's and took G, B, R planes as Y'CbCr; every FFmpeg fixture a Windows
  decoder decodes right now shows within a code of FFmpeg's conversion, as KompozR's own decoders' do (AV1's 4:2:2,
  4:4:4 and G, B, R planes under `OFF` too). What Windows' decoders lose themselves stays lost: VP9's 4:2:2, 4:4:0, 4:4:4
  and 12 bits given as 4:2:0 or 10 bits under `OFF`, AV1's 12 bits as 8, and the Web Media Extensions' Theora decoder's
  4:2:2 and 4:4:4 as 4:2:0 (its 4:2:0 decodes as libtheora's).
- Windows: an Ogg's Theora is decoded by KompozR under `PREFER` (every layout: KompozR's decoders first), and under
  `ON` where the Web Media Extensions' decoder gets the layout wrong (4:2:2 and 4:4:4, given as 4:2:0): the Ogg plays on
  KompozR's own engine, its layout read from the identification header in the Ogg's first page (files and HTTP).
  Before, the Web Media Extensions decoded every Theora in every mode.
- Windows: never no picture. A session whose frames come as decoded (the video effect's copies of Windows' decoders',
  KompozR's decoders') shows the media engine's frame once it has had none of them for 300 ms while the engine had one
  (the decoder gave the effect none, or stopped), until they come again; a loop's or a seek's flush still holds the
  frame shown. Windows' AV1 decoder now and then gives a 4:2:2 stream no frame at all under `OFF` (drained, the stream
  ended without output; the media engine has none either, with or without the effect): the layout check tells it and
  tries again.
- Windows: a session whose frames come as decoded never shows the media engine's conversion in their place while they
  come: a time with none holds the frame shown, and the frames kept across a flush are shown at their own time. An HDR10 VP9 clip played
  in a loop in a native layer ended each pass on the engine's SDR tone-mapped frame (its quadrants 186 and 255 shown as
  141 and 220): the loop's restart flushed the frame kept for its last tick.
- Native video layers show KompozR's frames as decoded on Windows (DirectComposition, drawn by KompozR's renderer; scRGB
  on HDR monitors; thumbnails too) and Android (a pool of hardware buffers, RGB drawn on the GPU, colour transforms and
  looks applied); `Device::import_target` and `kompoz_gpu::video_layer` draw into another API's buffer.
- Dynamic HDR metadata on KompozR's decoding path on every engine: AV1 HDR10+ and Dolby Vision profile 10's RPU level 1
  (T.35 metadata OBUs, given to the frame their temporal unit shows), VP9 HDR10+ from WebM's BlockAdditional (beside
  GStreamer's, Media Foundation's and Media3's demuxers too); Dolby Vision profile 8 RPUs' level 1 from the container's
  samples for the platforms' decoders. Dolby Vision profile 10.1 and 10.4 play their AV1 base; 10.0 is refused with a
  codec error. In Android's native layer KompozR tone maps each scene itself on SDR displays and uses extended range
  (Android 14) and the desired headroom (Android 15) on HDR ones.
- `cpu::to_scrgb`; `VideoOutput::set_sink` and `VideoSink`, `VideoOutput::has_transform`/`apply_transform` (a sink's
  frames get the output's colour transform and look).

### Video editing and export

- `kompoz::media_transformer` (`kompoz-media-transformer`) is Media3's Transformer with its names: a `Composition` of
  `EditedMediaItemSequence`s of `EditedMediaItem`s (clipping, speed 0.25× to 4× with the pitch kept, removed audio or
  video, looping background sequences, mixed sound), exported to MP4 — H.264 or HEVC by the device's encoders, AAC, the
  sound in sync (the encoder's priming in the file's edit list) — on a thread of its own, with progress, cancel and
  listeners on the UI thread. HDR stays HDR (HEVC Main 10, PQ or HLG, with its metadata) or is tone mapped to SDR,
  falling back to SDR where the device has no HEVC Main 10 encoder. Android only for now; other platforms report that it
  isn't supported.
- `kompoz::media_effect` (`kompoz-media-effect`) has Media3's effects: `ScaleAndRotateTransformation`, `Presentation`,
  `Crop`, `MatrixTransformation`, `RgbMatrix` (`RgbAdjustment`, `RgbFilter`, `Contrast`, `Brightness`), `HslAdjustment`,
  `SingleColorLut` (`.cube` looks, applied to HDR video without losing its highlights) and `OverlayEffect` with timed
  `TextOverlay` and `BitmapOverlay`. `VideoPlayerState::set_video_effects` (ExoPlayer's `setVideoEffects`) draws them on
  a playing video on every platform, on the GPU. The showcase's video section has an effect chip row; the guide has
  "Editing and exporting video".

### Media session, media controls, audio player

- `kompoz-media-session`, Nucleus's media-session: `MediaSessionEffect(playback)` and `MediaSessionBinding` show a
  `MediaPlaybackState` in the system's media controls (the item's title — else the media's, else the URI's name —,
  artist and artwork, playing or not, the position in seconds, the duration, next and previous) and send their
  commands back (`SessionCommand`: play, pause, toggle, stop, next, previous, seek to, seek by);
  `PlatformMediaSession`, `platformMediaSession()`, `SessionState`.
- `kompoz-media-control`, Nucleus's media-control: `MediaControlService` (`configure`, `setMetadata`,
  `setPlaybackState`, `setVolume`, `attach`, `detach`, `isAvailable`), `MediaMetadata`, `MediaPlaybackState`,
  `MediaPlaybackStatus`, `MediaControlEvent`; events delivered typed on the UI thread. The desktop's backends, each
  KompozR's own: Linux's MPRIS player on the session bus (KompozR's D-Bus client; the position going on between
  updates, `Seeked` for discontinuities and after the media center's seeks, track ids kept by a late duration or
  cover, the bus name owned within 10 s or skipped; an invalid name doesn't block), Windows' System Media Transport
  Controls (the `windows` crate's WinRT bindings, a hidden window of their own, the Start Menu shortcut given the
  app's AppUserModelID, local covers opened as StorageFiles), macOS's Now Playing and remote command center (objc2
  over the MediaPlayer framework, covers loaded off the main thread, the rate told so Control Center moves on).
- Android's session: Media3's (media3-session 1.11.1, the player's version), as Nucleus's, in a `MediaLibraryService`
  of `:kompoz-media`'s declared by its manifest (nothing to add to an app): the app's player shown through an adapter
  player, Media3's media notification and `mediaPlayback` foreground service while it plays, the lock screen,
  headsets and Bluetooth through the session (a play key with the app's process gone resumes the library item
  played last, through Media3's `MediaButtonReceiver`); two players bound at once: the latest shown, the one before shown again
  as it goes. The web's: `navigator.mediaSession` (metadata, playback and position state, the action handlers).
- A browsable media library for Android Auto (and Android Automotive, Wear OS, the system's playback resumption):
  `MediaLibraryEffect(root) { request -> … }` and `MediaLibraryBinding` show a tree of `LibraryItem`s (folders,
  playable items with artist, album, artwork, duration; `LibraryContentStyle` hints for a folder's browsable and
  playable children, group titles) through Media3's `MediaLibrarySession` callbacks (root, children with pages, item,
  search, recent root); an item a browser plays comes to the app as a `LibraryPlayRequest` (its folder's playable
  items from it on: `mediaItems()`, `startIndex`). The service is exported with the framework's and Media3's browser
  actions; an app opts into Android Auto with one meta-data line naming `@xml/kompoz_automotive_app_desc` (the
  showcase does). The tree is kept on disk: with the app not running, a browser browses it and the service's own
  ExoPlayer plays it (playback resumption too). Artwork goes to other apps through a read-only `content:` provider
  serving only what the app made artwork. `PlatformMediaLibrary`, `platformMediaLibrary()`; elsewhere
  `NoMediaLibrary` (no system browses an app's media there).
- `kompoz-audio-player`, Nucleus's audio-player: `AudioPlayer` (`play(url, loop)`, `play(items, startIndex)`, `play`,
  `pause`, `stop`, `seekTo`, `setVolume`, `setRate`, playlists, repeat, shuffle, tracks, `setOnErrorListener`, …),
  `AudioPlayerState`, `rememberAudioPlayerLiveState`: the same engines as the video player's, asked for the sound
  only.
- Kotlin's syntax: `plyg.kompozr.media.session`, `plyg.kompozr.media.control`, `plyg.kompozr.audio.player`
  (`dev.nucleusframework.mediaplayer.session`, `.audio` and `dev.nucleusframework.media.control` imports name them).
  The showcase's video player shows in the system's media controls, and an audio player section plays a bundled tune
  (on Android shown in the media controls too, with a library of the bundled media).
- Tests: Nucleus's media-control, MPRIS position and metadata tests; an MPRIS player on a test bus; SMTC (CI's
  Windows), Now Playing (CI's macOS); the showcase's media check drives the session through MPRIS (Linux), the
  system's media session service (Android) and `navigator.mediaSession`'s handlers (the web); on Android it browses
  the library with the framework's and Media3's browsers bound to the service (every folder, artwork read back, a
  search), plays an item from it through the app and, without the app's library, with the service's own player, and
  `cargo xtask android media-check` checks the service is found by both browser actions and the APK declares Android
  Auto's description.

### Adaptive streams and offline downloads

- `kompoz-media-hls`, `kompoz-media-dash` and `kompoz-media-smoothstreaming`, Nucleus's media-hls, -dash and
  -smoothstreaming: HLS master and media playlists (variants, audio and subtitle renditions, byte ranges, keys,
  discontinuities, live windows), MPEG-DASH MPDs (SegmentTemplate by `$Number$`/`$Time$` with or without a
  SegmentTimeline, SegmentList, SegmentBase and its `sidx`, dynamic MPDs by the clock, several periods,
  EventStreams) and Smooth Streaming client manifests read into kompoz-media-engine's description of a stream
  (`streaming`); fragmented MP4 written and read (`mp4`: initialization segments from codec data, fragments,
  `emsg`, timed ID3).
- Every platform plays them: GStreamer's demuxers on Linux (their variants and a DASH manifest's events read by
  KompozR, a variant pinned by the demuxer's bitrate range), Media Foundation on Windows (variants listed by KompozR,
  a chosen one served alone by the loopback proxy), Media3's HLS, DASH and Smooth Streaming modules on Android (the
  `:kompoz-media-hls`, `-dash` and `-smoothstreaming` Gradle modules, in the showcase and `cargo xtask new --android`'s
  project), AVFoundation for HLS on macOS and KompozR's bridge for DASH and Smooth Streaming (served as HLS on
  loopback), and on the web KompozR's own player over Media Source Extensions (adaptation by measured throughput, a
  chosen variant capping it, live manifests read again, transport streams remuxed, AES-128 segments decrypted,
  WebVTT subtitles, DASH events and in-band `emsg` events as timed metadata).
- Offline downloads: `MediaDownloads` (`downloads`, `download(uri, headers)`, `remove`, and KompozR's `pause` and
  `resume`), `MediaDownload`, `DownloadState`. Desktop: a downloader of KompozR's into the app's data directory
  (files by 4 MiB ranges, streams with every variant and rendition, the manifest rewritten to the stored names),
  a stored stream served on loopback; Android: Media3's `DownloadManager`; the web: Cache Storage. A stored URI plays
  from the device, network or not; downloads survive the app's restart (one running when it quit is paused).
- Each source KompozR serves on loopback — Windows' header proxy, a stored stream, macOS's bridge — has a listener
  of its own, closed with its session (on Windows on an address of its own, 127.0.0.2 and on): Media Foundation's
  HTTP client counts its connections by host name, so two players holding theirs (long downloads read as they play)
  made a third's requests wait until they ended (15 s on CI's runner).
- Test fixtures of the test clip in HLS (fMP4 and TS), DASH (template, sidx) and Smooth Streaming
  (crates/kompoz-platform/tests/media/streams/, made by its `make.sh` with ffmpeg) played and downloaded by each
  engine's test (GStreamer's here, Media Foundation's and AVFoundation's on CI), `cargo xtask android media-check`
  and `cargo xtask web media-check [--firefox]`.
- The web: HLS and DASH renditions the browser's Media Source Extensions can't decode (AV1, VP9) play through KompozR's
  pipeline, and stored downloads of files play offline through it.

### A video's window on Android

- `AndroidExternalSurface` and `AndroidEmbeddedExternalSurface` (Compose's): a surface of the system's own where the
  composable is, given to the app's renderer as its `ANativeWindow*` and its `android.view.Surface` (libmpv's `wid`),
  `onSurface`/`onChanged`/`onDestroyed` as Compose dispatches them; the composited one a `SurfaceView` at its z order
  (`Behind`, `MediaOverlay`, `OnTop`), the app's content over it through a transparent hole (KompozView translucent
  and its Vulkan swapchain presenting with its alpha only while there is one), the embedded one drawn as content.
- Picture-in-picture on the activity (`LocalActivity.current`): `enterPictureInPictureMode`,
  `setPictureInPictureParams` with `PictureInPictureParams.Builder()` (aspect ratio, source rect hint, auto-enter,
  seamless resize, title, actions as `RemoteAction`s running a lambda, close action), `isInPictureInPictureMode` and
  its listeners, `rememberIsInPipMode()`, `Modifier.pictureInPictureSourceRectHint()`; the activity's
  `requestedOrientation`.
- `Modifier.screenBrightness`, `Modifier.screenOrientation` and `Modifier.hideSystemBars` (immersive), held while
  the layout is in the tree.
- `cargo xtask android window-check` (examples/videowindow) checks them on the emulator: the picture behind the
  controls on the screen's pixels, picture-in-picture entered by itself and by the app, its action pressed in its
  menu, the orientation, the bars, the brightness.

### Images

- JPEGs are decoded by KompozR's own decoder (`zune-jpeg` is gone): the same pixels, faster, with SSE2 and NEON, big
  files with restart markers on up to four threads (fast cores only: see Threads). It also decodes non-interleaved
  scans of subsampled files right, chroma sampled 3 to 1 and files without Huffman tables; what a damaged file lacks is
  gray.
- `allowJpegDctScaling(true)` on Coil's `ImageRequest.Builder` and `ImageLoader.Builder`
  (`ImageRequestSize::with_jpeg_dct_scaling` for `decode_image`): a JPEG shown smaller than it is is scaled down to
  1/2, 1/4 or 1/8 as it is decoded, in less time and memory. Off by default.
- Animated GIFs and WebPs are played by `AsyncImage` and the painters on every platform, by KompozR's own decoders, from
  URIs and bytes: `repeatCount`, `onAnimationStart`, `onAnimationEnd`, `allowAnimation(false)` for the first frame
  alone; `ImageBitmap.animation()` gives the frames. They stop while not drawn and cost no recomposition.
- GIFs are decoded everywhere (they were on Android and the web only), `decode_image` included.
- `ImageData::Bytes` is decoded by every decoder a file is: HEIC and AVIF on Android, what the browser has on the web.
- A local file changed since its picture was cached is loaded again (its time and size checked after the cached picture
  is shown); `ImageRequest.Builder.memoryCacheKey`.
- Changed: `ImageRequestSize` has two more fields, `allow_hdr` and `allow_animation` (`with_allow_hdr`,
  `with_allow_animation`): a struct literal needs them.
- Fixed: a picture whose load was cancelled (scrolled away before its end) never loaded again in that run.

### Photos' colours

- Pictures are shown in their own colours: ICC profiles of matrices and curves (Display P3, Adobe RGB, ProPhoto RGB,
  gray) in JPEG, PNG and WebP, a PNG's cICP, sRGB, gAMA and cHRM by the specification's priority, and what Android's
  BitmapFactory says of the pictures it decodes. Pixels stay in their colour space and are converted on the GPU as they
  are drawn (wide colours show while a window is in HDR output); sRGB pictures are as they were.
  `ImageBitmap.colorSpace` tells which.
- `ImageBitmap.fromPixelsWithColorSpace` and `fromPixelsWithIccProfile` (`from_pixels_with_color_space`,
  `from_pixels_with_icc_profile`): raw pixels in another colour space, drawn in their right colours.
- Windows in a wide gamut: `Modifier.windowColorMode(ActivityInfo.COLOR_MODE_WIDE_COLOR_GAMUT)` shows Display P3
  pictures in all their colours on Android 8+, macOS and the web while the layout is in the tree; sRGB content and
  windows without it are as before.
- Ultra HDR photos in HDR: `allowHdr(true)` on an `ImageRequest` or `ImageLoader` (`ImageRequestSize::with_allow_hdr`)
  applies a JPEG's gain map (XMP hdrgm 1.0, ISO 21496-1) by the display's current HDR/SDR ratio, the window in HDR
  output meanwhile. `Gainmap`, `ImageBitmap::gainmap`, `set_gainmap`, `decode_gainmap`. Layers and effects are in half
  floats on an HDR frame. `HdrCapabilities.hdrSdrRatio`; `KOMPOZ_HDR=extended` (Android 14+, a trial of extended-range
  output).
- Ultra HDR JPEGs written: `JpegOptions.withGainmap` (XMP hdrgm 1.0 with the container's directory, ISO 21496-1, MPF;
  other readers see the SDR JPEG), `withIccProfile`, `readIccProfile`, `decodeGainmap`, `Gainmap.withGainmapContents`.
  JPEGs without them are byte for byte as before.
- Changed: macOS windows tell the system they are sRGB, so the UI has its right colours on Display P3 screens (it was
  too saturated there), the same in SDR, wide gamut and HDR.
- Changed: `JpegOptions` is no longer `Eq` (it holds a gain map's floats; still `PartialEq`), and has two more fields,
  `icc_profile` and `gainmap` (`JpegOptions::new` sets them to none).

### Charts (kompoz-vico)

- `kompoz-vico`, line and column charts with the API of Vico 3.x's Compose Multiplatform module: `CartesianChartHost`,
  `rememberCartesianChart`, `CartesianChartModelProducer` (`runTransaction`, `lineSeries`, `columnSeries`, `extras`),
  range providers.
- Lines with a fill, a stroke, an area, points, data labels and interpolators (`cubic`, `catmullRom`), broken at a
  missing value; columns side by side or stacked, negative ones too; both in one chart, on one scale or two.
- Start, end, top and bottom axes with item placers, value formatters, ticks, guidelines, titles, sizes and turned
  labels; line, shape and text components; `VicoTheme` and `rememberM3VicoTheme`; right-to-left layout.
- Charts scroll and zoom: `rememberVicoScrollState` (`initialScroll`, `autoScroll`, `autoScrollCondition`, `xSnapStep`;
  `scroll`/`animateScroll` to a `Scroll.Absolute` place or by a `Scroll.Relative` distance) and `rememberVicoZoomState`
  (`Zoom.Content`, `fixed`, `x`, `min`, `max`); drags, flings, the mouse, pinches and the mouse wheel. Scroll, zoom and
  a pie's rotation are saved state.
- Markers: `rememberDefaultCartesianMarker` with its label (`MarkerCornerBasedShape`), value formatter, label position,
  indicator and guideline; `CartesianMarkerController.rememberShowOnPress`, `rememberShowOnHover`,
  `rememberToggleOnTap`; `persistentMarkers = { marker at x }`; `markerVisibilityListener`; an app's own markers.
- Legends (`rememberHorizontalLegend`, `rememberVerticalLegend`, `LegendItem`), decorations (`HorizontalLine`,
  `HorizontalBox`) and `rememberFadingEdges`.
- A change of the data is animated (`animationSpec`, 500 ms; `animateIn`; `CartesianLayerDrawingModelInterpolator` with
  `line(sweep = true)`).
- Candlestick charts: `rememberCandlestickCartesianLayer`, `Candle` (`sharpFilledCandle`, `sharpHollowCandle`),
  `CandleProvider.absolute` and `absoluteRelative`, `CandlestickCartesianLayerModel`, `candlestickSeries`.
- Pie charts: `PieChartHost`, `rememberPieChart` (slices, inside and outside labels, spacing, `PieSize` outer and inner:
  donuts, value formatter, legend), `PieChartModelProducer` (`pieModel`), `rememberPieRotationState`; the values'
  changes animated.
- The host is 192 dp high between its axes by default, as Vico's.
- Kotlin: Vico's `Fill`, `Insets` and `Interaction` are the ones a file imports (`import plyg.kompozr.vico.Fill`, or the
  package whole); Compose's otherwise.
- The showcase's charts group ("Çizelgeler") has line, column, scrolled and zoomed charts with markers, candles and a
  donut; the guide's part 15 their sections and examples.

### Haptics

- Haptics like Core Haptics: `LocalHapticEngine.current.perform(HapticEffect.Success)` for UIKit's ready-made feedback
  (impact light, medium, heavy, soft, rigid; selection; success, warning, error), and the app's own `HapticPattern`s:
  taps and vibrations with an intensity, a sharpness and a time, and curves moving both. `rememberHapticPlayer` prepares
  a pattern ahead, loops it, and its intensity and sharpness can be changed as it plays. `capabilities()` tells the
  vibrator, its amplitude control and Android's primitives.
- Android (primitives, Android 16's envelopes, amplitudes, on/off; the touch feedback setting followed), the web's
  Vibration API, feedbackd on Linux phones, the ready-made effects on a Mac's trackpad. On Android the app's own
  manifest declares `android.permission.VIBRATE`; without it nothing plays, the log names it and
  `capabilities().isPermissionMissing` is true. The showcase has a haptics section ("Titreşim").

### Authentication and secure windows

- The system's authentication prompt: `LocalAuthenticator.current.authenticate(AuthenticationRequest(title = …))`
  suspends and gives `Succeeded`, `Cancelled` or `Failed` with a reason; `availability` says whether it is there and
  whether anything is enrolled. Android's BiometricPrompt, Windows Hello, macOS's LocalAuthentication, Linux's polkit
  (the app's action, packaged from `[package.metadata.kompoz] authentication`). On Android the app's manifest declares
  `USE_BIOMETRIC`; without it both answer `MissingPermission`.
- `Modifier.secureWindow()`: the window kept out of screenshots, recordings and Android's recents screen while the
  layout is in the tree (Android, Windows, macOS), with the windows it opened.
- Android: `rememberIsTopResumedActivity()`, the activity's `isTopResumedActivity`, `isInMultiWindowMode`,
  `addOnTopResumedActivityChangedListener` and `setRecentsScreenshotEnabled`.
- The showcase has a security section ("Güvenlik").

### Text

- Characters without a variation selector follow the system's own fallback order on Android, as in Compose (↕ and ↔ are
  text, ☀ and ❤ in colour); on Windows and macOS the system's symbol fonts come before its emoji font. U+FE0F and U+FE0E
  are honoured (on the web given to the browser).

### Lists

- Fixed: scrolling a lazy list could end the app ("on_reuse is for an attached layout node") when an item composed
  ahead, a piece at a time, was recomposed before it was shown; and ("RefCell already borrowed") when such an item with
  Material's merged semantics was let go while the list measured.
- `Modifier.shimmer` follows its place in the window as it scrolls.

### Drawing

- What the automatic hinter derives from a font (its glyphs' styles, its reverse character maps) is made once for all
  its weights and all the windows, in about half the time, and on a thread of its own as the font is registered
  (`FontRegistry::observe`), ahead of its first glyph: the first frame drawing a large CJK font no longer takes some
  20 ms longer.
- Fixed: a clip without an end to the left and right cut everything, so `PullToRefreshBox`'s indicator was never seen.
- Fixed: a border whose shape reads a state (a carousel item's `maskBorder`) stayed as it was first drawn.
- `PaneScaffoldDirective`'s properties are read from Kotlin's syntax.
- A minimized window, or one out of sight, isn't drawn until it is back.
- Fixed: on the web, background work started by a draw waited for the next event.

### Android

- The accessibility tree is built right after a frame, before the work between frames, where a service is on: built
  between two frames it made the next one late while a list scrolled.
- Apps no longer abort once they have used more than about a hundred thread-locals (KompozR's own and those of `.kt`
  files' top-level values together): Android has 128 keys a process and std's `thread_local!` takes one each.
  `kompoz::runtime::tls::thread_local!` shares one key between all, for an app's own too.
- An ExoPlayer player opening or going no longer holds the UI thread: it is built on a thread of its own and handed over
  when the UI thread is next idle, and a released one is let go on its playback thread first. A video scrolled in and
  out of view keeps the scroll smooth.

### Threads

- `kompoz-cpus` (new): the number of cores a process may run on (`all_cores`) and of the fast ones among them
  (`fast_cores`): Linux and Android from the cores' capacities (at least half the fastest's; a hybrid Intel CPU's
  performance cores from the kernel's `cpu_core` list), macOS and iOS their performance cores, Windows the efficiency
  classes above the lowest; all of them on uniform machines.
- Decoders' default threads follow measurements on phones: AV1, VP9 (`Vp9Decoder::new`, frame-parallel) and the player's
  decoders take the fast cores (VP9 at most 8), VP8 (`Vp8Decoder::new`) at most four of them (past four its rows'
  hand-offs cost more than they bring); JPEG decoding and the transformer's RGB to YUV bands go to fast cores only.
- `kompoz-thread` (new): std's thread `Builder`, `JoinHandle` and `available_parallelism` natively; in a WebAssembly
  module built with atomics, a pool of Web Workers over the shared memory. KompozR's decoders start their threads
  through it.

### Web

- Video decoding runs in a decoding worker (a second instance of the app's module), off the page's thread: KompozR's
  decoders and WebCodecs alike, the sound KompozR decodes too. Files are read there by HTTP range requests (stored
  downloads from Cache Storage, blobs by slices), so seeking far into a large file downloads only around it; a media's
  picture and sound share the blocks read.
- On a cross-origin isolated page (COOP `same-origin` and COEP `require-corp`; `cargo xtask web build --threads` adds
  `decoder-threads.wasm`, from the new `kompoz-web-decoder`) KompozR's AV1, VP9 and VP8 decoders run on up to 8 threads
  in the decoding worker (1080p VP9 about 3.7× the single-threaded worker in Chrome); elsewhere on one.
- WebCodecs' HDR, wide-gamut and 10/12-bit frames keep their colours (PQ, HLG, BT.2020, HDR10 metadata).
- A sound-only file the browser can't play is played by KompozR; KompozR's sound keeps playing in a hidden tab. In
  `PREFER` mode with sound the element is an `<audio>` (the browser decodes no video it doesn't show).
- `KOMPOZ_WEB_VIDEO_DECODER=wasm|webcodecs` and `KOMPOZ_WEB_SOUND_DECODER=wasm` pick the path.

### Fixes found by the closing checks (phone, Windows PC, browsers, CI)

- Android: while the activity is stopped (below STARTED) frames, recomposition and drawing wait, as androidx's
  recomposer's clock does, but posted tasks, timers and coroutines still run at once: a lifecycle observer's call (a
  player paused as picture-in-picture is closed) reaches the engine before `onStop` returns, not when the app is back.
  Desktop windows go on composing while minimized.
- `rememberSaveable` values under a subcomposition (a `LazyColumn`, a `Scaffold`'s content) come back with their
  holder's key after the holder's content left the composition for a while (a child composition disposed during its
  parent's forgets dropped them).
- Android media: ExoPlayer hands `.ogv` and KompozR's own WebM on to KompozR's decoders; AAudio's flush waits for
  PAUSED; the position comes from `framesRead` and the learned output pipeline where AAudio's timestamps are missing or
  stale; ExoPlayer's frames are described from its frame metadata listener; the media check measures a 2× rate once
  the media plays (Bluetooth headphones start about half a second late).
- Windows media: every decoded frame (SDR and HDR) comes to KompozR's renderer raw through a video effect (one GPU
  copy), the engine's own frame only if none arrives within 300 ms; HDR thumbnails; stream colours read from the
  headers; gamma 2.2 read as BT.709; Theora goes to KompozR's decoders.
- Native video layers honour `ContentScale` everywhere (FillBounds stretched, Crop cut) and show a turned video
  upright; X11's `ximagesink` stretches instead of letterboxing; Wayland's software frames are no longer sheared.
- Web: KompozR's adaptive stream player runs wherever Media Source Extensions exist (each track asks for its own
  codec); a codec the browser gets later (Firefox's OpenH264, downloaded some seconds after start) is waited for, for
  streams and files, and the file retried at its position; a stream's sound the browser can't play leaves the picture
  playing; a decoder error is a codec error, not "the server cannot be reached"; a refused HDR canvas falls back to SDR
  without a validation error.
- AV1 (KompozR's decoder): CDEF borrows a block's top and bottom rows from the pixels it reads (a borrow two pixels
  further left overlapped another thread's in debug builds and hung the decoder); a decoder thread that panics aborts
  the process loudly instead of leaving the others waiting. VP9/VP8's worker pool counts a job done only once its
  thread is idle again (a burst could start more threads than jobs).
- Picture-in-picture in the showcase: the video alone in the small window, entered by itself while playing, paused when
  the window is closed; the guide shows the pattern.
- Every native video layer is pixel-checked against its logged layout in CI, Firefox's too (WebDriver BiDi).

### Rust syntax

- The Rust syntax takes Kotlin's lambda forms in a `#[kompozable]` body: a parameter taking a lambda is given its body
  in braces (`content = { Text("a") }`), an assignment (`on_click = count += 1`), or for a calculation the expression
  (`remember(mutable_state_of(0))`, `derived_state_of(seconds / 60)`); braces where a future goes are an `async` block
  (`LaunchedEffect(key, { … })`, `scope.launch({ … })`); `it` names a lambda's one parameter (`on_value_change = { name
  = it }`); `move` and copies of the captures are added. Closures, names and calls keep their meaning (a call is its
  value, as in Kotlin; a named argument's `()` call says to write braces). The closure forms written before still
  compile.
- State variables: `let mut count = remember(mutable_state_of(0))` is Kotlin's `var count by remember {
  mutableStateOf(0) }`: `count` reads it (in lambdas and `"{count}"` too), `count = v` / `count += 1` write it,
  `state!(count)` is the handle; `let` without `mut` stays the handle. Misuses (`count.set`, `items.push`, `&mut`, a
  field's assignment) are errors saying what to write. A Kotlin `var` of a state stays the state object.
- The guide's Rust examples, the showcase's and the examples' Rust composables are written in these forms; part 2
  explains the rules, the limits what Rust's grammar leaves out (`{ v -> … }`, `Row { … }`).
- Fixed: a closure reading `x` in `if let Some(x) = x` (or `while let`, a let chain) didn't capture the outer `x`.

### Kotlin syntax

- `::class` names of the API's classes and Kotlin's own are Kotlin's (`kotlin.Int`,
  `plyg.kompozr.graphics.RoundedCornerShape`; a renamed type by its Kotlin name).
- A safe call's receiver is smart-cast in its own arguments (`image?.encode(image.gainmap())`); `density` in a DrawScope
  is the Float, as Kotlin's.
- An object's flag written as a property (`KompozFoundationFlags.isInheritedTextStyleEnabled = true`);
  `lookaheadScopeCoordinates` read as a placement scope's property in a LookaheadScope.
- Objects overriding member extensions of the API's interfaces (`object : SharedContentConfig { override val
  SharedContentState.isEnabled … }`); a local class capturing a composable's lambda parameter or a list of pairs.
- Style state keys of classes of their own: `object K : StyleStateKey<Boolean>(false)`, `class K : StyleStateKey<Int>(0)
  { override suspend fun processInteraction(…) }` (Rust: `StyleStateKeyCallbacks`, `StyleStateKey::with_callbacks`). A
  Kotlin class deriving from a base of the second kind (NavType, KSerializer, StyleStateKey…) is made that base's value
  by its constructor.
- Custom style scopes as Compose's StyleStateKeySample writes them: `fun interface MediaPlayerStyle :
  CustomStyle<MediaPlayerStyleScope>`, `object : StyleScope by this, MediaPlayerStyleScope {}`, extension functions on
  such a scope. The API's traits of supertraits only (`StyleScope`) are interfaces a Kotlin interface can extend.
- An API class is converted to the API interface it is where Kotlin takes the interface (Media3's effect classes to
  `Effect`, `TextOverlay` and `BitmapOverlay` to `TextureOverlay`, in lists and `if`/`when` too); `import
  com.google.common.collect.ImmutableList` makes `ImmutableList.of(…)` a `listOf(…)`.
- Tests prove `super@Outer`, lambdas passed by name, `OverlayClip` objects and the menu bar's shortcuts with a focused
  text field (`WindowRequest::key_handlers`: a window's key handlers as the app core installs them).

### Tools

- `cargo xtask web build|serve <app> --threads` and `cargo xtask dev web --threads` build the threaded decoders and
  serve the page cross-origin isolated; `cargo xtask web media-check --software` checks KompozR's decoding on the web
  (the decoding worker, streams, HDR, a stored download offline, large files read by ranges, an isolated pass on
  threads).
- The Android checks: the Android Auto library check ends on a stalled step (not a 30 s total), and xtask's adb commands
  end when stuck (no more hung FileKit checks).

### Documentation

- The known limits (`docs/limits.md`) are KompozR's, not one release's, with new sections for Linux, the runtime,
  navigation (Navigation 2's Android-only API left out on purpose) and the Rust syntax.
- The guide checked against the code; new reference pages for the AV1 decoder, the software video decoders and the
  software sound decoders (what they decode, how they are checked, their licences and patents); CONTRIBUTING names the
  media test variables, the Android and web checks and the generators CI checks.

### Licences

- NOTICE names what the new crates follow: rav1d and dav1d (BSD 2-Clause, with their assembly's holders and x264's
  `x86inc.asm` under ISC) for `kompoz-av1`, with the Alliance for Open Media Patent License 1.0 (also
  `crates/kompoz-av1/PATENTS`; an app shipping the decoder carries it in its legal notices) and libaom's test vectors;
  libopus's (BSD 3-Clause) for `kompoz-opus` and libvorbis's (BSD 3-Clause) for `kompoz-vorbis`; Vico 3.4 (Apache 2.0)
  for `kompoz-vico`; AndroidX Media3's API (Apache 2.0) for `kompoz-media-transformer` and `kompoz-media-effect`.
  `kompoz-vpx`, `kompoz-theora`, `kompoz-flac` and `kompoz-mp3` are written from the specifications.

## [0.1.0] - 2026-12-02

The first release: Jetpack Compose's toolkit in Rust, written either in Kotlin's syntax (`kompoz! { }`,
`kompoz_file!`) or in Rust (`#[kompozable]`), on KompozR's own platform layers (Wayland, X11, Win32, AppKit, Android,
the web) and GPU backends (Vulkan, Metal, WebGPU). Everything below is new in this release.

### Runtime

- Compose's composition runtime (`kompoz-runtime`): a slot table of groups, recompose scopes that track what they
  read, and smart recomposition (only the scopes whose states changed run again, unchanged calls are skipped).
- MVCC snapshots: `MutableState`, `mutableStateOf` with the structural, referential and never-equal policies,
  `Snapshot.withMutableSnapshot`, snapshot observers and apply observers; states may be written from other threads.
- `remember` (with any number of keys), `key`, `rememberUpdatedState`, `derivedStateOf` (readers invalidated at once,
  as Compose's conditional scopes), `mutableStateListOf`, `mutableStateMapOf`, and snapshot states holding any value.
- Effects in Compose's order: `SideEffect`, `DisposableEffect`, `LaunchedEffect`, `RememberObserver`.
- `CompositionLocal`s: `compositionLocalOf`, `staticCompositionLocalOf`, `CompositionLocalProvider`, computed locals
  (`providesComputed`) and dynamic locals read live by layout nodes.
- Saved state: `rememberSaveable` with `Saver`, `listSaver`, `mapSaver`, `stateSaver`, and `#[derive(Saveable)]`.
- Movable content, child compositions, `ReusableContent`/`ReusableContentHost`, reusable and pausable compositions
  (deactivate, reuse, paused precomposition).
- Jumps out of composable lambdas (`return`, `break`, `continue`) end the groups they leave, as Compose's
  `endToMarker` does.
- The test clock, the effect context, `SnapshotStateObserver` and lookahead support for the layers above.
- Coroutines (`kompoz-coroutines`): Rust futures on a frame-clock dispatcher with Kotlin's structured concurrency
  (`Job`, scopes, `coroutineScope`, `supervisorScope`, `async`/`Deferred`, cancellation).
- `delay`, `withFrameNanos`/`awaitFrame`, `withTimeout`, `withTimeoutOrNull`, work off the UI thread, and
  `withContext(Dispatchers.IO)` running a suspending block on a worker.
- Flows and channels: `Flow`, `StateFlow`, `SharedFlow` (with `WhileSubscribed`), `Channel` (`ChannelResult`,
  `produce`, `consumeEach`), and their composition side: `collectAsState`, `produceState`, `snapshotFlow`,
  `rememberCoroutineScope`.
- Kotlin's standard library as `kt` shims (collections, ranges, strings, scope functions, `kotlin.time.Duration`,
  `Regex`, exceptions) shared by both syntaxes.
- `#[kompozable]`: call-site identity through `#[track_caller]`, restartable and skippable functions chosen at
  compile time, inline and value-returning composables, closures memoized by their captures (strong skipping).
- Named and default arguments in Rust: inside `#[kompozable]` bodies, `Column(modifier = m, vertical_arrangement =
  a) { … }`, positional arguments past the required ones, and `#[named]` functions and builder methods outside them.

### UI

- Compose's UI core (`kompoz-ui`): layout nodes, `Constraints`, incremental measure and placement as separate passes,
  real intrinsic sizes, alignment lines and rulers.
- Node-based modifiers (`Modifier.Node`, chains diffed and nodes reused as Compose does), `DelegatingNode`, and
  `Modifier.Node` usable as a Kotlin base class.
- `Layout`, `SubcomposeLayout` with real subcomposition (slot reuse policy, precomposition, paused precomposition),
  and the lookahead pass (`LookaheadScope`, `approachLayout`).
- Drawing: `DrawScope`, `Canvas` and `Paint`, draw modifiers, `graphicsLayer` with shadows, blur and render effects,
  painters and vector painting.
- A display list that keeps what didn't change: damage tracking, moved and kept nodes, replayed recordings; only
  what changed is drawn again.
- Pointer input: hit testing, suspending `pointerInput` handlers, velocity tracking, gesture detectors, mouse, touch,
  stylus (pressure, eraser, hover) and trackpad pans and pinches; indirect pointer input.
- Nested scroll, including Compose's suspended `onPreFling`/`onPostFling`.
- Focus (`FocusRequester`, focus traversal, one focus owner per window, popup and dialog), key input and the
  keyboard's soft-keyboard/hardware flags.
- The complete semantics tree, with Compose's matchers, assertions and actions in tests; accessibility trees for
  every platform's screen readers.
- Popups and dialogs, Android's popup behaviour behind `LocalWindowBehavior`, and back handling.
- Window insets (system bars, IME, cutouts, gesture exclusion) read while measuring, and right-to-left layout through
  `placeRelative`.
- Text input service, the platform text input method requests, and the focused field's text layout reported to the
  platform (real character boxes for input methods and screen readers).
- Clipboard with rich entries (`ClipEntry`, `ClipMetadata`, HTML, images), external drag and drop in and out, and
  content receiving (`Modifier.contentReceiver`).
- `LocalConfiguration`, `LocalDensity`, `LocalLayoutDirection`, media queries, deep links, zoom and the platform's
  palettes.
- Compose UI's accessibility strings in 85 languages (`cargo xtask compose-ui-strings`).
- `Modifier.on_occlusions_changed` (what covers a node), used by WebViews that sit over the window.
- `Modifier.recompose_highlighter` and `WindowDraggableArea` (window moves on Wayland, X11, Windows and macOS).
- Headless UI testing (`kompoz-test`): `KompozTestRule`, a virtual `MainClock`, finders that wait for idle as
  Compose's do, touch, mouse and key injection, golden image comparison, and `createKompozRule()` (Compose's `createComposeRule()`).

### Foundation

- `Box`, `Row`, `Column`, `Spacer`, arrangements, and the padding, size, offset, aspect-ratio, intrinsic-size and
  alignment-line modifiers.
- `BoxWithConstraints`, `FlowRow`/`FlowColumn` with overflow, `ContextualFlowRow`/`ContextualFlowColumn`, `FlexBox`
  and `Grid` (Compose 1.12's non-lazy layouts).
- `clickable`, `combinedClickable`, `focusable`, `hoverable`, `selectable`, `toggleable`, `triStateToggleable`,
  interaction sources, `Indication`, and `Modifier.magnifier`.
- The scroll core: `ScrollableState`, `Modifier.scrollable`, `draggable`, `ScrollState` with
  `verticalScroll`/`horizontalScroll`, `BringIntoViewSpec`, and the desktop's smooth mouse wheel.
- Android's fling curve and its stretch overscroll (`OverscrollEffect`, `rememberOverscrollEffect`), drawn as hwui
  draws it.
- `LazyColumn`/`LazyRow` on Compose 1.12's `LazyLayout`: keys, `contentType` reuse pools, item animations, sticky
  headers, and snapping (`SnapFlingBehavior`).
- Lazy grids, lazy staggered grids, and `HorizontalPager`/`VerticalPager`.
- `draggable2D`, `scrollable2D`, `anchoredDraggable` with `DraggableAnchors`, `transformable`, and in-app drag and
  drop (`dragAndDropSource`, `dragAndDropTarget`).
- `BasicText` with its layout caches, minimum lines, auto size, links and inline content.
- Text selection: `SelectionContainer`, selection handles, the text toolbar and the magnifier.
- The state-based `BasicTextField` (`TextFieldState`, input and output transformations) and
  `BasicSecureTextField`.
- The value-based `BasicTextField` (`String` and `TextFieldValue`), through its own engine.
- `NumberField`/`OutlinedNumberField`, `OtpField`, and mask input/output transformations for formatted text input.
- The desktop's extras: scrollbars, context menus, `onClick` with keyboard modifiers, tooltips (`BasicTooltipBox`)
  and `basicMarquee`.
- Foundation's Style API (`Modifier.styleable`, Compose 1.12.1's `foundation.style`).
- Shared `Canvas` and `Image` composables, `background` and `border` modifiers.

### Animation

- Compose's animation core (`kompoz-animation`): `Animatable`, `AnimationState`, `animate`/`animateDecay`, specs
  (`spring`, `tween`, `snap`, `keyframes`, `keyframesWithSpline`, `repeatable`, `infiniteRepeatable`), easings and
  vector converters.
- Decays, including Android's fling spline, and `MutatorMutex`.
- `animate*AsState` for every value type.
- `Transition`, `updateTransition`, `SeekableTransitionState`, `DeferredTransition` and `InfiniteTransition`.
- `AnimatedVisibility` with enter and exit transitions, `AnimatedContent`, `Crossfade`; leaving content takes no
  input.
- `animateContentSize`, `animateBounds` with `BoundsTransform`, `SkipToLookaheadSize`, `DeferredTargetAnimation`
  and lookahead visual debugging.
- `SharedTransitionLayout`/`SharedTransitionScope`: shared elements and shared bounds (Compose 1.12).
- Animated vector graphics (`kompoz-animation-graphics`): `AnimatedImageVector`, `rememberAnimatedVectorPainter`, and
  Android's `<animated-vector>`, animator and interpolator XML.

### Text

- Pure-Rust text (`kompoz-text`): fonts read with skrifa, shaping with harfrust, system fonts and fallback through
  fontique, emoji.
- Text styles (`TextStyle`, `SpanStyle`, `ParagraphStyle`), `AnnotatedString` with styles, annotations, links and an
  HTML reader.
- The full Unicode bidirectional algorithm (UAX #9, embeddings and overrides), per-paragraph text direction.
- Line breaking at Unicode's break opportunities, with greedy and optimal (balanced) line breakers, justification,
  ellipsis and overflow; word boundaries.
- `Paragraph`, `MultiParagraph`, `TextLayoutResult` geometry (lines, carets, hit testing, selection paths) and
  `TextMeasurer`; `DrawScope.drawText`.
- Letter spacing, font features and variable fonts (`FontVariation`).
- `KOMPOZ_FONTS`: set text in one directory's fonts only (deterministic output across machines).
- CLDR dates, times and locales through ICU4X, with Java's date classes (`Calendar`, `Date`, `SimpleDateFormat`,
  `java.time`) on top for Kotlin code.

### Graphics and GPU

- Compose's graphics foundations (`kompoz-graphics`): `Dp`, `Sp`, `DpOffset`, `DpSize`, `Density`, geometry and
  `Matrix`.
- `Color` and color spaces, HCT, tonal palettes and dynamic color schemes (Material Color Utilities).
- `Path` with its operations, measuring, hit testing, path effects and strokes; `PathParser` and `PathBuilder`.
- `Brush`, shaders (linear, radial, sweep, image, composite), blend modes, color filters and render effects.
- `Shape`s, including Material's shapes on `androidx.graphics.shapes` and morphs between them.
- `ImageVector` with its builder, vector drawable XML, and `ImageBitmap` with PNG, JPEG, WebP and BMP decoding.
- KompozR's own GPU renderer (`kompoz-gpu`): batching, clips, path coverage, gradients, blend plans, layers, images,
  meshes and drawing into bitmaps.
- Vulkan (on `ash`, with our own GPU memory allocator), Metal (`objc2-metal`) and WebGPU (on our own JavaScript glue)
  devices.
- Slang shaders compiled to SPIR-V, MSL and WGSL by `cargo xtask shaders`, checked in CI.
- Glyphs rasterized as FreeType does, with our own automatic hinter, COLRv0/COLRv1 color glyphs, bitmap glyphs, text
  shadows and a glyph atlas.
- Gaussian and progressive blur, effect chains, backdrops, elevation shadows and Android's stretch effect.
- Frames that redraw only damage, with moves, opaque cover and swapchain-age copies.
- Software rendering through lavapipe where no GPU is present (`KOMPOZ_GPU_SOFTWARE=1`), and the GPU tests compared
  against golden images.

### Platforms

- One app entry for every platform, with an app core that paces frames on the display's beat, `KOMPOZ_SCRIPT`
  scripts, a saved-state file and a headless platform.
- The app's identity: `App::id` and `kompoz::app_id!()` (Cargo.toml's `[package.metadata.kompoz] id`) give Wayland's
  `app_id`, X11's `WM_CLASS`, Windows' AppUserModelID and the packages' desktop entries one id; `FLATPAK_ID` and
  `KOMPOZ_APP_ID` come first.
- Multiple windows, `singleWindowApplication`, transparent and undecorated windows, menu bars, tray icons with
  popup panels (`WindowPopup`), and notifications, as Compose for Desktop has them.
- KompozR's own title bar (`WindowFrame`) following the system's accent, dark mode and button layout.
- Linux Wayland: xdg-shell, fractional scale, pointer, touch, pinch, keyboard with compose sequences, text-input-v3,
  tablet-v2 styluses, erasers and pads, cursor shapes, clipboard, drag and drop both ways, client-side decorations,
  layer-shell panels, KDE's global menu.
- Linux X11: XInput 2, XRandR, Xft DPI, xkb keys with compose, XIM with on-the-spot preedit, cursors, `CLIPBOARD` with
  INCR, XDND 5 both ways.
- Linux desktop services: our own D-Bus client, the XDG portal's settings (accent, color scheme, button layout, text
  scale), wallpaper colors, the AT-SPI accessibility bridge, StatusNotifierItem trays and notifications.
- Windows (Win32): windows, input, clipboard and Vulkan; IMM32 and TSF input methods; pens and touch through
  `WM_POINTER`; precision touchpads through DirectManipulation; OLE drag and drop.
- Windows: UI Automation, desktop settings followed as they change (theme, accent, wallpaper colors, text scale, high
  contrast), DWM captions with Mica and dark mode or KompozR's own Windows 11 caption with snap layouts, layered
  transparent windows, native menu bars, tray icons and notifications.
- macOS (AppKit): windows, input, input methods, clipboard, drags, menus, NSAccessibility, status items, notifications
  through UserNotifications, and the character palette.
- Android: our own JNI and NDK layer, a Kotlin activity, Vulkan, lifecycle and process-death restore, input with
  `MotionEvent` history and styluses, `InputConnection` and handwriting, the text toolbar.
- Android: accessibility, autofill, content capture, translation, scroll capture, insets with the IME animation,
  edge-to-edge, predictive back, clipboard, drag and drop, haptics, deep links, frame-rate votes, ADPF, dynamic
  colors.
- Android's own Kotlin APIs on every platform: `LocalConfiguration`, `LocalContext`, `Build.VERSION`, `LocaleList`,
  `ComponentActivity`/`LocalActivity`, `calculateWindowSizeClass`, `Parcelable`/`@Parcelize`, `R` ids.
- Web (wasm32): the page's canvas, pointer and keyboard input, IME through a hidden text area, clipboard, drops,
  fonts, images, time zones, and an ARIA mirror for screen readers; our own JavaScript glue (no wasm-bindgen).
- HTTP(S) images loaded off the UI thread (libcurl on Linux), with a disk cache.
- Frame profiling (`KOMPOZ_PROFILE`, `KOMPOZ_FRAME_TIMES`), recomposition tracing (`KOMPOZ_TRACE`), damage checks
  (`KOMPOZ_DAMAGE_CHECK`, `KOMPOZ_DAMAGE_SHOW`, `KOMPOZ_KEEP_CHECK`).

### Material 3 (incl. adaptive, icons, ripple)

- Material 3 1.6.0-alpha01 (`kompoz-material3`), Material Expressive included: `MaterialTheme`,
  `MaterialExpressiveTheme`, color schemes (baseline, dynamic and wallpaper colors), `Typography`, `Shapes`,
  `MotionScheme`.
- `Text`, `Surface`, `Icon`, and Material's tokens converted from Compose's sources.
- Buttons, icon buttons, FABs, extended FABs, `FloatingActionButtonMenu`, toggle buttons, split buttons, button
  groups and segmented buttons.
- Cards, chips, badges, `ListItem`, dividers.
- Checkboxes, radio buttons, switches, sliders and range sliders, linear and circular progress (wavy ones too),
  `LoadingIndicator`.
- Text fields (filled and outlined, label positions, secure fields), menus with `ExposedDropdownMenuBox`, and
  `NumberField`'s Material forms.
- `Scaffold`, top and bottom app bars, `AppBarRow`/`AppBarColumn`, floating toolbars.
- Navigation bars, rails and drawers, with `NavigationTransitions`.
- Tabs, dialogs, bottom sheets (`rememberBottomSheetState`), swipe to dismiss, pull to refresh.
- Snackbars, plain and rich tooltips, search bars, carousels (with parallax), `Scrollbar`.
- Date pickers, date range pickers and time pickers with CLDR dates in every locale.
- `AnimatedShape` morphs between Material shapes.
- Material's strings in every language Compose ships.
- Adaptive layouts 1.4.0-alpha03 (`kompoz-material3-adaptive`): window size classes (window-core 1.5.0),
  `currentWindowAdaptiveInfo` and postures.
- The list-detail and supporting-pane scaffolds with their navigators, directives, motion, `AnimatedPane`, pane
  expansion and drag handles, and back handling.
- `NavigationSuiteScaffold` (`kompoz-material3-adaptive-navigation-suite` 1.6.0-alpha01).
- Material icons: the core set and the extended set (material-icons 1.7.8), every theme, auto-mirrored icons.
- Ripples: material-ripple 1.12 and material3-ripple 1.6.0-alpha01.

- State factories named as their interfaces with Compose's defaults: `BottomAppBarState()`, `TooltipState()`,
  `TimePickerState()`, `DatePickerState()`, `DateRangePickerState()`, `BasicTooltipState()`, `SizeTransform()`,
  `ViewModelStoreOwner()`.

### Navigation and lifecycle

- Navigation 2.10.2 (`kompoz-navigation`): `NavHost`, `NavController`, typed routes with `#[derive(Route)]`, deep
  links, nested graphs, dialogs, `saveState`/`restoreState`, predictive back, `SizeTransform` and shared elements.
- Navigation 3 (`kompoz-navigation3`, navigation3 1.2.2): `NavDisplay`, `NavEntry`, `entryProvider`,
  `NavBackStack`/`rememberNavBackStack`, scenes and scene strategies, overlay scenes, results, and
  `lifecycle-viewmodel-navigation3`.
- navigationevent 1.1 (`kompoz-navigationevent`): the dispatcher, handlers and predictive back gestures;
  `BackHandler` and `PredictiveBackHandler` (activity-compose 1.13), each window with its own dispatcher.
- Lifecycle 2.11 (`kompoz-lifecycle`): `Lifecycle`, observers, `LifecycleOwner`, `LocalLifecycleOwner`,
  `collectAsStateWithLifecycle`, `LifecycleEventEffect`, `LifecycleResumeEffect`, `LifecycleStartEffect`.
- ViewModels: `ViewModel`, `ViewModelStore`, providers, factories, `CreationExtras`, `viewModel()`,
  `rememberViewModelStoreOwner`.
- Saved state 1.4: `SavedState`, `SavedStateRegistry` and its owner, `SavedStateHandle`, kotlinx-style serialization
  over `#[derive(Saveable)]`, and state kept across process death.
- The app's host as its `LifecycleOwner`, `ViewModelStoreOwner` and saved-state registry owner.
- Compose Multiplatform resources 1.11.1 (`kompoz-resources`): `Res` generated by `kompoz_resources!` from a crate's
  `kompozResources/` folder (CMP's `composeResources/` under KompozR's name; the old folder alone is an error), images,
  vector drawables, SVGs, fonts, strings, plurals and string arrays, raw files, qualifiers.

### Libraries

- `kompoz-webview`: compose-webview-multiplatform's `WebView` with state, saver, navigator, JS bridge, console,
  cookies and request interceptor.
  - Engines: WPE WebKit on Linux and android.webkit.WebView on Android, drawn into the app's content; WebView2 on
    Windows drawn into content through its composition controller; WKWebView on macOS and an `<iframe>` on the web
    as overlays cut to their visible part.
  - The page's cursor as the WebView's hover icon on every platform.
- `kompoz-filekit`: FileKit's file pickers, savers and `PlatformFile` through the system's dialogs (XDG portal,
  zenity or kdialog on Linux, `IFileDialog`, `NSOpenPanel`/`NSSavePanel`, Android's SAF, web pickers).
- `kompoz-richtext`: Compose Rich Editor's `RichTextState`, `RichTextEditor`, `OutlinedRichTextEditor`,
  `BasicRichTextEditor` and `RichText`, with HTML and Markdown in and out and undo history.
- `kompoz-markdown`: multiplatform-markdown-renderer's `Markdown` over a CommonMark and GFM parser, with Material 3
  colors, typography and components.
- `kompoz-colorpicker`: colorpicker-compose's `HsvColorPicker`, `ImageColorPicker`, sliders and `AlphaTile`.
- `kompoz-reorderable`: Reorderable's reorderable lazy lists, grids and staggered grids with drag handles.
- `kompoz-splitpane`: Compose Multiplatform's `SplitPane` (horizontal and vertical).
- `kompoz-datatable`: compose-data-table's `DataTable` with lazy rows, a sticky header, frozen columns, resizable
  columns and sorting.
- `kompoz-jewel`: JetBrains Jewel's `LazyTree`.
- `kompoz-zoomable`: telephoto's `Modifier.zoomable` and `rememberZoomableState`.
- `kompoz-ratingbar`: compose-ratingbar's `RatingBar`.
- `kompoz-kotstep`: KotStep's steppers.
- `kompoz-fluent`: compose-fluent-ui's `BreadcrumbBar`, in Material's look.
- `kompoz-chiptextfield`: ChipTextField's chip text fields (`rememberChipTextFieldState`).
- `kompoz-sonner`: compose-sonner's `Toaster`.
- `kompoz-placeholder`: compose-placeholder's `Modifier.placeholder`.
- `kompoz-shimmer`: compose-shimmer's `Modifier.shimmer`.
- `kompoz-unstyled`: Compose Unstyled's `Disclosure`, `DisclosureButton` and `DisclosedContent`.
- `kompoz-coil`: Coil 3.4's `AsyncImage`, `SubcomposeAsyncImage` and `rememberAsyncImagePainter` (paths, `file:` and
  `http(s):` URIs, bytes).

### Kotlin syntax

- `kompoz! { … }` for Kotlin declarations inside a Rust file and `kompoz_file!("ui.kt")` for whole `.kt` files;
  errors point at the Kotlin lines (`file:line:column` for `.kt` files).
- Kotlin's full lexer and parser with Kotlin's newline rules and per-declaration error recovery.
- KompozR's own names: imports of KompozR's packages, one per crate under `plyg.kompozr` (`kompoz-material3` →
  `import plyg.kompozr.material3.Text`, wildcards `import plyg.kompozr.material3.*`), `kotlin.*`/`kotlinx.*` as they
  are; Kompoz where Compose says Compose (`@Kompozable`, `@ReadOnlyKompozable`, `createKompozRule()`, a graph's
  `kompozable<Route> { }`). An `androidx.*` import, a name from the wrong package or `@Composable` is an error naming
  KompozR's import or name.
- `@Kompozable` functions with defaults, `remember`, delegated state (`var x by remember { … }`),
  string templates, `when`, ranges, null safety and smart casts.
- Named arguments, trailing lambdas, receiver lambdas, suspend lambdas, extension functions and properties,
  top-level `val`s and `var`s.
- Classes: data, plain, enum (with state and entry bodies), sealed and inner classes; objects and companion objects;
  interfaces and `fun interface`s; open and abstract classes with `super`; type aliases.
- Generics with variance (`out`/`in`) for value types, interfaces and plain classes, `Any` and star projections.
- Object expressions anywhere, class delegation, delegated properties, `lateinit`, accessors, `protected`, member
  extensions, composable members of classes and interfaces.
- Exceptions (`try`/`catch`/`finally`, `throw`, user exception hierarchies), overloads, operator and infix functions,
  varargs and spreads, local and anonymous functions, callable references, `tailrec`.
- Non-local `return`/`break`/`continue` out of inline lambdas, composable lambdas included; suspending twins of the
  file's inline functions.
- Kotlin's capture rules: local classes and lambdas share the `var`s they change.
- Mutable collections as shared objects and read-only collections as live views of the caller's object.
- `x::class`, `simpleName` and `qualifiedName` with Kotlin's names.
- kotlinx.serialization's `@Serializable`, `KSerializer` and `SerializersModule`, `Parcelable`/`@Parcelize`.
- `@Preview` translated to `#[preview]`.
- Kotlin's typing where it decides: `if`/`when` branches of different types take their common supertype, a call
  past a same-named parameter reaches the extension or member, `setContent { … }` and `::F` are composables where
  a composable is taken, object expressions and local classes in generic functions take its type parameters.
- An interface and its same-named factory (`interface Foo` + `fun Foo(x = …)`) with Kotlin's defaults
  (`#[named(dyn)]` on the Rust side).
- Every Compose API both syntaxes reach through one API index (`cargo xtask kotlin-index`).
- Documented differences from Kotlin where Rust needs them (data classes as values without identity, value classes,
  the `Send` rule of `withContext(Dispatchers.IO)`).

### Tools

- `kompoz-lsp`: one language server for Rust and the Kotlin syntax; Kotlin's own answers (hover, completion,
  definitions, semantic tokens) inside `kompoz!` blocks and `.kt` files, rust-analyzer for the rest.
- `kompoz-lsp`'s shadow project: rustc's errors and type-accurate hover on Kotlin lines.
- Editor plugins: VS Code, JetBrains IDEs (RustRover, CLion) and Kate (KompozR highlighting and an
  external tool), each telling where `kompoz-lsp` wasn't found.
- Previews: `#[preview]` in Rust and `@Preview` in Kotlin with every parameter (size, background, dark theme, font
  scale, locale, device) and multipreviews, through our own linker-section registry (ELF, Mach-O, PE, wasm).
- `KOMPOZ_PREVIEW=<name>` and `cargo xtask preview` open a preview in a window; headless PNGs for the editors.
- The editors' preview panes: VS Code and JetBrains panels updated on save, a Kate tool that opens the pictures.
- Hot restart: `cargo xtask dev desktop|web|android` rebuilds on save with our own file watchers, keeps the state
  and the window, and keeps the old app running when a build fails.
- `cargo xtask new <name>`: a new Kotlin or Rust app, with optional Android and web parts.
- Install scripts (`scripts/install.sh`, `scripts/install.ps1`) in English and Turkish.
- Profiling: `KOMPOZ_PROFILE` (slow frames and their GPU passes), `KOMPOZ_FRAME_TIMES` (each frame's phases),
  `KOMPOZ_TRACE` (what each recomposition ran).
- Scripted runs and shots: `KOMPOZ_SCRIPT` (clicks, drags, typing, keys, window events, `shot`), on a virtual clock
  for deterministic pictures; `cargo xtask showcase-shots`.
- `cargo xtask android` (install, emulator checks, latency and cold-start measurements) and `cargo xtask web`
  (serve, test in headless browsers).
- The showcase (`examples/showcase`): every component in KompozR's own screens, compared in CI against approved
  reference pictures on every platform.
- Examples: `counter`, `counter-kotlin`, `filekit`, `webview`.
- The documentation: READMEs, the guide (`docs/guide`, English and Turkish, fourteen parts) whose examples, each in
  Kotlin's syntax and in Rust, are compiled and run headless in CI (`docs/guide/examples`), the components list
  (`docs/components.md`, written from the API index), the known limits (`docs/limits.md`), CONTRIBUTING;
  `cargo xtask docs --check` and `cargo xtask components-list --check` keep them the same as the code.

### Packaging

- `cargo xtask package linux`: a tar.gz, an AppImage and a Flatpak (on the freedesktop 26.08 runtime).
- `cargo xtask package windows`: a zip of the app's folder with lavapipe and the Vulkan loader shipped beside it.
- `cargo xtask package macos`: an ad-hoc signed `.app`, as a zip and a dmg.
- `cargo xtask package android`: a debug-signed APK.
- `cargo xtask package web`: a web bundle.
- `--check` runs each package headless and checks its picture.
- App metadata from `[package.metadata.kompoz.app]` in the app's `Cargo.toml` (name, id, icons, categories).
- The release workflow: a `v*` tag builds, checks and attaches every package with `SHA256SUMS` to a GitHub release.
