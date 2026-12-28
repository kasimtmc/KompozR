//! (stage 20) A single instance on the headless platform: this program launches itself as the app (`KOMPOZ_HEADLESS=1`,
//! an `application { }` of no window; its renderer still starts, so without a GPU device the test is skipped unless
//! `KOMPOZ_GPU_REQUIRED=1`), twice in one group (`KOMPOZ_HEADLESS_SINGLE_INSTANCE`). The later
//! launch hands its command line and directory to the first and ends (exit code 0) before composing anything; the
//! first hears it through its `SecondInstanceHandler` and ends. A headless launch of no group in between is its own
//! (it composes and quits by its script) and the first hears nothing of it. Each wait has a deadline; a launch still
//! running past it is killed and the test fails.

use kompoz_platform::{App, AppContent};
use kompoz_runtime::{DisposableEffect, kompozable_block, on_dispose};
use kompoz_ui::single_instance::{SecondInstance, SecondInstanceHandler};
use kompoz_ui::window::{ApplicationScope, LocalWindowRegistry};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, ExitStatus};
use std::rc::Rc;
use std::time::{Duration, Instant};

kompoz_platform::link_libraries!(kompoz_single_instance);

/// The directory a launch of the app writes in (this program is the app where it is set).
const DIR: &str = "KOMPOZ_TEST_INSTANCE_DIR";
/// The app's id, the test's own (two runs of the test side by side never meet).
const ID: &str = "KOMPOZ_TEST_INSTANCE_ID";
/// How long a launch may take to get ready or to end.
const PATIENCE: Duration = Duration::from_secs(60);

/// The app: kept running with no window, `ready-<pid>` written once it composed, each later launch it hears
/// appended to `heard` (its arguments after the program's, then its directory, one a line), and the app ended.
fn app(dir: PathBuf, id: String) -> ExitCode {
    App::new("KompozR headless single instance test").id(id).single_instance(true).run_content(AppContent::Application(
        Rc::new(move |app: &ApplicationScope| {
            let (dir, app) = (dir.clone(), app.clone());
            kompozable_block!({
                let registry = LocalWindowRegistry.current().expect("the app's registry");
                let d = dir.clone();
                DisposableEffect((), move || {
                    registry.hold_keep_alive(1);
                    std::fs::write(d.join(format!("ready-{}", std::process::id())), b"").unwrap();
                    on_dispose(move || registry.release_keep_alive(1))
                });
                let (dir, app) = (dir.clone(), app.clone());
                SecondInstanceHandler(
                    on_second_instance = move |launch: SecondInstance| {
                        use std::io::Write as _;
                        let mut lines = launch.args[1..].to_vec();
                        lines.push(launch.cwd.clone());
                        let mut heard =
                            std::fs::OpenOptions::new().create(true).append(true).open(dir.join("heard")).unwrap();
                        writeln!(heard, "{}", lines.join("\n")).unwrap();
                        app.exit_application();
                    },
                );
            });
        }),
    ))
}

/// A launch of the app: its name (what it writes goes to `<name>.log`), its group (none: no group), its script, its
/// arguments after the program's, its directory.
struct Launch<'a> {
    name: &'a str,
    group: Option<&'a str>,
    script: Option<&'a str>,
    args: &'a [&'a str],
    cwd: &'a Path,
}

/// This program launched as the app, headless, as `l` says; its output in `dir/<name>.log`.
fn launch(dir: &Path, id: &str, l: Launch) -> Child {
    let Launch { name, group, script, args, cwd } = l;
    let log = std::fs::File::create(dir.join(format!("{name}.log"))).unwrap();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.stdout(log.try_clone().unwrap()).stderr(log);
    command.args(args).current_dir(cwd).env(DIR, dir).env(ID, id).env("KOMPOZ_HEADLESS", "1");
    command.env_remove("KOMPOZ_HEADLESS_SINGLE_INSTANCE").env_remove("KOMPOZ_SCRIPT");
    // (a launch's token isn't this test's to hand over)
    command.env_remove("XDG_ACTIVATION_TOKEN").env_remove("DESKTOP_STARTUP_ID");
    if let Some(group) = group {
        command.env("KOMPOZ_HEADLESS_SINGLE_INSTANCE", group);
    }
    if let Some(script) = script {
        command.env("KOMPOZ_SCRIPT", script);
    }
    command.spawn().expect("the test program launched as the app")
}

