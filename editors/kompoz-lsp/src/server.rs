//! The server: the editor on stdin/stdout, rust-analyzer (the toolchain's) as a child behind it.
//!
//! A `.rs` file goes to rust-analyzer as it is — it reads the Rust around the Kotlin itself, and expands `kompoz!`
//! with the macro as rustc does —, a `.kr` file never does (it isn't Rust). Inside the Kotlin (a `kompoz!` block, a
//! `.kr` file) the server answers from the generator's translation of it ([`crate::kotlin`]): its diagnostics,
//! semantic tokens, completion, hover, definition, highlights, document symbols; formatting there is refused (there
//! is no Kotlin formatter: rustfmt's edits touching the Kotlin are dropped, a range or a keystroke in it gets none).
//! Everywhere else rust-analyzer answers, and what it answers about a document with Kotlin is kept off the Kotlin
//! (its tokens, hints, symbols, edits and diagnostics there are of the macro's expansion).
//!
//! rust-analyzer is started when it is first needed (a Rust document opened, a workspace symbol asked for), once: it
//! is a big process. The server answers `initialize` itself, with rust-analyzer 1.99's capabilities (as the editor's
//! capabilities make them) and one semantic tokens legend for both. Positions are UTF-16 (LSP's default) on both
//! sides. Without rust-analyzer (not installed, `--no-rust-analyzer`, or gone) the Kotlin's answers remain.
//!
//! (stage 20) A `Cargo.toml` is the server's alone: the compatibility of its KompozR libraries with the app's core as
//! diagnostics on its dependency lines, with quick fixes ([`crate::compat`]); the app is read offline, on a thread,
//! when the manifest is opened and when a document is saved.
//!
//! Translations run a moment after the last change (or at once when a request needs them); a document's change
//! makes the open documents of its crate due too (its declarations are their module table's).
//!
//! `shutdown` is answered at once: rust-analyzer (and the shadow's) is told, nothing is waited for; every request
//! after it but `exit` is refused (`InvalidRequest`), notifications are dropped, and no rust-analyzer is started
//! again. At `exit` (or the editor's stream's end, or the server dropped) both rust-analyzers are told `exit`, waited
//! for until one deadline ([`crate::process::EXIT_GRACE`]), killed if still running then, and the shadow's worker is
//! waited for until the same deadline: the server is gone before an editor gives up on it.

use crate::bridge::{Bridge, Reply};
use crate::doc::{Doc, Lang};
use crate::json::Json;
use crate::process::{self, Process};
use crate::{compat, kotlin, rpc, tokens, workspace};
use kompoz_api_index::compat::graph;
use std::collections::HashMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// LSP's error code for a request the server can't take now (after `shutdown`).
const INVALID_REQUEST: i64 = -32600;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// How the server runs.
#[derive(Clone, Debug)]
pub struct Config {
    /// rust-analyzer's command (`None`: none, the Kotlin's answers alone).
    pub rust_analyzer: Option<PathBuf>,
    /// Its arguments.
    pub analyzer_args: Vec<String>,
    /// How long after the last change the Kotlin is translated.
    pub delay: Duration,
    /// The shadow-project bridge's rust-analyzer ([`crate::shadow`]; `None`: no bridge).
    pub shadow: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            rust_analyzer: Some("rust-analyzer".into()),
            analyzer_args: Vec::new(),
            delay: Duration::from_millis(200),
            shadow: None,
        }
    }
}

/// What the server's loop handles.
pub enum Event {
    /// A message from the editor.
    Editor(Json),
    /// The editor's stream ended.
    EditorClosed,
    /// A message from rust-analyzer.
    Analyzer(Json),
    /// rust-analyzer's stream ended (it exited).
    AnalyzerClosed,
    /// Work for the server's thread (a [`Bridge`]'s, coming back).
    Call(Box<dyn FnOnce(&mut Server) + Send>),
}

/// What became of a request the server sent rust-analyzer.
enum Pending {
    /// The editor's, forwarded: its id, method, document.
    Editor { id: Json, method: String, uri: String },
    /// The server's own: what to do with the result (`None` on an error).
    Own(Box<dyn FnOnce(&mut Server, Option<Json>)>),
}

enum Analyzer {
    /// Not started yet.
    Idle,
    /// Started, its `initialize` not answered yet: what is to be sent after it.
    Starting {
        child: Child,
        tx: Sender<Json>,
        queue: Vec<Json>,
    },
    Ready {
        child: Child,
        tx: Sender<Json>,
    },
    /// None (not configured, failed to start, or exited).
    Gone,
}

pub struct Server {
    config: Config,
    events: Sender<Event>,
    editor: Sender<Json>,
    docs: HashMap<String, Doc>,
    /// The editor's `initialize` parameters (rust-analyzer gets them too).
    init: Json,
    analyzer: Analyzer,
    /// rust-analyzer's semantic tokens legend.
    analyzer_legend: Json,
    next_id: i64,
    pending: HashMap<i64, Pending>,
    /// rust-analyzer's requests to the editor, by the id the editor sees: their own id.
    analyzer_requests: HashMap<String, Json>,
    shut_down: bool,
    /// Its children stopped (at `exit`, the editor's stream's end, or dropped): done once.
    closed: bool,
    /// When the due translations run.
    due: Option<Instant>,
    bridge: Option<Box<dyn Bridge>>,
    /// (stage 16 T1) The editor shows previews (`initializationOptions.previews`): a saved source's are drawn.
    previews: bool,
    /// The source whose previews are being drawn, and those to draw after it (each once).
    rendering: Option<String>,
    render_queue: Vec<String>,
    /// (stage 20) The crates each package depends on, by its directory (completion ranks their names first; none:
    /// cargo's resolve couldn't be read).
    deps: HashMap<PathBuf, Option<Arc<std::collections::HashSet<String>>>>,
    /// (stage 20) What is known of the app of each open `Cargo.toml` (by its path), read offline on a thread of its
    /// own when it is opened and when a document is saved ([`graph::load`]): its compatibility warnings' facts.
    apps: HashMap<PathBuf, Arc<graph::App>>,
    /// The manifests whose app is being read; true: to be read again after (saved meanwhile).
    loading: HashMap<PathBuf, bool>,
}

/// Runs the server on stdin/stdout until the editor's `exit`; the process's exit code.
pub fn run(config: Config) -> i32 {
    let (tx, rx) = mpsc::channel();
    let reader = tx.clone();
    std::thread::spawn(move || {
        let mut input = BufReader::new(std::io::stdin().lock());
        while let Ok(Some(m)) = rpc::read(&mut input) {
            if reader.send(Event::Editor(m)).is_err() {
                return;
            }
        }
        let _ = reader.send(Event::EditorClosed);
    });
    let editor = rpc::writer(std::io::stdout());
    let shadow = config.shadow.clone();
    let mut server = Server::new(config, tx, editor);
    if let Some(analyzer) = shadow {
        server.set_bridge(Box::new(crate::shadow::ShadowBridge::new(analyzer)));
    }
    server.run(rx)
}

