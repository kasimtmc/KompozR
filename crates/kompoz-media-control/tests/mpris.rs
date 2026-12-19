//! (stage 17 V6b; kompoz-platform's tests/dbus.rs until stage 20) Linux's media controls, the MPRIS player, on a
//! D-Bus of the test's own (a dbus-daemon started for it on an abstract socket: nothing of the desktop's is touched),
//! where the test plays the desktop's media applet. Without dbus-daemon it is skipped, unless
//! `KOMPOZ_DBUS_REQUIRED=1` (CI) makes that a failure.

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_platform_sys::linux::dbus::{Connection, MatchRule, Message, MessageType, Type, Value};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::{Duration, Instant};

    const TIMEOUT: Duration = Duration::from_secs(5);

    /// A dbus-daemon of the tests' own, on an abstract socket, stopped (and its directory gone) when dropped.
    pub struct TestBus {
        child: Child,
        pub address: String,
        dir: PathBuf,
    }

    impl TestBus {
        /// One started; none without dbus-daemon (a failure with KOMPOZ_DBUS_REQUIRED=1).
        pub fn start() -> Option<TestBus> {
            static COUNT: AtomicUsize = AtomicUsize::new(0);
            let name =
                format!("kompoz-media-control-tests-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::SeqCst));
            let address = format!("unix:abstract={name}");
            let dir = std::env::temp_dir().join(&name);
            std::fs::create_dir_all(&dir).unwrap();
            let config = dir.join("bus.conf");
            std::fs::write(
                &config,
                format!(
                    "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-BUS Bus Configuration 1.0//EN\" \
                     \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n\
                     <busconfig><type>session</type><listen>{address}</listen><auth>EXTERNAL</auth>\
                     <policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>\
                     <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>\n"
                ),
            )
            .unwrap();
            let spawned = Command::new("dbus-daemon")
                .arg(format!("--config-file={}", config.display()))
                .args(["--nofork", "--nopidfile"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            match spawned {
                Ok(child) => Some(TestBus { child, address, dir }),
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&dir);
                    if std::env::var_os("KOMPOZ_DBUS_REQUIRED").is_some_and(|v| v == "1") {
                        panic!("no dbus-daemon ({e}), and KOMPOZ_DBUS_REQUIRED=1");
                    }
                    println!("  (no dbus-daemon: skipped)");
                    None
                }
            }
        }

        /// A connection to it, once it listens.
        pub fn connect(&self) -> Connection {
            let start = Instant::now();
            loop {
                match Connection::open(&self.address) {
                    Ok(c) => return c,
                    Err(e) if start.elapsed() > TIMEOUT => panic!("the test bus doesn't answer: {e}"),
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        }
    }

    impl Drop for TestBus {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Until `done`, at most `timeout`; whether it was.
    fn wait_for(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        done()
    }

    // ---- The media controls (MPRIS) ----

    /// The app's MPRIS player (kompoz-media-control's backend) on the test's bus, where the test plays the desktop's
    /// media applet (playerctl): its name owned, its properties read (the track id kept by a duration or a cover
    /// arriving, changed by a new title, artist or album: Nucleus's LinuxMediaControlNativeTest), its signals heard
    /// (PlaybackStatus, Volume, Metadata changed; Seeked once after a seek it asked for), its methods and the volume's
    /// Set told to the app as events, its introspection, an invalid name registering nothing without blocking, the
    /// name gone with stop.
    pub fn mpris_player_on_the_bus() {
        use kompoz_media_control::mpris::Mpris;
        use kompoz_media_control::{MediaControlBackend, MediaControlEvent, MediaMetadata, MediaPlaybackStatus};
        const NAME: &str = "org.mpris.MediaPlayer2.kompoz_metadata_test";
        const PATH: &str = "/org/mpris/MediaPlayer2";
        const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
        const PROPS: &str = "org.freedesktop.DBus.Properties";
        let Some(test_bus) = TestBus::start() else { return };
        let mut applet = test_bus.connect();
        let mpris = Mpris::new(Some(test_bus.address.clone()));

        // (an invalid name: nothing registered, at once)
        mpris.configure("org.mpris.MediaPlayer2.Music Radio", "Test Player");
        let started = Instant::now();
        assert!(!mpris.start(Arc::new(|_| {})));
        assert!(started.elapsed() < Duration::from_secs(1), "an invalid name doesn't block");

        let (sent, events) = mpsc::channel::<MediaControlEvent>();
        let sent = Mutex::new(sent);
        mpris.configure(NAME, "KompozR metadata test");
        assert!(mpris.start(Arc::new(move |e| {
            let _ = sent.lock().unwrap().send(e);
        })));
        let owned = |bus: &mut Connection| {
            bus.call_method(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameHasOwner",
                vec![Value::str(NAME)],
                TIMEOUT,
            )
            .unwrap()[0]
                .as_bool()
                .unwrap()
        };
        assert!(owned(&mut applet));
        let get = |bus: &mut Connection, interface: &str, name: &str| {
            bus.get_property(NAME, PATH, interface, name, TIMEOUT).unwrap()
        };
        assert_eq!(get(&mut applet, "org.mpris.MediaPlayer2", "Identity").as_str(), Some("KompozR metadata test"));
        assert_eq!(get(&mut applet, "org.mpris.MediaPlayer2", "CanRaise").as_bool(), Some(true));
        assert_eq!(get(&mut applet, PLAYER, "PlaybackStatus").as_str(), Some("Stopped"));
        assert_eq!(get(&mut applet, PLAYER, "CanSeek").as_bool(), Some(true));
        let all = applet.call_method(NAME, PATH, PROPS, "GetAll", vec![Value::str(PLAYER)], TIMEOUT).unwrap();
        assert!(all[0].get("Metadata").is_some() && all[0].get("Position").is_some(), "{all:?}");

        // (the track id: Nucleus's metadata test, the Metadata property read as playerctl reads it)
        let publish = |bus: &mut Connection, m: &MediaMetadata| {
            mpris.set_metadata(m);
            get(bus, PLAYER, "Metadata")
        };
        let track =
            |v: &Value| v.get("mpris:trackid").map(|t| t.unwrap_variants().as_str().unwrap().to_string()).unwrap();
        let song = MediaMetadata {
            title: Some("Song".into()),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            duration: Some(180_000),
            ..Default::default()
        };
        let first = publish(&mut applet, &song);
        assert_eq!(first.get("xesam:title").map(|v| v.unwrap_variants().clone()), Some(Value::str("Song")));
        assert_eq!(
            first.get("xesam:artist").map(|v| v.unwrap_variants().clone()),
            Some(Value::array(Type::String, vec![Value::str("Artist")]))
        );
        assert_eq!(track(&publish(&mut applet, &song)), track(&first));
        let updated = publish(&mut applet, &MediaMetadata { duration: Some(180_001), ..song.clone() });
        assert_eq!(track(&updated), track(&first));
        assert_eq!(updated.get("mpris:length").map(|v| v.unwrap_variants().clone()), Some(Value::Int64(180_001_000)));
        let art =
            publish(&mut applet, &MediaMetadata { cover_url: Some("file:///tmp/cover.jpg".into()), ..song.clone() });
        assert_eq!(track(&art), track(&first));
        assert_eq!(
            art.get("mpris:artUrl").map(|v| v.unwrap_variants().clone()),
            Some(Value::str("file:///tmp/cover.jpg"))
        );
        for next in [
            MediaMetadata { title: Some("Next".into()), ..song.clone() },
            MediaMetadata { artist: Some("Other".into()), ..song.clone() },
            MediaMetadata { album: Some("Other".into()), ..song.clone() },
        ] {
            let before = track(&publish(&mut applet, &song));
            assert_ne!(before, track(&publish(&mut applet, &next)));
        }

        // (signals, as an applet hears them)
        applet.add_match(&MatchRule::signal().interface(PROPS).member("PropertiesChanged")).unwrap();
        applet.add_match(&MatchRule::signal().interface(PLAYER).member("Seeked")).unwrap();
        let heard = |bus: &mut Connection, want: &dyn Fn(&Message) -> bool| {
            let start = Instant::now();
            while start.elapsed() < TIMEOUT {
                if let Some(m) = bus.read(Some(Duration::from_millis(100)), None).unwrap()
                    && m.kind == MessageType::Signal
                    && want(&m)
                {
                    return m;
                }
            }
            panic!("no such signal heard");
        };
        mpris.set_playback_state(MediaPlaybackStatus::PLAYING, Some(0));
        let changed = heard(&mut applet, &|m| m.is_signal(PROPS, "PropertiesChanged"));
        assert_eq!(changed.arg(0).and_then(Value::as_str), Some(PLAYER));
        assert_eq!(
            changed.arg(1).unwrap().get("PlaybackStatus").map(|v| v.unwrap_variants().clone()),
            Some(Value::str("Playing"))
        );
        mpris.set_volume(0.5);
        let changed = heard(&mut applet, &|m| m.is_signal(PROPS, "PropertiesChanged"));
        assert_eq!(
            changed.arg(1).unwrap().get("Volume").map(|v| v.unwrap_variants().clone()),
            Some(Value::Double(0.5))
        );
        assert_eq!(get(&mut applet, PLAYER, "Volume"), Value::Double(0.5));

        // (methods: told to the app; a seek it asked for answered by the next position with Seeked)
        let call = |bus: &mut Connection, interface: &str, member: &str, args: Vec<Value>| {
            bus.call_method(NAME, PATH, interface, member, args, TIMEOUT).unwrap();
        };
        let next_event = || events.recv_timeout(TIMEOUT).expect("an event");
        call(&mut applet, PLAYER, "PlayPause", vec![]);
        assert_eq!(next_event(), MediaControlEvent::Toggle);
        for (member, event) in [
            ("Play", MediaControlEvent::Play),
            ("Pause", MediaControlEvent::Pause),
            ("Stop", MediaControlEvent::Stop),
            ("Next", MediaControlEvent::Next),
            ("Previous", MediaControlEvent::Previous),
        ] {
            call(&mut applet, PLAYER, member, vec![]);
            assert_eq!(next_event(), event);
        }
        call(&mut applet, "org.mpris.MediaPlayer2", "Raise", vec![]);
        assert_eq!(next_event(), MediaControlEvent::Raise);
        call(&mut applet, "org.mpris.MediaPlayer2", "Quit", vec![]);
        assert_eq!(next_event(), MediaControlEvent::Quit);
        call(&mut applet, PLAYER, "OpenUri", vec![Value::str("file:///tmp/a.mp3")]);
        assert_eq!(next_event(), MediaControlEvent::OpenUri { uri: "file:///tmp/a.mp3".into() });
        call(
            &mut applet,
            PROPS,
            "Set",
            vec![Value::str(PLAYER), Value::str("Volume"), Value::variant(Value::Double(0.25))],
        );
        assert_eq!(next_event(), MediaControlEvent::SetVolume { volume: 0.25 });
        call(&mut applet, PLAYER, "Seek", vec![Value::Int64(5_000_000)]);
        assert_eq!(next_event(), MediaControlEvent::SeekBy { offset_ms: 5000 });
        mpris.set_playback_state(MediaPlaybackStatus::PLAYING, Some(5_000));
        let seeked = heard(&mut applet, &|m| m.is_signal(PLAYER, "Seeked"));
        assert_eq!(seeked.arg(0).and_then(Value::as_i64), Some(5_000_000));
        let track_id = track(&get(&mut applet, PLAYER, "Metadata"));
        call(&mut applet, PLAYER, "SetPosition", vec![Value::path(track_id), Value::Int64(2_500_000)]);
        assert_eq!(next_event(), MediaControlEvent::SetPosition { position_ms: 2500 });
        let position = get(&mut applet, PLAYER, "Position").as_i64().unwrap();
        assert!((5_000_000..6_000_000).contains(&position), "{position}");
        assert!(events.try_recv().is_err(), "nothing else told");

        // (introspection, as d-feet and gdbus read it)
        let xml = applet
            .call_method(NAME, "/", "org.freedesktop.DBus.Introspectable", "Introspect", vec![], TIMEOUT)
            .unwrap();
        assert!(xml[0].as_str().unwrap().contains("<node name=\"org\"/>"));
        let xml = applet
            .call_method(NAME, PATH, "org.freedesktop.DBus.Introspectable", "Introspect", vec![], TIMEOUT)
            .unwrap();
        assert!(xml[0].as_str().unwrap().contains("org.mpris.MediaPlayer2.Player"));
        let error = applet.call_method(NAME, PATH, PLAYER, "Fly", vec![], TIMEOUT).unwrap_err();
        assert_eq!(error.remote_name(), Some("org.freedesktop.DBus.Error.UnknownMethod"));

        // (stopped: the name goes)
        mpris.stop();
        assert!(wait_for(TIMEOUT, || !owned(&mut applet)));
        // (and started again: back with what it shows)
        assert!(mpris.start(Arc::new(|_| {})));
        assert_eq!(get(&mut applet, PLAYER, "PlaybackStatus").as_str(), Some("Playing"));
        mpris.stop();
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    {
        let ok = std::panic::catch_unwind(linux::mpris_player_on_the_bus).is_ok();
        println!("{} mpris_player_on_the_bus", if ok { "ok    " } else { "FAILED" });
        if !ok {
            std::process::exit(1);
        }
    }
}