/// What launch `name` wrote.
fn log(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(format!("{name}.log"))).unwrap_or_default()
}

/// `child`'s end, within the deadline (killed past it: the test fails).
fn ended(child: &mut Child, what: &str) -> ExitStatus {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if start.elapsed() > PATIENCE {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{what} still running after {PATIENCE:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The ready files written so far: the launches that composed.
fn ready(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("ready-"))
        .collect();
    names.sort();
    names
}

fn a_later_headless_launch_hands_over_to_the_first() {
    let dir = std::env::temp_dir().join(format!("kompoz-headless-instance-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // (its real path, as the launch's directory is read back: macOS's temporary directory is behind a link; Windows'
    // canonical paths are verbatim ones, which a process's directory isn't)
    #[cfg(not(windows))]
    let dir = dir.canonicalize().unwrap();
    let id = format!("dev.kompozr.test.headless{}", std::process::id());
    let group = Some("handover");
    kompoz_test_runner::step("the first launch getting ready");
    let mut first = launch(&dir, &id, Launch { name: "first", group, script: None, args: &[], cwd: &dir });
    let start = Instant::now();
    let first_ready = format!("ready-{}", first.id());
    while !ready(&dir).contains(&first_ready) {
        if let Some(status) = first.try_wait().unwrap() {
            // (the app's renderer starts with it, a window or none: without a GPU device the test is skipped, unless
            // KOMPOZ_GPU_REQUIRED=1, as KompozR's other GPU tests are)
            let said = log(&dir, "first");
            let required = std::env::var_os("KOMPOZ_GPU_REQUIRED").is_some_and(|v| v == "1");
            if said.contains("No graphics device could be started") && !required {
                println!("skipped: no GPU device for the app\n{said}");
                let _ = std::fs::remove_dir_all(&dir);
                return;
            }
            panic!("the first launch ended before it was ready: {status}\n{said}");
        }
        if start.elapsed() > PATIENCE {
            let _ = first.kill();
            let _ = first.wait();
            panic!("the first launch not ready after {PATIENCE:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // A headless run of no group: its own, as before (it composes, and quits by its script).
    kompoz_test_runner::step("a launch of no group");
    let alone = Launch { name: "alone", group: None, script: Some("wait 2; quit"), args: &["alone"], cwd: &dir };
    let mut alone = launch(&dir, &id, alone);
    let alone_ready = format!("ready-{}", alone.id());
    let status = ended(&mut alone, "the launch of no group");
    assert!(status.success(), "the launch of no group ran as its own app: {status}\n{}", log(&dir, "alone"));
    assert!(ready(&dir).contains(&alone_ready), "the launch of no group composed (it wasn't handed over)");
    // The later launch of the group: handed over, nothing composed.
    kompoz_test_runner::step("the later launch handing over");
    let cwd = dir.join("elsewhere");
    std::fs::create_dir_all(&cwd).unwrap();
    let args = ["kompoz://item/42", "a b.txt"];
    let mut later = launch(&dir, &id, Launch { name: "later", group, script: None, args: &args, cwd: &cwd });
    let later_ready = format!("ready-{}", later.id());
    let status = ended(&mut later, "the later launch");
    assert!(status.success(), "the later launch ended with 0: {status}\n{}", log(&dir, "later"));
    kompoz_test_runner::step("the first launch hearing it");
    let status = ended(&mut first, "the first launch (it ends as it hears the later one)");
    assert!(status.success(), "the first launch ended with 0: {status}\n{}", log(&dir, "first"));
    assert!(!ready(&dir).contains(&later_ready), "the later launch composed nothing");
    let heard = std::fs::read_to_string(dir.join("heard")).expect("the first launch heard one");
    let cwd = cwd.to_string_lossy();
    assert_eq!(
        heard,
        format!("kompoz://item/42\na b.txt\n{cwd}\n"),
        "the later launch's arguments and directory, once"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn main() -> ExitCode {
    // (launched by the test as the app)
    if let (Some(dir), Some(id)) = (std::env::var_os(DIR), std::env::var(ID).ok()) {
        return app(PathBuf::from(dir), id);
    }
    kompoz_test_runner::run(&[(
        "a_later_headless_launch_hands_over_to_the_first",
        a_later_headless_launch_hands_over_to_the_first,
    )]);
    ExitCode::SUCCESS
}