impl Server {
    pub fn new(config: Config, events: Sender<Event>, editor: Sender<Json>) -> Server {
        let analyzer = if config.rust_analyzer.is_some() { Analyzer::Idle } else { Analyzer::Gone };
        Server {
            config,
            events,
            editor,
            docs: HashMap::new(),
            init: Json::Null,
            analyzer,
            analyzer_legend: Json::Null,
            next_id: 1,
            pending: HashMap::new(),
            analyzer_requests: HashMap::new(),
            shut_down: false,
            closed: false,
            due: None,
            bridge: None,
            previews: false,
            rendering: None,
            render_queue: Vec::new(),
            deps: HashMap::new(),
            apps: HashMap::new(),
            loading: HashMap::new(),
        }
    }

    /// Installs the second source of facts about the Kotlin (see [`crate::bridge`]).
    pub fn set_bridge(&mut self, bridge: Box<dyn Bridge>) {
        self.bridge = Some(bridge);
    }

    /// The open documents, by URI.
    pub fn docs(&self) -> &HashMap<String, Doc> {
        &self.docs
    }

    /// Handles events until the editor's `exit` (or its stream's end).
    pub fn run(&mut self, rx: Receiver<Event>) -> i32 {
        loop {
            let event = match self.due {
                Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                    Ok(e) => e,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        self.translate_due();
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return 1,
                },
                None => match rx.recv() {
                    Ok(e) => e,
                    Err(_) => return 1,
                },
            };
            match event {
                Event::Editor(m) => {
                    if let Some(code) = self.on_editor(m) {
                        return code;
                    }
                }
                Event::EditorClosed => {
                    self.close();
                    return 1;
                }
                Event::Analyzer(m) => self.on_analyzer(m),
                Event::AnalyzerClosed => self.analyzer_gone(),
                Event::Call(f) => f(self),
            }
        }
    }

    fn to_editor(&self, m: Json) {
        let _ = self.editor.send(m);
    }

    fn respond(&self, id: &Json, result: Json) {
        self.to_editor(rpc::response(id.clone(), result));
    }

    // ---- rust-analyzer ---------------------------------------------------------------------------------------

    /// Whether there is (or will be) a rust-analyzer: started now when it wasn't yet (never after `shutdown`).
    fn analyzer_available(&mut self) -> bool {
        if matches!(self.analyzer, Analyzer::Idle) && !self.shut_down && !self.closed {
            self.start_analyzer();
        }
        matches!(self.analyzer, Analyzer::Starting { .. } | Analyzer::Ready { .. })
    }

    fn start_analyzer(&mut self) {
        let Some(cmd) = self.config.rust_analyzer.clone() else {
            self.analyzer = Analyzer::Gone;
            return;
        };
        let child = Command::new(&cmd)
            .args(&self.config.analyzer_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                eprintln!("kompoz-lsp: no rust-analyzer ({}: {e}): the Kotlin's answers only", cmd.display());
                self.analyzer = Analyzer::Gone;
                return;
            }
        };
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            self.analyzer = Analyzer::Gone;
            return;
        };
        let tx = rpc::writer(stdin);
        let events = self.events.clone();
        std::thread::spawn(move || {
            let mut input = BufReader::new(stdout);
            while let Ok(Some(m)) = rpc::read(&mut input) {
                if events.send(Event::Analyzer(m)).is_err() {
                    return;
                }
            }
            let _ = events.send(Event::AnalyzerClosed);
        });
        // (the editor's parameters, positions in UTF-16, diagnostics pushed: the server merges them with its own)
        let mut params = self.init.clone();
        if params.is_null() {
            params = Json::object([("processId", Json::Null), ("capabilities", Json::new_object())]);
        }
        let caps = params.entry("capabilities");
        caps.entry("general").remove("positionEncodings");
        caps.remove("offsetEncoding");
        caps.entry("textDocument").remove("diagnostic");
        let id = self.take_id();
        let _ = tx.send(rpc::request(id, "initialize", params));
        self.pending.insert(
            id,
            Pending::Own(Box::new(|s, result| {
                let Some(result) = result else {
                    eprintln!("kompoz-lsp: rust-analyzer refused to initialize");
                    s.stop_analyzer();
                    return;
                };
                s.analyzer_legend = result["capabilities"]["semanticTokensProvider"]["legend"].clone();
                if let Analyzer::Starting { child, tx, queue } = std::mem::replace(&mut s.analyzer, Analyzer::Gone) {
                    let _ = tx.send(rpc::notification("initialized", Json::new_object()));
                    for m in queue {
                        let _ = tx.send(m);
                    }
                    s.analyzer = Analyzer::Ready { child, tx };
                }
            })),
        );
        self.analyzer = Analyzer::Starting { child, tx, queue: Vec::new() };
    }

    fn take_id(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id
    }

    /// Sends rust-analyzer a message (queued while it initializes); false when there is none.
    fn send_analyzer(&mut self, m: Json) -> bool {
        if !self.analyzer_available() {
            return false;
        }
        match &mut self.analyzer {
            Analyzer::Starting { queue, .. } => queue.push(m),
            Analyzer::Ready { tx, .. } => {
                let _ = tx.send(m);
            }
            _ => return false,
        }
        true
    }

    /// Sends rust-analyzer a request of the server's own; `then` gets its result (`None`: an error, or no
    /// rust-analyzer).
    fn analyzer_request(&mut self, method: &str, params: Json, then: impl FnOnce(&mut Server, Option<Json>) + 'static) {
        let id = self.take_id();
        if self.send_analyzer(rpc::request(id, method, params)) {
            self.pending.insert(id, Pending::Own(Box::new(then)));
        } else {
            then(self, None);
        }
    }

    /// Forwards the editor's request to rust-analyzer (its answer comes back through [`Server::answered`]), or
    /// answers it with nothing when there is none.
    fn forward_request(&mut self, mut m: Json, uri: &str) {
        let id = m["id"].clone();
        let method = m["method"].str().to_string();
        let own = self.take_id();
        m.set("id", own);
        if self.send_analyzer(m) {
            self.pending.insert(own, Pending::Editor { id, method, uri: uri.to_string() });
        } else {
            // (the Kotlin's part of the answer alone)
            let r = self.off_kotlin(&method, uri, empty_result(&method));
            self.respond(&id, r);
        }
    }

    /// rust-analyzer's process, taken (none after).
    fn take_analyzer(&mut self) -> Option<Process> {
        match std::mem::replace(&mut self.analyzer, Analyzer::Gone) {
            Analyzer::Starting { child, tx, .. } | Analyzer::Ready { child, tx } => Some(Process::new(child, tx)),
            _ => None,
        }
    }

    fn stop_analyzer(&mut self) {
        let procs: Vec<Process> = self.take_analyzer().into_iter().collect();
        process::stop_all(procs, Instant::now() + process::EXIT_GRACE);
    }

    /// The editor shuts the server down: rust-analyzer and the bridge told, nothing waited for (rust-analyzer's
    /// answer is dropped: no request of the server's waits on it).
    fn shutdown(&mut self) {
        self.shut_down = true;
        self.due = None;
        if let Some(b) = self.bridge.as_mut() {
            b.shutdown();
        }
        let id = self.take_id();
        if let Analyzer::Starting { tx, .. } | Analyzer::Ready { tx, .. } = &self.analyzer {
            // (straight to it, past a queue waiting for its `initialize`)
            let _ = tx.send(rpc::request(id, "shutdown", Json::Null));
        }
    }

    /// The server's children stopped, once: both rust-analyzers told `exit` and waited for until one deadline
    /// (killed after it), the bridge's threads waited for until the same deadline.
    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        let deadline = Instant::now() + process::EXIT_GRACE;
        let mut procs: Vec<Process> = self.take_analyzer().into_iter().collect();
        if let Some(b) = self.bridge.as_mut() {
            if !self.shut_down {
                b.shutdown();
            }
            procs.extend(b.processes());
        }
        process::stop_all(procs, deadline);
        if let Some(b) = self.bridge.as_mut() {
            b.join(deadline);
        }
    }

    /// rust-analyzer exited: its pending requests answered with nothing, its diagnostics gone.
    fn analyzer_gone(&mut self) {
        if let Analyzer::Starting { mut child, .. } | Analyzer::Ready { mut child, .. } =
            std::mem::replace(&mut self.analyzer, Analyzer::Gone)
        {
            let _ = child.wait();
            if !self.shut_down {
                eprintln!("kompoz-lsp: rust-analyzer exited: the Kotlin's answers only");
            }
        }
        let pending: Vec<Pending> = self.pending.drain().map(|(_, p)| p).collect();
        for p in pending {
            match p {
                Pending::Editor { id, method, .. } => self.respond(&id, empty_result(&method)),
                Pending::Own(f) => f(self, None),
            }
        }
        let uris: Vec<String> = self.docs.keys().cloned().collect();
        for u in uris {
            if let Some(d) = self.docs.get_mut(&u) {
                d.analyzer_diagnostics = Json::Array(Vec::new());
                d.in_analyzer = false;
            }
            self.publish(&u);
        }
    }

    fn on_analyzer(&mut self, m: Json) {
        let method = m["method"].str().to_string();
        if method.is_empty() {
            // (an answer)
            let Some(id) = m["id"].as_i64() else { return };
            let Some(p) = self.pending.remove(&id) else { return };
            let result = if m.has("error") { None } else { Some(m["result"].clone()) };
            match p {
                Pending::Editor { id, method, uri } => match result {
                    Some(r) => {
                        let r = self.off_kotlin(&method, &uri, r);
                        self.respond(&id, r);
                    }
                    None => {
                        let mut m = m;
                        m.set("id", id);
                        self.to_editor(m);
                    }
                },
                Pending::Own(f) => f(self, result),
            }
            return;
        }
        if m.has("id") {
            // (rust-analyzer's request: the editor's to answer, under an id of the server's)
            let own = format!("kompoz-ra-{}", self.take_id());
            self.analyzer_requests.insert(Json::from(own.as_str()).dump(), m["id"].clone());
            let mut m = m;
            m.set("id", own);
            self.to_editor(m);
            return;
        }
        if method == "textDocument/publishDiagnostics" {
            let uri = m["params"]["uri"].str().to_string();
            if let Some(d) = self.docs.get_mut(&uri)
                && d.lang != Lang::Kotlin
            {
                d.analyzer_diagnostics = m["params"]["diagnostics"].clone();
                self.publish(&uri);
                return;
            }
        }
        self.to_editor(m);
    }

    // ---- The editor ------------------------------------------------------------------------------------------

    /// Handles the editor's message; `Some(code)` to exit with.
    fn on_editor(&mut self, m: Json) -> Option<i32> {
        let method = m["method"].str().to_string();
        if self.shut_down && method != "exit" {
            // (LSP: after `shutdown` only `exit`; a request is refused, anything else dropped)
            if !method.is_empty() && m.has("id") {
                self.to_editor(rpc::error(m["id"].clone(), INVALID_REQUEST, "the server is shut down"));
            }
            return None;
        }
        if method.is_empty() {
            // (an answer to rust-analyzer's request)
            if let Some(id) = self.analyzer_requests.remove(&m["id"].dump()) {
                let mut m = m;
                m.set("id", id);
                self.send_analyzer(m);
            }
            return None;
        }
        let is_request = m.has("id");
        match method.as_str() {
            "initialize" => {
                self.init = m["params"].clone();
                install_index(&self.init);
                self.previews = self.init["initializationOptions"]["previews"].as_bool() == Some(true);
                let caps = capabilities(&self.init);
                self.respond(
                    &m["id"],
                    Json::object([
                        ("capabilities", caps),
                        (
                            "serverInfo",
                            Json::object([
                                ("name", "kompoz-lsp".into()),
                                ("version", env!("CARGO_PKG_VERSION").into()),
                            ]),
                        ),
                    ]),
                );
            }
            "initialized" => {}
            "shutdown" => {
                self.shutdown();
                self.respond(&m["id"], Json::Null);
            }
            "exit" => {
                self.close();
                return Some(if self.shut_down { 0 } else { 1 });
            }
            "$/cancelRequest" => {
                let target = m["params"]["id"].clone();
                let own = self.pending.iter().find_map(|(own, p)| match p {
                    Pending::Editor { id, .. } if *id == target => Some(*own),
                    _ => None,
                });
                if let Some(own) = own {
                    self.send_analyzer(rpc::notification("$/cancelRequest", Json::object([("id", own.into())])));
                }
            }
            "textDocument/didOpen" => self.did_open(m),
            "textDocument/didChange" => self.did_change(m),
            "textDocument/didClose" => self.did_close(m),
            "textDocument/didSave" => {
                let uri = m["params"]["textDocument"]["uri"].str().to_string();
                if self.docs.get(&uri).is_some_and(|d| d.in_analyzer) {
                    self.send_analyzer(m);
                }
                // (another source of the crate saved: the open documents' Kotlin again)
                for d in self.docs.values_mut() {
                    if d.has_kotlin() {
                        d.dirty = true;
                    }
                }
                self.schedule();
                // (a manifest, or a build since, may have changed what cargo resolves: the open manifests' apps again)
                self.manifests_due();
                if self.previews {
                    self.previews_saved(&uri);
                }
            }
            // (stage 16 T1) A source's previews drawn now (the panel's refresh): told with `kompoz/previews`.
            "kompoz/renderPreviews" => {
                let uri = m["params"]["uri"].str().to_string();
                self.render_previews(uri);
                if is_request {
                    self.respond(&m["id"], Json::Null);
                }
            }
            "workspace/symbol" => self.workspace_symbol(m),
            _ if method.starts_with("textDocument/") || method == "completionItem/resolve" => {
                self.document_request(m, &method, is_request)
            }
            _ => {
                if is_request {
                    let uri = String::new();
                    self.forward_request(m, &uri);
                } else {
                    self.send_analyzer(m);
                }
            }
        }
        None
    }

    /// A saved source's previews drawn, if it may have some; else the editor told it has none.
    fn previews_saved(&mut self, uri: &str) {
        let text = match self.docs.get(uri) {
            Some(d) => d.text.clone(),
            None => crate::doc::uri_to_path(uri).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default(),
        };
        if crate::preview::may_have_previews(&text) {
            self.render_previews(uri.to_string());
        } else {
            let params = crate::preview::notification(
                uri,
                &Ok(crate::preview::Previews { program: PathBuf::new(), previews: Vec::new() }),
            );
            self.to_editor(rpc::notification("kompoz/previews", params));
        }
    }

    /// `uri`'s previews drawn on a thread of their own (after the one being drawn: one source at a time).
    fn render_previews(&mut self, uri: String) {
        if self.rendering.is_some() {
            if !self.render_queue.contains(&uri) {
                self.render_queue.push(uri);
            }
            return;
        }
        let Some(path) = crate::doc::uri_to_path(&uri) else { return };
        self.rendering = Some(uri.clone());
        self.to_editor(rpc::notification(
            "kompoz/previews",
            Json::object([("uri", uri.as_str().into()), ("state", "rendering".into())]),
        ));
        let events = self.events.clone();
        std::thread::spawn(move || {
            let result = crate::preview::render(&path, None);
            let params = crate::preview::notification(&uri, &result);
            let _ = events.send(Event::Call(Box::new(move |s: &mut Server| {
                s.to_editor(rpc::notification("kompoz/previews", params));
                s.rendering = None;
                if !s.render_queue.is_empty() {
                    let next = s.render_queue.remove(0);
                    s.render_previews(next);
                }
            })));
        });
    }

    fn did_open(&mut self, m: Json) {
        let td = &m["params"]["textDocument"];
        let uri = td["uri"].str().to_string();
        let mut doc = Doc::new(&uri, td["text"].str().to_string(), td["version"].int());
        if doc.lang == Lang::Manifest {
            // (the server's alone: its dependencies' compatibility)
            self.docs.insert(uri, doc);
            self.manifests_due();
            self.manifests_changed();
            return;
        }
        // (a TOML file that isn't a manifest is nobody's: an editor may give the server every one of them)
        let nobodys = doc.path.as_ref().and_then(|p| p.extension()).is_some_and(|e| e == "toml");
        if doc.lang != Lang::Kotlin && !nobodys {
            let mut m = m.clone();
            if doc.lang == Lang::Rust {
                m.entry("params").entry("textDocument").set("languageId", "rust");
            }
            doc.in_analyzer = self.send_analyzer(m);
        }
        let kotlin = doc.has_kotlin();
        let manifest = doc.manifest.clone();
        self.docs.insert(uri.clone(), doc);
        if kotlin {
            self.crate_due(manifest.as_deref());
        }
    }

    fn did_change(&mut self, m: Json) {
        let uri = m["params"]["textDocument"]["uri"].str().to_string();
        let Some(doc) = self.docs.get_mut(&uri) else { return };
        let had = doc.has_kotlin();
        for change in m["params"]["contentChanges"].array() {
            crate::text::apply_change(&mut doc.text, change);
        }
        doc.version = m["params"]["textDocument"]["version"].as_i64().unwrap_or(doc.version + 1);
        doc.refresh();
        if doc.lang == Lang::Manifest {
            // (a member's lines take their versions from the workspace's root: every open manifest again)
            self.manifests_changed();
            return;
        }
        let (kotlin, manifest, forward) = (doc.has_kotlin(), doc.manifest.clone(), doc.in_analyzer);
        if forward {
            self.send_analyzer(m);
        }
        if had || kotlin {
            self.crate_due(manifest.as_deref());
        }
    }

    fn did_close(&mut self, m: Json) {
        let uri = m["params"]["textDocument"]["uri"].str().to_string();
        let Some(doc) = self.docs.remove(&uri) else { return };
        if doc.in_analyzer {
            self.send_analyzer(m);
        }
        if doc.has_kotlin() || matches!(doc.lang, Lang::Kotlin | Lang::Manifest) {
            self.to_editor(rpc::notification(
                "textDocument/publishDiagnostics",
                Json::object([("uri", uri.into()), ("diagnostics", Json::Array(Vec::new()))]),
            ));
            self.crate_due(doc.manifest.as_deref());
        }
    }

    /// The open documents with Kotlin of a crate (`manifest`'s package) due for translation.
    fn crate_due(&mut self, manifest: Option<&Path>) {
        for d in self.docs.values_mut() {
            if d.has_kotlin() && d.manifest.as_deref() == manifest {
                d.dirty = true;
            }
        }
        self.schedule();
    }

    fn schedule(&mut self) {
        if !self.shut_down && self.docs.values().any(|d| d.dirty) {
            self.due = Some(Instant::now() + self.config.delay);
        }
    }

    /// The module table a document's Kotlin is translated with: its crate's, with the open documents' Kotlin.
    fn table_for(&self, uri: &str) -> Option<Arc<kompoz_kotlin::module::ModuleTable>> {
        let doc = self.docs.get(uri)?;
        let (manifest, path) = (doc.manifest.as_deref()?, doc.path.as_deref()?);
        let table = workspace::table_for(manifest, path);
        let mut open = HashMap::new();
        for d in self.docs.values() {
            let (Some(p), Some(m)) = (d.path.as_deref(), d.manifest.as_deref()) else { continue };
            if m != manifest || d.lang == Lang::Other {
                continue;
            }
            let blocks = (0..d.regions.len()).map(|i| (d.kotlin(i).to_string(), d.regions[i].base)).collect();
            open.insert(workspace::key(p), workspace::OpenSource { kt_file: d.lang == Lang::Kotlin, blocks });
        }
        Some(Arc::new(workspace::with_open(&table, &open)))
    }

    /// Translates a document's Kotlin now (when it is due) and publishes its diagnostics.
    fn ensure_translated(&mut self, uri: &str) {
        let Some(d) = self.docs.get_mut(uri) else { return };
        if !d.dirty {
            return;
        }
        if !d.has_kotlin() && d.translated.is_empty() {
            // (a Rust document without Kotlin, then and now: nothing to translate or publish)
            d.dirty = false;
            return;
        }
        let table = self.table_for(uri);
        if let Some(d) = self.docs.get_mut(uri) {
            d.translate(table);
        }
        self.publish(uri);
    }

    fn translate_due(&mut self) {
        self.due = None;
        let uris: Vec<String> = self.docs.iter().filter(|(_, d)| d.dirty).map(|(u, _)| u.clone()).collect();
        for u in &uris {
            self.ensure_translated(u);
        }
        if let Some(mut b) = self.bridge.take() {
            b.translated(&self.docs, &self.events);
            self.bridge = Some(b);
        }
    }

    /// Publishes a document's diagnostics: rust-analyzer's off the Kotlin, the generator's, the bridge's.
    pub fn publish(&mut self, uri: &str) {
        let Some(d) = self.docs.get(uri) else { return };
        if d.lang == Lang::Manifest {
            let diagnostics = self.manifest_said(uri, None);
            self.to_editor(rpc::notification(
                "textDocument/publishDiagnostics",
                Json::object([("uri", uri.into()), ("version", d.version.into()), ("diagnostics", diagnostics)]),
            ));
            return;
        }
        let all = self.said_of(uri);
        self.to_editor(rpc::notification(
            "textDocument/publishDiagnostics",
            Json::object([("uri", uri.into()), ("version", d.version.into()), ("diagnostics", Json::Array(all))]),
        ));
    }

    /// The diagnostics of a source as the editor is told them: rust-analyzer's off the Kotlin, the generator's,
    /// the shadow project's rustc's, each once; one that says a library is missing with its code
    /// ([`crate::library`]).
    fn said_of(&self, uri: &str) -> Vec<Json> {
        let Some(d) = self.docs.get(uri) else { return Vec::new() };
        let mut all: Vec<Json> = Vec::new();
        for x in d.analyzer_diagnostics.array() {
            if !d.has_kotlin() || !d.position_in_kotlin(&x["range"]["start"]) {
                all.push(x.clone());
            }
        }
        all.extend(d.kotlin_diagnostics());
        if let Some(b) = &self.bridge {
            all.extend(b.diagnostics(uri));
        }
        let mut seen = std::collections::HashSet::new();
        all.retain(|x| seen.insert(x["range"].dump() + x["message"].str()));
        all.iter_mut().for_each(crate::library::mark);
        all
    }

    /// (stage 20) The quick fixes of the diagnostics in `range` that say a library is missing: one for each
    /// library, editing the Cargo.toml of the source's package as `kompoz add` does. What is known of the app's
    /// KompozR is read (offline) where the fix needs it — crates to add, not a feature — and isn't known yet.
    fn library_actions(&mut self, uri: &str, range: &Json) -> Vec<Json> {
        let place = |p: &Json| (p["line"].int(), p["character"].int());
        let (from, to) = (place(&range["start"]), place(&range["end"]));
        let mut needs: Vec<(kompoz_api_index::add::Needed, Vec<Json>)> = Vec::new();
        for d in self.said_of(uri) {
            if place(&d["range"]["start"]) > to || from > place(&d["range"]["end"]) {
                continue;
            }
            let Some(needed) = crate::library::needed(&d) else { continue };
            let same = |n: &kompoz_api_index::add::Needed| n.library == needed.library && n.feature == needed.feature;
            match needs.iter_mut().find(|(n, _)| same(n)) {
                Some((_, of)) => of.push(d),
                None => needs.push((needed, vec![d])),
            }
        }
        let Some(dir) = self.docs.get(uri).and_then(|d| d.manifest.clone()).filter(|_| !needs.is_empty()) else {
            return Vec::new();
        };
        let manifest = dir.join("Cargo.toml");
        let text = self.open_manifest(&manifest).or_else(|| std::fs::read_to_string(&manifest).ok());
        let Some(text) = text else { return Vec::new() };
        let manifest_uri = crate::doc::path_to_uri(&manifest);
        let mut actions = Vec::new();
        for (needed, diagnostics) in needs {
            let fix = |app: Option<&graph::App>| {
                crate::library::action(&needed, &diagnostics, &manifest_uri, &text, &dir, app)
            };
            let mut action = fix(self.apps.get(&manifest).map(Arc::as_ref));
            if action.is_err() && !self.apps.contains_key(&manifest) {
                self.apps.insert(manifest.clone(), Arc::new(graph::load(&manifest)));
                action = fix(self.apps.get(&manifest).map(Arc::as_ref));
            }
            match action {
                Ok(action) => actions.extend(action),
                Err(why) => eprintln!("kompoz-lsp: {}: `{}` isn't added: {why}", manifest.display(), needed.library),
            }
        }
        actions
    }

    // ---- Manifests (stage 20) --------------------------------------------------------------------------------

    /// The text of the manifest at `path` where the editor has it open.
    fn open_manifest(&self, path: &Path) -> Option<String> {
        let open = |d: &&Doc| d.lang == Lang::Manifest && d.path.as_deref() == Some(path);
        self.docs.values().find(open).map(|d| d.text.clone())
    }

    /// The open manifests that name KompozR (theirs, or their workspace's root): their paths.
    fn manifests(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for d in self.docs.values().filter(|d| d.lang == Lang::Manifest) {
            let Some(path) = d.path.clone() else { continue };
            let root = compat::root_of(&path, &d.text, |p| self.open_manifest(p));
            if compat::names_kompozr(&d.text, root.as_ref().map(|r| r.1.as_str())) && !out.contains(&path) {
                out.push(path);
            }
        }
        out
    }

    /// The open manifests' apps read again (each on a thread of its own, one reading of an app at a time), their
    /// diagnostics published as each is read.
    fn manifests_due(&mut self) {
        for path in self.manifests() {
            if let Some(again) = self.loading.get_mut(&path) {
                *again = true;
                continue;
            }
            self.loading.insert(path.clone(), false);
            let events = self.events.clone();
            std::thread::spawn(move || {
                let app = graph::load(&path);
                let _ = events.send(Event::Call(Box::new(move |s: &mut Server| s.app_read(path, app))));
            });
        }
    }

    fn app_read(&mut self, path: PathBuf, app: graph::App) {
        if app.core.is_none() && !self.apps.get(&path).is_some_and(|known| known.core.is_none()) {
            // (said once: before an app's first build nothing is known of its KompozR)
            let why = app.notes.first().and_then(|n| n.lines().next()).unwrap_or("no KompozR core in its graph");
            let message = format!(
                "kompoz-lsp: {}: the compatibility of its KompozR libraries isn't checked until cargo has resolved \
                 the app once (a build writes Cargo.lock and fetches its packages): {why}",
                path.display()
            );
            self.to_editor(rpc::notification(
                "window/logMessage",
                Json::object([("type", 3.into()), ("message", message.into())]),
            ));
        }
        self.apps.insert(path.clone(), Arc::new(app));
        if self.loading.remove(&path) == Some(true) {
            self.manifests_due();
        }
        self.manifests_changed();
    }

    /// Every open manifest's diagnostics published; one that names KompozR and whose app isn't known yet read.
    fn manifests_changed(&mut self) {
        let unread = |path: &PathBuf| !self.apps.contains_key(path) && !self.loading.contains_key(path);
        if self.manifests().iter().any(unread) {
            self.manifests_due();
        }
        let uris: Vec<String> =
            self.docs.values().filter(|d| d.lang == Lang::Manifest).map(|d| d.uri.clone()).collect();
        for uri in uris {
            self.publish(&uri);
        }
    }

    /// What is said of an open manifest: its diagnostics, as LSP's, or (`range`) its quick fixes there.
    fn manifest_said(&self, uri: &str, range: Option<&Json>) -> Json {
        let none = Json::Array(Vec::new());
        let Some(doc) = self.docs.get(uri) else { return none };
        let Some((path, app)) = doc.path.as_deref().and_then(|p| Some((p, self.apps.get(p)?))) else { return none };
        let root = compat::root_of(path, &doc.text, |p| self.open_manifest(p));
        let root_uri = root.as_ref().map(|(p, _)| crate::doc::path_to_uri(p));
        let found = compat::check(path, &doc.text, root.as_ref().map(|r| r.1.as_str()), app);
        let said = compat::Said {
            uri,
            text: &doc.text,
            root: root_uri.as_ref().zip(root.as_ref()).map(|(uri, (_, text))| (uri.as_str(), text.as_str())),
        };
        match range {
            Some(range) => said.actions(&found, range),
            None => Json::Array(found.iter().map(|f| said.diagnostic(f)).collect()),
        }
    }

    // ---- Requests about a document ---------------------------------------------------------------------------

    fn document_request(&mut self, m: Json, method: &str, is_request: bool) {
        // (a completion item names no document: the server's own, marked in its data, is whole already — it is
        // answered as it is; any other is rust-analyzer's, which made it)
        if method == "completionItem/resolve" {
            if m["params"]["data"]["kompoz"].as_bool() == Some(true) {
                self.respond(&m["id"], m["params"].clone());
            } else {
                self.forward_request(m, "");
            }
            return;
        }
        let uri = m["params"]["textDocument"]["uri"].str().to_string();
        let Some(doc) = self.docs.get(&uri) else {
            // (not open: rust-analyzer's, as it is)
            if is_request {
                self.forward_request(m, &uri);
            } else {
                self.send_analyzer(m);
            }
            return;
        };
        if !is_request {
            if doc.in_analyzer {
                self.send_analyzer(m);
            }
            return;
        }
        let id = m["id"].clone();
        let (lang, kotlin) = (doc.lang, doc.has_kotlin());
        if lang == Lang::Manifest {
            // (stage 20) A manifest's quick fixes: its compatibility warnings'; nothing else is answered of it.
            let answer = match method {
                "textDocument/codeAction" => self.manifest_said(&uri, Some(&m["params"]["range"])),
                _ => empty_result(method),
            };
            self.respond(&id, answer);
            return;
        }
        if lang == Lang::Other {
            self.forward_request(m, &uri);
            return;
        }
        if kotlin {
            self.ensure_translated(&uri);
        }
        // (stage 20) A name that needs a library the app hasn't: the fix that adds it, in Kotlin and in Rust.
        let library = match method {
            "textDocument/codeAction" => self.library_actions(&uri, &m["params"]["range"]),
            _ => Vec::new(),
        };
        let Some(doc) = self.docs.get(&uri) else { return };
        let position = &m["params"]["position"];
        let at = (!position.is_null()).then(|| doc.lines.offset_of(&doc.text, position));
        let inside = at.is_some_and(|o| doc.in_kotlin(o));
        let range_inside = {
            let r = &m["params"]["range"];
            !r.is_null() && (doc.position_in_kotlin(&r["start"]) || doc.position_in_kotlin(&r["end"]))
        };
        // (a `.kr` file: the server's throughout)
        let ours = lang == Lang::Kotlin || inside;
        match method {
            "textDocument/formatting"
            | "textDocument/rangeFormatting"
            | "textDocument/onTypeFormatting"
            | "textDocument/rangesFormatting"
                if lang == Lang::Kotlin || inside || range_inside =>
            {
                // (no Kotlin formatter)
                self.respond(&id, Json::Null);
            }
            "textDocument/rangesFormatting" if kotlin => {
                let any = m["params"]["ranges"]
                    .array()
                    .iter()
                    .any(|r| doc.position_in_kotlin(&r["start"]) || doc.position_in_kotlin(&r["end"]));
                if any {
                    self.respond(&id, Json::Null);
                } else {
                    self.forward_request(m, &uri);
                }
            }
            "textDocument/semanticTokens/full/delta" | "textDocument/semanticTokens/range" => {
                // (not offered: rust-analyzer's can't be merged with the Kotlin's)
                self.respond(&id, Json::Null);
            }
            "textDocument/hover" if ours => {
                let offset = at.unwrap_or(0);
                match kotlin::hover(doc, offset) {
                    Some(h) => self.respond(&id, h),
                    None => {
                        let reply = Reply { id: id.clone(), editor: self.editor.clone() };
                        let refused = match (self.bridge.as_mut(), self.docs.get(&uri)) {
                            (Some(b), Some(doc)) => b.hover(doc, offset, reply),
                            _ => Err(reply),
                        };
                        if let Err(reply) = refused {
                            reply.send(Json::Null);
                        }
                    }
                }
            }
            "textDocument/completion" if ours => {
                let table = self.table_for(&uri);
                let support = kotlin::ItemSupport::of(&self.init);
                let deps = self.deps_of(&uri);
                let Some(doc) = self.docs.get(&uri) else { return };
                let list = kotlin::completion(doc, at.unwrap_or(0), table, support, deps);
                self.respond(&id, list);
            }
            "textDocument/codeAction"
                if lang == Lang::Kotlin || !library.is_empty() || touches_kotlin(doc, &m["params"]["range"]) =>
            {
                // (the generator's errors' quick fixes: KompozR's names for Compose's)
                let range = &m["params"]["range"];
                let only: Vec<String> =
                    m["params"]["context"]["only"].array().iter().map(|k| k.str().to_string()).collect();
                // (and the imports that say which item a name is: of rustc's errors too, the shadow project's)
                let rustc = self.bridge.as_ref().map(|b| b.diagnostics(&uri)).unwrap_or_default();
                let mut ours = kotlin::code_actions(doc, range, &only, &rustc);
                if only.is_empty() || only.iter().any(|o| o == "quickfix") {
                    library.into_iter().for_each(|a| ours.push(a));
                }
                let inside = doc.position_in_kotlin(&range["start"]) && doc.position_in_kotlin(&range["end"]);
                if lang == Lang::Kotlin || inside {
                    self.respond(&id, ours);
                } else {
                    // (a range over Rust and Kotlin: rust-analyzer's actions, kept off the Kotlin, and these)
                    let params = m["params"].clone();
                    self.analyzer_request("textDocument/codeAction", params, move |s, result| {
                        let theirs = result.filter(|r| r.is_array()).unwrap_or(Json::Array(Vec::new()));
                        let mut all = s.off_kotlin("textDocument/codeAction", &uri, theirs);
                        for a in ours.array() {
                            all.push(a.clone());
                        }
                        s.respond(&id, all);
                    });
                }
            }
            "textDocument/definition" | "textDocument/declaration" if ours => {
                let table = self.table_for(&uri);
                let docs = &self.docs;
                let Some(doc) = docs.get(&uri) else { return };
                // (the crate's Rust items; (stage 17 K10) and the private functions the Kotlin there sees)
                let rust_items: Vec<kompoz_kotlin::module::RustItem> = match &table {
                    Some(t) => {
                        let region = doc.region_at(at.unwrap_or(0)).map_or(0, |(r, _)| r);
                        let (file, line) = doc.call_site(Some(t), region);
                        t.rust.iter().chain(t.private_seen(file.as_deref(), line)).cloned().collect()
                    }
                    None => Vec::new(),
                };
                let rust_items = &rust_items[..];
                let text_of = |p: &Path| -> Option<String> {
                    let key = workspace::key(p);
                    docs.values()
                        .find(|d| d.path.as_deref().map(workspace::key).as_ref() == Some(&key))
                        .map(|d| d.text.clone())
                        .or_else(|| std::fs::read_to_string(p).ok())
                };
                match kotlin::definition(doc, at.unwrap_or(0), rust_items, &text_of) {
                    kotlin::Definition::Location(l) => self.respond(&id, l),
                    kotlin::Definition::None => self.respond(&id, Json::Null),
                    kotlin::Definition::Api { rust, place, module, owner } => {
                        // (rust-analyzer's symbols: the workspace's, then the dependencies' too, `*`)
                        let query = Json::object([("query", rust.clone().into())]);
                        self.analyzer_request("workspace/symbol", query, move |s, result| {
                            let found = result.and_then(|r| kotlin::pick_symbol(&r, &rust, &place, &module, &owner));
                            if let Some(l) = found {
                                s.respond(&id, l);
                                return;
                            }
                            let query = Json::object([("query", format!("{rust}*").into())]);
                            s.analyzer_request("workspace/symbol", query, move |s, result| {
                                let found =
                                    result.and_then(|r| kotlin::pick_symbol(&r, &rust, &place, &module, &owner));
                                s.respond(&id, found.unwrap_or(Json::Null));
                            });
                        });
                    }
                }
            }
            "textDocument/signatureHelp" if ours => {
                // (the Kotlin declaration of what is called: Kotlin's types, the argument being written)
                let help = crate::signature::signature_help(doc, at.unwrap_or(0));
                self.respond(&id, help.unwrap_or(Json::Null));
            }
            "textDocument/documentHighlight" if ours => {
                let h = kotlin::highlights(doc, at.unwrap_or(0));
                self.respond(&id, h);
            }
            "textDocument/semanticTokens/full" if lang == Lang::Kotlin => {
                let data = tokens::encode(kotlin::semantic_tokens(doc));
                self.respond(&id, Json::object([("data", data)]));
            }
            "textDocument/documentSymbol" if lang == Lang::Kotlin => {
                let s = kotlin::symbols(doc, self.hierarchical_symbols());
                self.respond(&id, Json::Array(s));
            }
            _ if ours => {
                // (nothing of rust-analyzer's inside the Kotlin: its view there is the macro's expansion)
                self.respond(&id, empty_result(method));
            }
            _ if kotlin || doc.in_analyzer => self.forward_request(m, &uri),
            _ => {
                // (a Rust document rust-analyzer doesn't have: none running)
                self.forward_request(m, &uri);
            }
        }
    }

    /// The crates the package of a document depends on (itself included), from cargo's resolve, once per package.
    fn deps_of(&mut self, uri: &str) -> Option<Arc<std::collections::HashSet<String>>> {
        let dir = self.docs.get(uri)?.manifest.clone()?;
        self.deps
            .entry(dir)
            .or_insert_with_key(|dir| {
                let found = kompoz_api_index::discover::for_package(dir).ok()?;
                Some(Arc::new(found.iter().map(|f| f.package.replace('-', "_")).collect()))
            })
            .clone()
    }

    fn hierarchical_symbols(&self) -> bool {
        self.init["capabilities"]["textDocument"]["documentSymbol"]["hierarchicalDocumentSymbolSupport"].as_bool()
            == Some(true)
    }

    /// rust-analyzer's answer about a document with Kotlin, kept off the Kotlin (and the Kotlin's own added).
    fn off_kotlin(&mut self, method: &str, uri: &str, mut result: Json) -> Json {
        if method == "workspace/symbol" {
            return result;
        }
        let doc = self.docs.get(uri).filter(|d| d.has_kotlin());
        let Some(doc) = doc else {
            if method == "textDocument/semanticTokens/full" && !result.is_null() {
                // (rust-analyzer's tokens in the server's legend)
                let data = tokens::decode(&result["data"], &self.analyzer_legend);
                return Json::object([("data", tokens::encode(data))]);
            }
            return result;
        };
        let in_kotlin = |p: &Json| doc.position_in_kotlin(p);
        match method {
            "textDocument/semanticTokens/full" => {
                let mut all: Vec<tokens::SemanticToken> = tokens::decode(&result["data"], &self.analyzer_legend)
                    .into_iter()
                    .filter(|t| {
                        let p = Json::object([("line", t.line.into()), ("character", t.start.into())]);
                        !in_kotlin(&p)
                    })
                    .collect();
                all.extend(kotlin::semantic_tokens(doc));
                Json::object([("data", tokens::encode(all))])
            }
            "textDocument/documentSymbol" => {
                let mut kept: Vec<Json> = result
                    .array()
                    .iter()
                    .filter(|s| {
                        let r = if s.has("location") { &s["location"]["range"] } else { &s["range"] };
                        !in_kotlin(&r["start"])
                    })
                    .cloned()
                    .collect();
                let flat = kept.first().is_some_and(|s| s.has("location"));
                let hierarchical = if kept.is_empty() { self.hierarchical_symbols() } else { !flat };
                kept.extend(kotlin::symbols(doc, hierarchical));
                Json::Array(kept)
            }
            "textDocument/inlayHint" | "textDocument/codeLens" | "textDocument/foldingRange" => {
                if let Some(a) = result.array_mut() {
                    a.retain(|h| {
                        let p = if h.has("position") {
                            h["position"].clone()
                        } else if h.has("range") {
                            h["range"]["start"].clone()
                        } else {
                            Json::object([("line", h["startLine"].clone()), ("character", 0.into())])
                        };
                        p.is_null() || !in_kotlin(&p) || method == "textDocument/foldingRange"
                    });
                }
                result
            }
            "textDocument/formatting" => {
                if let Some(a) = result.array_mut() {
                    a.retain(|e| !touches_kotlin(doc, &e["range"]));
                }
                result
            }
            _ => {
                // (edits anywhere in the answer — a rename's, a code action's: none inside the Kotlin)
                drop_edits(doc, &mut result);
                result
            }
        }
    }

    fn workspace_symbol(&mut self, m: Json) {
        let query = m["params"]["query"].str().to_lowercase();
        let mut ours: Vec<Json> = Vec::new();
        let uris: Vec<String> = self.docs.keys().cloned().collect();
        for u in &uris {
            self.ensure_translated(u);
        }
        for d in self.docs.values() {
            for s in kotlin::symbols(d, false) {
                if s["name"].str().to_lowercase().contains(query.trim_end_matches(['*', '#'])) {
                    ours.push(s);
                }
            }
        }
        let id = m["id"].clone();
        let params = m["params"].clone();
        self.analyzer_request("workspace/symbol", params, move |s, result| {
            let mut all: Vec<Json> = result.map(|r| r.array().to_vec()).unwrap_or_default();
            all.extend(ours);
            s.respond(&id, Json::Array(all));
        });
    }
}

