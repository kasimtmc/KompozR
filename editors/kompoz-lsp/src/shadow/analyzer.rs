//! The shadow's rust-analyzer: one process for every shadow project (its linked projects), started when the first
//! shadow is made, its `cargo check` (flycheck: rustc's own errors) building into each package's target directory.
//! Its process is kept in a [`Slot`] the bridge takes at the server's exit: the server stops it with its own
//! rust-analyzer, against one deadline ([`crate::process::stop_all`]), whatever the worker is busy with.

use crate::json::Json;
use crate::process::Process;
use crate::rpc;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

/// What the analyzer's reader thread passes on.
pub enum Incoming {
    Message(Json),
    Closed,
}

/// Where the analyzer's process is kept: shared by the worker (which sends it messages) and the bridge (which takes
/// it at the server's exit, to stop it with the server's own rust-analyzer). Once taken it is closed: no analyzer is
/// started after.
#[derive(Default)]
pub struct Slot {
    process: Option<Process>,
    closed: bool,
}

impl Slot {
    /// Its process, taken, and the slot closed.
    pub fn take(&mut self) -> Option<Process> {
        self.closed = true;
        self.process.take()
    }

    /// Sends the process a message (none when there is none).
    pub fn send(&self, m: Json) {
        if let Some(p) = &self.process {
            p.send(m);
        }
    }
}

pub struct Analyzer {
    slot: Arc<Mutex<Slot>>,
    /// Its `initialize` answered.
    pub ready: bool,
    /// What is sent once it is.
    queue: Vec<Json>,
    pub projects: Vec<PathBuf>,
}

/// rust-analyzer's settings for the shadows.
pub fn settings(projects: &[PathBuf]) -> Json {
    let linked: Vec<Json> = projects.iter().map(|p| Json::from(p.to_string_lossy().into_owned())).collect();
    let mut s = Json::parse(
        r#"{"checkOnSave": true, "check": {"command": "check", "allTargets": true},
            "cargo": {"buildScripts": {"enable": true}}, "procMacro": {"enable": true},
            "cachePriming": {"enable": false}, "files": {"watcher": "server"},
            "diagnostics": {"enable": true, "experimental": {"enable": false}},
            "lens": {"enable": false}, "inlayHints": {"typeHints": {"enable": false}}}"#,
    )
    .unwrap_or_else(|_| Json::new_object());
    s.set("linkedProjects", Json::Array(linked));
    s
}

impl Analyzer {
    /// Starts `cmd` for the shadow `projects` (manifests); its messages to `out`. Each shadow's cargo builds into its
    /// package's target directory, which the shadow's `.cargo/config.toml` names (no `CARGO_TARGET_DIR` for them
    /// all: the packages of a multi-package session may be of workspaces building in different places).
    /// The process is kept in `slot`, spawned under its lock: none once the slot is closed.
    pub fn start(
        cmd: &Path,
        projects: Vec<PathBuf>,
        slot: Arc<Mutex<Slot>>,
        out: impl Fn(Incoming) -> bool + Send + 'static,
    ) -> Result<Analyzer, String> {
        let root = projects.first().and_then(|p| p.parent()).map(Path::to_path_buf).unwrap_or_default();
        let mut kept = slot.lock().map_err(|_| "the analyzer's slot is poisoned".to_string())?;
        if kept.closed {
            return Err("the server is exiting".into());
        }
        let mut child = Command::new(cmd)
            .current_dir(&root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{}: {e}", cmd.display()))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            return Err("no pipes".into());
        };
        std::thread::spawn(move || {
            let mut input = BufReader::new(stdout);
            while let Ok(Some(m)) = rpc::read(&mut input) {
                if !out(Incoming::Message(m)) {
                    return;
                }
            }
            out(Incoming::Closed);
        });
        let tx = rpc::writer(stdin);
        let caps = Json::parse(
            r#"{"textDocument": {"hover": {"contentFormat": ["markdown", "plaintext"]},
                                 "publishDiagnostics": {"relatedInformation": false},
                                 "synchronization": {"didSave": true}},
                "workspace": {"configuration": true, "didChangeConfiguration": {"dynamicRegistration": false}},
                "experimental": {"serverStatusNotification": true}}"#,
        )
        .unwrap_or_else(|_| Json::new_object());
        let params = Json::object([
            ("processId", (std::process::id() as i64).into()),
            ("rootUri", crate::doc::path_to_uri(&root).into()),
            ("capabilities", caps),
            ("initializationOptions", settings(&projects)),
        ]);
        let _ = tx.send(rpc::request(0, "initialize", params));
        kept.process = Some(Process::new(child, tx));
        drop(kept);
        Ok(Analyzer { slot, ready: false, queue: Vec::new(), projects })
    }

    /// Sends the process a message now (none once it is taken).
    fn post(&self, m: Json) {
        if let Ok(slot) = self.slot.lock() {
            slot.send(m);
        }
    }

    /// Its `initialize` answered: `initialized`, then what waited.
    pub fn initialized(&mut self) {
        self.ready = true;
        self.post(rpc::notification("initialized", Json::new_object()));
        for m in std::mem::take(&mut self.queue) {
            self.post(m);
        }
    }

    pub fn send(&mut self, m: Json) {
        if self.ready {
            self.post(m);
        } else {
            self.queue.push(m);
        }
    }

    /// The linked projects changed: told (it asks for its settings again).
    pub fn set_projects(&mut self, projects: Vec<PathBuf>) {
        self.projects = projects;
        let settings = settings(&self.projects);
        self.send(rpc::notification("workspace/didChangeConfiguration", Json::object([("settings", settings)])));
    }

    /// Answers its request: its settings, else nothing.
    pub fn answer(&mut self, m: &Json) {
        let result = if m["method"].str() == "workspace/configuration" {
            Json::Array(m["params"]["items"].array().iter().map(|_| settings(&self.projects)).collect())
        } else {
            Json::Null
        };
        self.post(rpc::response(m["id"].clone(), result));
    }
}