impl Drop for Server {
    /// (a server that didn't get `exit`: its children stopped all the same)
    fn drop(&mut self) {
        self.close();
    }
}

/// Whether an LSP range touches a document's Kotlin.
fn touches_kotlin(doc: &Doc, range: &Json) -> bool {
    let from = doc.lines.offset_of(&doc.text, &range["start"]);
    let to = doc.lines.offset_of(&doc.text, &range["end"]);
    doc.regions.iter().any(|r| {
        let (a, b) = (doc.norm.to_original(r.start), doc.norm.to_original(r.end));
        from <= b && a <= to
    })
}

/// Drops the edits of a document's Kotlin from a workspace edit, a code action, … (wherever they are in `v`).
fn drop_edits(doc: &Doc, v: &mut Json) {
    match v {
        Json::Object(_) => {
            if let Some(changes) = v.get_mut("changes")
                && let Some(edits) = changes.get_mut(&doc.uri).and_then(Json::array_mut)
            {
                edits.retain(|e| !touches_kotlin(doc, &e["range"]));
            }
            if v["textDocument"]["uri"].str() == doc.uri
                && let Some(edits) = v.get_mut("edits").and_then(Json::array_mut)
            {
                edits.retain(|e| !touches_kotlin(doc, &e["range"]));
            }
            if let Some(m) = v.members_mut() {
                for (_, child) in m.iter_mut() {
                    drop_edits(doc, child);
                }
            }
        }
        Json::Array(a) => {
            for child in a.iter_mut() {
                drop_edits(doc, child);
            }
        }
        _ => {}
    }
}

/// What a request gets when there is nothing to say.
fn empty_result(method: &str) -> Json {
    match method {
        "textDocument/completion" => Json::object([("isIncomplete", false.into()), ("items", Json::Array(Vec::new()))]),
        "textDocument/references"
        | "textDocument/documentHighlight"
        | "textDocument/documentSymbol"
        | "textDocument/inlayHint"
        | "textDocument/codeAction"
        | "textDocument/codeLens"
        | "textDocument/foldingRange"
        | "workspace/symbol" => Json::Array(Vec::new()),
        "textDocument/semanticTokens/full" => Json::object([("data", Json::Array(Vec::new()))]),
        _ => Json::Null,
    }
}

/// The server's capabilities: rust-analyzer 1.99's (as it gives them to an editor of these capabilities), with
/// one legend for the Kotlin's semantic tokens and rust-analyzer's, whole (a delta or a range's can't be merged),
/// and the diagnostics pushed (the server merges them).
pub fn capabilities(init: &Json) -> Json {
    let td = &init["capabilities"]["textDocument"];
    let resolve = |cap: &str| !td[cap]["resolveSupport"].is_null();
    let mut caps = Json::parse(include_str!("capabilities.json")).unwrap_or_default();
    caps.entry("completionProvider")
        .set("resolveProvider", !td["completion"]["completionItem"]["resolveSupport"].is_null());
    // (a completion item's label details, where the editor shows them: a candidate's package, rust-analyzer's own)
    caps.entry("completionProvider")
        .entry("completionItem")
        .set("labelDetailsSupport", kotlin::ItemSupport::of(init).label_details);
    // (the Kotlin's annotations, completed after `@`)
    caps.entry("completionProvider").entry("triggerCharacters").push("@");
    if resolve("codeAction") || !td["codeAction"]["codeActionLiteralSupport"].is_null() {
        caps.set(
            "codeActionProvider",
            Json::object([
                (
                    "codeActionKinds",
                    Json::Array(
                        // (`source.fixAll`: the Kotlin's, KompozR's names for Compose's)
                        [
                            "",
                            "quickfix",
                            "refactor",
                            "refactor.extract",
                            "refactor.inline",
                            "refactor.rewrite",
                            "source.fixAll",
                        ]
                        .iter()
                        .map(|k| Json::from(*k))
                        .collect(),
                    ),
                ),
                ("resolveProvider", resolve("codeAction").into()),
            ]),
        );
    }
    caps.entry("inlayHintProvider").set("resolveProvider", resolve("inlayHint"));
    caps.set(
        "semanticTokensProvider",
        Json::object([("legend", tokens::legend()), ("full", true.into()), ("range", false.into())]),
    );
    caps
}

/// (stage 20 WP-IDX) The API index of the project the client opened: the fragments of the libraries its packages
/// depend on (a workspace's: every member's), read before the first use of a name; the working directory's where
/// the client names no root. Kept where it can't be read (the index then says why, as each file's diagnostic), and
/// where one is in use already (the tests': the workspace's).
fn install_index(params: &Json) {
    if kompoz_kotlin::index::installed() {
        return;
    }
    let uri = params["rootUri"].as_str().or_else(|| params["workspaceFolders"][0]["uri"].as_str());
    let root = uri
        .and_then(crate::doc::uri_to_path)
        .or_else(|| params["rootPath"].as_str().map(std::path::PathBuf::from))
        .or_else(|| std::env::current_dir().ok());
    let Some(root) = root.filter(|r| r.join("Cargo.toml").is_file()) else { return };
    let _ = kompoz_kotlin::index::install(kompoz_kotlin::index::Index::for_package(&root));
}
