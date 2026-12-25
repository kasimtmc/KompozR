//! The language server driven as an editor drives it, over stdio: a crate of its own (written under the target's
//! temporary directory: a `kompoz!` block in its `lib.rs`, a `.kr` file it reads, its own `[workspace]`, and stand-ins
//! for the macros so rust-analyzer needs no dependency).
//!
//! The Kotlin's answers are checked with and without rust-analyzer (`--no-rust-analyzer`: the server's own
//! answers alone). With the toolchain's rust-analyzer (skipped, saying so, when `rust-analyzer --version` doesn't
//! run, unless `KOMPOZ_RUST_ANALYZER_REQUIRED=1`: CI): the file clean as it is, an error in the Rust around the Kotlin where it is, rust-analyzer's hover in the
//! Rust and none of it inside the Kotlin, its semantic tokens merged with the Kotlin's, rustfmt's edits kept off the
//! Kotlin, a Kotlin call of the crate's Rust function going to it through rust-analyzer's symbols. One server at a
//! time (rust-analyzer is big).
//!
//! (stage 20) And a `Cargo.toml`'s compatibility warnings ([`CompatFixture`]): an app whose packages are a
//! directory of sources cargo reads instead of the registry (nothing is fetched), a library of it for another core.

use kompoz_lsp::json::Json;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const MANIFEST: &str = "[package]\nname = \"lsp_fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[workspace]\n";

const LIB: &str = r##"//! A crate for the language server's test.

macro_rules! kompoz {
    ($($t:tt)*) => {};
}
macro_rules! kompoz_file {
    ($($t:tt)*) => {};
}

/// Adds one.
pub fn helper(n: i32) -> i32 {
    n + 1
}

/// Doubles: the file's own, its Kotlin's to call.
fn secret(n: i32) -> i32 {
    n * 2
}

mod other {
    // (another module's: not the Kotlin's)
    fn secret_twin(n: i32) -> i32 {
        n
    }
}

kompoz! {
    data class Sticker(val label: String, val count: Int = 0)

    val StickerGreeting = "selam " + Shout

    @Kompozable
    fun StickerRow(sticker: Sticker, prefix: String = "#") {
        Column {
            Text("$prefix ${sticker.label}")
            Text(StickerGreeting + helper(sticker.count))
        }
    }

    class Badge(val label: String) {
        fun label(): String = "fn " + label
    }

    fun badgeText(badge: Badge): String {
        val read = badge.label
        val called = badge.label()
        return read + called
    }

    fun stampText(stamp: Stamp): String = stamp.mark() + level(1)
}

kompoz_file!("src/ui.kr");

pub fn twice(n: i32) -> i32 {
    helper(helper( n ))
}
"##;

const KT: &str = "import dev.kompozr.material3.Text\n\nval Shout = \"!\"\n\nfun doubled(n: Int) = secret(n)\n\n@Kompozable\nfun Greeting(name: String) {\n    val shown = name + Shout\n    Text(shown)\n}\n\nclass Stamp(val mark: String) {\n    fun mark(): String = \"fn \" + mark\n}\n\nfun level(n: Int): Int = n\n\nfun level(s: String): Int = s.length\n";

/// The fixture crate, removed after.
struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Fixture {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("lsp-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("Cargo.toml"), MANIFEST).unwrap();
        std::fs::write(dir.join("src/lib.rs"), LIB).unwrap();
        std::fs::write(dir.join("src/ui.kr"), KT).unwrap();
        Fixture(dir.canonicalize().unwrap())
    }

    fn uri(&self, rel: &str) -> String {
        kompoz_lsp::doc::path_to_uri(&self.0.join(rel))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The server, and what it said.
struct Client {
    child: Child,
    stdin: ChildStdin,
    inbox: Receiver<Json>,
    next: i64,
    /// The latest diagnostics, by URI.
    diagnostics: std::collections::HashMap<String, Json>,
    /// What the server logged (`window/logMessage`).
    logs: Vec<String>,
    /// The checks that failed.
    failures: Vec<String>,
}

impl Client {
    fn start(args: &[&str], root: &Path) -> Client {
        Client::start_with(args, root, &[])
    }

    /// The server started with `env` in its environment.
    fn start_with(args: &[&str], root: &Path, env: &[(&str, &Path)]) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_kompoz-lsp"))
            .args(args)
            .envs(env.iter().copied())
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("kompoz-lsp runs");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, inbox) = mpsc::channel();
        std::thread::spawn(move || {
            let mut input = BufReader::new(stdout);
            while let Ok(Some(m)) = kompoz_lsp::rpc::read(&mut input) {
                if tx.send(m).is_err() {
                    return;
                }
            }
        });
        Client {
            child,
            stdin,
            inbox,
            next: 100,
            diagnostics: Default::default(),
            logs: Vec::new(),
            failures: Vec::new(),
        }
    }

    fn send(&mut self, m: Json) {
        self.stdin.write_all(&kompoz_lsp::rpc::frame(&m)).unwrap();
        self.stdin.flush().unwrap();
    }

    fn notify(&mut self, method: &str, params: Json) {
        self.send(kompoz_lsp::rpc::notification(method, params));
    }

    /// A message from the server: diagnostics kept, its requests answered (with nothing).
    fn take(&mut self, m: Json) -> Option<Json> {
        if m["method"].str() == "textDocument/publishDiagnostics" {
            self.diagnostics.insert(m["params"]["uri"].str().to_string(), m["params"]["diagnostics"].clone());
            return None;
        }
        if m["method"].str() == "window/logMessage" {
            self.logs.push(m["params"]["message"].str().to_string());
            return None;
        }
        if m.has("method") && m.has("id") {
            self.send(kompoz_lsp::rpc::response(m["id"].clone(), Json::Null));
            return None;
        }
        Some(m)
    }

    fn request(&mut self, method: &str, params: Json) -> Json {
        self.next += 1;
        let id = self.next;
        self.send(kompoz_lsp::rpc::request(id, method, params));
        let deadline = Instant::now() + Duration::from_secs(120);
        while Instant::now() < deadline {
            let Ok(m) = self.inbox.recv_timeout(Duration::from_millis(500)) else { continue };
            if let Some(m) = self.take(m)
                && m["id"].as_i64() == Some(id)
            {
                return m["result"].clone();
            }
        }
        panic!("no answer to {method}");
    }

    fn check(&mut self, what: &str, ok: bool) {
        println!("{} {what}", if ok { "[ OK ]" } else { "[FAIL]" });
        if !ok {
            self.failures.push(what.to_string());
        }
    }

    /// Waits until `uri`'s latest diagnostics satisfy `condition` (and stay so for a moment).
    fn wait_for(&mut self, what: &str, uri: &str, timeout: u64, condition: impl Fn(&[Json]) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(timeout);
        let mut since: Option<Instant> = None;
        while Instant::now() < deadline {
            if let Ok(m) = self.inbox.recv_timeout(Duration::from_millis(200)) {
                self.take(m);
            }
            let ok = self.diagnostics.get(uri).is_some_and(|d| condition(d.array()));
            if ok {
                let at = *since.get_or_insert_with(Instant::now);
                if at.elapsed() > Duration::from_millis(1500) {
                    self.check(what, true);
                    return;
                }
            } else {
                since = None;
            }
        }
        println!("  diagnostics: {}", self.diagnostics.get(uri).map(|d| d.dump()).unwrap_or_default());
        self.check(what, false);
    }

    fn stop(mut self) -> Vec<String> {
        self.request("shutdown", Json::Null);
        self.notify("exit", Json::Null);
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut code = None;
        while Instant::now() < deadline {
            if let Ok(Some(status)) = self.child.try_wait() {
                code = status.code();
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if code.is_none() {
            let _ = self.child.kill();
        }
        self.check("exits after exit, with 0", code == Some(0));
        std::mem::take(&mut self.failures)
    }
}

/// An open document's text, its lines, and the changes made to it (as editors send them: incremental).
struct Text {
    uri: String,
    lines: Vec<String>,
    version: i64,
}

impl Text {
    fn line_of(&self, needle: &str) -> usize {
        self.lines.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("no {needle}"))
    }

    /// The LSP position of the `n`th character of `needle`'s first occurrence (on its line).
    fn at(&self, needle: &str, n: usize) -> Json {
        let line = self.line_of(needle);
        let col = self.lines[line].find(needle).unwrap() + n;
        let character = self.lines[line][..col].encode_utf16().count();
        Json::object([("line", line.into()), ("character", character.into())])
    }

    fn doc(&self) -> Json {
        Json::object([("uri", self.uri.clone().into())])
    }

    fn params(&self, position: Json) -> Json {
        Json::object([("textDocument", self.doc()), ("position", position)])
    }

    fn replace(&mut self, client: &mut Client, needle: &str, new: &str) {
        let line = self.line_of(needle);
        let col = self.lines[line].find(needle).unwrap();
        let start = self.lines[line][..col].encode_utf16().count();
        let end = start + needle.encode_utf16().count();
        self.version += 1;
        let range = Json::object([
            ("start", Json::object([("line", line.into()), ("character", start.into())])),
            ("end", Json::object([("line", line.into()), ("character", end.into())])),
        ]);
        client.notify(
            "textDocument/didChange",
            Json::object([
                ("textDocument", Json::object([("uri", self.uri.clone().into()), ("version", self.version.into())])),
                ("contentChanges", Json::Array(vec![Json::object([("range", range), ("text", new.into())])])),
            ]),
        );
        self.lines[line] = self.lines[line].replacen(needle, new, 1);
    }
}

fn open(client: &mut Client, uri: &str, text: &str, language: &str) -> Text {
    client.notify(
        "textDocument/didOpen",
        Json::object([(
            "textDocument",
            Json::object([
                ("uri", uri.into()),
                ("languageId", language.into()),
                ("version", 1.into()),
                ("text", text.into()),
            ]),
        )]),
    );
    Text { uri: uri.to_string(), lines: text.split('\n').map(str::to_string).collect(), version: 1 }
}

fn initialize(client: &mut Client, root: &Path, options: Json) -> Json {
    let caps = Json::parse(
        r#"{"textDocument": {"documentSymbol": {"hierarchicalDocumentSymbolSupport": true},
            "hover": {"contentFormat": ["markdown", "plaintext"]},
            "semanticTokens": {"requests": {"full": true}, "tokenTypes": [], "tokenModifiers": [], "formats": ["relative"]}}}"#,
    )
    .unwrap();
    let r = client.request(
        "initialize",
        Json::object([
            ("processId", Json::Null),
            ("rootUri", kompoz_lsp::doc::path_to_uri(root).into()),
            ("capabilities", caps),
            ("initializationOptions", options),
        ]),
    );
    client.notify("initialized", Json::new_object());
    r
}

/// The semantic tokens of a document: (1-based line, text) → (type, modifiers).
fn tokens(
    client: &mut Client,
    text: &Text,
    legend: &Json,
) -> std::collections::HashMap<(usize, String), (String, Vec<String>)> {
    let data = client.request("textDocument/semanticTokens/full", Json::object([("textDocument", text.doc())]));
    let data = data["data"].array();
    let mut out = std::collections::HashMap::new();
    let (mut line, mut start) = (0usize, 0usize);
    for c in data.as_chunks::<5>().0 {
        let dl = c[0].int() as usize;
        line += dl;
        start = if dl > 0 { c[1].int() as usize } else { start + c[1].int() as usize };
        let units: Vec<u16> = text.lines[line].encode_utf16().collect();
        let word = String::from_utf16_lossy(&units[start..(start + c[2].int() as usize).min(units.len())]);
        let ty = legend["tokenTypes"][c[3].int() as usize].str().to_string();
        let mods: Vec<String> = (0..32)
            .filter(|b| c[4].int() >> b & 1 == 1)
            .map(|b| legend["tokenModifiers"][b].str().to_string())
            .collect();
        out.insert((line + 1, word), (ty, mods));
    }
    out
}

fn on_line(line: usize, source: Option<&str>, message: Option<&str>) -> impl Fn(&[Json]) -> bool {
    let (source, message) = (source.map(str::to_string), message.map(str::to_string));
    move |d: &[Json]| {
        d.iter().any(|x| {
            x["range"]["start"]["line"].int() as usize == line
                && source.as_deref().is_none_or(|s| x["source"].str() == s)
                && message.as_deref().is_none_or(|m| x["message"].str().contains(m))
        })
    }
}

/// What both runs check of the Kotlin.
fn kotlin_checks(client: &mut Client, f: &Fixture, legend: &Json, with_analyzer: bool) {
    let mut rs = open(client, &f.uri("src/lib.rs"), LIB, "rust");
    let kt = open(client, &f.uri("src/ui.kr"), KT, "kotlin");
    let clean = |d: &[Json]| !d.iter().any(|x| x["source"].str() == "kompoz");
    client.wait_for("the Kotlin as it is: no kompoz diagnostics", &rs.uri.clone(), 120, clean);
    client.wait_for("the .kr file as it is: none either", &kt.uri.clone(), 30, |d| d.is_empty());

    // Semantic tokens: the Kotlin's own (keywords, declarations, calls, strings, annotations).
    let seen = tokens(client, &rs, legend);
    let fun_line = rs.line_of("fun StickerRow(") + 1;
    let text_line = rs.line_of("Text(\"$prefix") + 1;
    let greeting_line = rs.line_of("val StickerGreeting") + 1;
    for ((line, word), (kind, declaration)) in [
        ((fun_line - 1, "@Kompozable"), ("decorator", false)),
        ((fun_line, "fun"), ("keyword", false)),
        ((fun_line, "StickerRow"), ("function", true)),
        ((fun_line, "sticker"), ("parameter", true)),
        ((text_line, "Text"), ("function", false)),
        ((text_line, "label"), ("property", false)),
        ((greeting_line, "\"selam \""), ("string", false)),
        ((greeting_line, "Shout"), ("variable", false)),
        ((greeting_line - 2, "data"), ("keyword", false)),
        ((greeting_line - 2, "Sticker"), ("class", true)),
    ] {
        let got = seen.get(&(line, word.to_string()));
        let ok = got.is_some_and(|(t, m)| t == kind && (!declaration || m.iter().any(|m| m == "declaration")));
        client.check(&format!("the Kotlin's {word} on line {line}: {kind} (got {got:?})"), ok);
    }
    // ((stage 17 K11) a class's property and function of one name: each where it is read or called)
    let read_line = rs.line_of("val read = badge.label") + 1;
    let called_line = rs.line_of("val called = badge.label()") + 1;
    for (line, kind) in [(read_line, "property"), (called_line, "function")] {
        let got = seen.get(&(line, "label".to_string()));
        client.check(
            &format!("a class's `label` on line {line}: {kind} (got {got:?})"),
            got.is_some_and(|(t, _)| t == kind),
        );
    }
    if with_analyzer {
        let helper_line = rs.line_of("pub fn helper") + 1;
        let got = seen.get(&(helper_line, "helper".to_string()));
        client.check(
            &format!("the Rust's tokens are rust-analyzer's (helper: a function, got {got:?})"),
            got.is_some_and(|(t, _)| t == "function"),
        );
    }

    // Hover: a parameter, a property of the crate's data class, an API composable, a declaration of the .kr file.
    let hover = |client: &mut Client, text: &Text, needle: &str, n: usize| {
        let h = client.request("textDocument/hover", text.params(text.at(needle, n)));
        h["contents"]["value"].str().to_string()
    };
    let h = hover(client, &rs, "sticker.label", 1);
    client.check(&format!("hover on a parameter: its type ({h:?})"), h.contains("sticker: Sticker"));
    let h = hover(client, &rs, "sticker.label", 9);
    client.check(&format!("hover on a property: its declaration ({h:?})"), h.contains("val label: String"));
    let h = hover(client, &rs, "Text(\"$prefix", 1);
    client.check(
        &format!("hover on an API composable: its signature and Rust ({h:?})"),
        h.contains("fun Text(") && h.contains("kompoz_material3"),
    );
    // ((stage 20) Kotlin's types and defaults, not Rust's)
    client.check(
        &format!("hover on an API composable: Kotlin's declaration ({h:?})"),
        h.contains(
            "@Kompozable fun Text(text: String, modifier: Modifier = Modifier, color: Color = Color.Unspecified",
        ) && h.contains("onTextLayout: ((TextLayoutResult) -> Unit)? = null")
            && h.contains("maxLines: Int = Int.MAX_VALUE")
            && !h.contains("impl Into"),
    );
    // ((stage 20) signature help: the same declaration, the argument being written its active parameter)
    let s = client.request("textDocument/signatureHelp", rs.params(rs.at("Text(\"$prefix", 6)));
    let label = s["signatures"][s["activeSignature"].int() as usize]["label"].str().to_string();
    client.check(
        &format!("signature help in a call: Kotlin's declaration, its first parameter ({})", s.dump()),
        label.starts_with("@Kompozable fun Text(text: String") && s["activeParameter"].int() == 0,
    );
    let h = hover(client, &rs, "+ Shout", 3);
    client.check(
        &format!("hover on the .kr file's val: its header ({h:?})"),
        h.contains("val Shout") && h.contains("ui.kr"),
    );
    // ((stage 17 K11) a property and a function of one name: the one read, the one called — its Rust name)
    let h = hover(client, &rs, "val read = badge.label", 18);
    client
        .check(&format!("hover on a property beside a function of its name ({h:?})"), h.contains("val label: String"));
    let h = hover(client, &rs, "val called = badge.label()", 20);
    client.check(
        &format!("hover on the function beside a property of its name: it, Rust's `label_0` ({h:?})"),
        h.contains("fun label(): String") && h.contains("`label_0`"),
    );
    // ((stage 17 K11) the .kr file's function beside a property of its name, its overloads: their Rust names)
    let h = hover(client, &rs, "stamp.mark()", 7);
    client.check(
        &format!("hover on the .kr file's function beside a property: Rust's `mark_0` ({h:?})"),
        h.contains("fun mark(): String") && h.contains("`mark_0`") && h.contains("ui.kr"),
    );
    let h = hover(client, &rs, "level(1)", 1);
    client.check(
        &format!("hover on the .kr file's overload: Rust's `level_int` ({h:?})"),
        h.contains("fun level(n: Int): Int") && h.contains("`level_int`"),
    );
    let h = hover(client, &kt, "val shown", 5);
    client.check(&format!("hover in the .kr file: a local ({h:?})"), h.contains("val shown: String"));
    // ((stage 17 K10) the calling file's private function, as the macro's Kotlin sees it)
    let h = hover(client, &kt, "secret(n)", 2);
    client.check(
        &format!("hover in the .kr file: the calling file's private fn ({h:?})"),
        h.contains("secret") && h.contains("`Int`"),
    );
    let r = client.request("textDocument/completion", kt.params(kt.at("secret(n)", 3)));
    let got = r["items"].array().iter().map(|i| i["label"].str().to_string()).collect::<Vec<_>>();
    client.check(
        &format!("completion in the .kr file: the calling file's private fn, not another module's ({got:?})"),
        got.contains(&"secret".to_string()) && !got.contains(&"secretTwin".to_string()),
    );
    // (an editor resolves the item it shows, VS Code each one: the server's own comes back as it was sent, never
    // from rust-analyzer, which knows nothing of it)
    let item = r["items"].array().iter().find(|i| i["label"].str() == "secret").cloned().unwrap_or(Json::Null);
    let resolved = client.request("completionItem/resolve", item.clone());
    client
        .check(&format!("a completion item of the .kr file resolved: itself ({})", resolved.dump()), resolved == item);

    // Completion: members after a dot, names in scope (locals, the crate's Kotlin, the API's).
    let labels = |r: &Json| r["items"].array().iter().map(|i| i["label"].str().to_string()).collect::<Vec<_>>();
    rs.replace(client, "${sticker.label}", "${sticker.la}");
    let r = client.request("textDocument/completion", rs.params(rs.at("${sticker.la}", 12)));
    let got = labels(&r);
    client.check(&format!("completion after `sticker.`: label ({got:?})"), got.contains(&"label".to_string()));
    rs.replace(client, "${sticker.la}", "${sticker.}");
    let r = client.request("textDocument/completion", rs.params(rs.at("${sticker.}", 10)));
    let got = labels(&r);
    client.check(
        &format!("completion after `sticker.`, nothing typed: its properties ({got:?})"),
        got.contains(&"label".to_string()) && got.contains(&"count".to_string()),
    );
    rs.replace(client, "${sticker.}", "${sticker.label}");
    // ((stage 17 K11) a class's property and function of one name: both, each its kind)
    rs.replace(client, "val read = badge.label", "val read = badge.lab");
    let r = client.request("textDocument/completion", rs.params(rs.at("val read = badge.lab", 20)));
    let kinds: Vec<i64> =
        r["items"].array().iter().filter(|i| i["label"].str() == "label").map(|i| i["kind"].int()).collect();
    client.check(
        &format!("completion after `badge.`: its property `label` and its function `label()` ({kinds:?})"),
        kinds.contains(&10) && kinds.contains(&2),
    );
    rs.replace(client, "val read = badge.lab", "val read = badge.label");
    // ((stage 17 K11) the .kr file's class's: its function's Rust name in the item's documentation)
    rs.replace(client, "stamp.mark() + level", "stamp.ma + level");
    let r = client.request("textDocument/completion", rs.params(rs.at("stamp.ma + level", 8)));
    let docs: Vec<String> = r["items"]
        .array()
        .iter()
        .filter(|i| i["label"].str() == "mark" && i["kind"].int() == 2)
        .map(|i| i["documentation"]["value"].str().to_string())
        .collect();
    client.check(
        &format!("completion after `stamp.`: the .kr file's function `mark()`, Rust's `mark_0` ({docs:?})"),
        docs.iter().any(|d| d.contains("`mark_0`") && d.contains("ui.kr")),
    );
    rs.replace(client, "stamp.ma + level", "stamp.mark() + level");
    rs.replace(client, "Text(StickerGreeting", "Text(Sti");
    let r = client.request("textDocument/completion", rs.params(rs.at("Text(Sti", 8)));
    let got = labels(&r);
    client.check(
        &format!("completion of a name: the block's val and class ({got:?})"),
        got.contains(&"StickerGreeting".to_string()) && got.contains(&"Sticker".to_string()),
    );
    rs.replace(client, "Text(Sti", "Text(StickerGreeting");
    rs.replace(client, "Text(StickerGreeting", "Text(pre");
    let r = client.request("textDocument/completion", rs.params(rs.at("Text(pre", 8)));
    let got = labels(&r);
    client.check(&format!("completion of a name: a parameter ({got:?})"), got.contains(&"prefix".to_string()));
    rs.replace(client, "Text(pre", "Text(StickerGreeting");
    rs.replace(client, "\"selam \" + Shout", "\"selam \" + Sh");
    let r = client.request("textDocument/completion", rs.params(rs.at("\"selam \" + Sh", 13)));
    let got = labels(&r);
    client.check(&format!("completion of a name: the .kr file's val ({got:?})"), got.contains(&"Shout".to_string()));
    rs.replace(client, "\"selam \" + Sh", "\"selam \" + Shout");
    rs.replace(client, "Column {", "Colu {");
    let r = client.request("textDocument/completion", rs.params(rs.at("Colu {", 4)));
    let got = labels(&r);
    client
        .check(&format!("completion of a name: the API's composables ({got:?})"), got.contains(&"Column".to_string()));
    let column = r["items"].array().iter().find(|i| i["label"].str() == "Column").cloned().unwrap_or_default();
    client.check(
        &format!("no import added in a kompoz! block without imports ({})", column.dump()),
        column["additionalTextEdits"].is_null(),
    );
    rs.replace(client, "Colu {", "Column {");

    // KompozR's own names in the .kr file: an API name's import added (`dev.kompozr.<crate>`), the import line
    // completed package by package, `@` completed with the annotations and their imports.
    let mut kt = kt;
    kt.replace(client, "    Text(shown)", "    Colu");
    let r = client.request("textDocument/completion", kt.params(kt.at("    Colu", 8)));
    let column = r["items"].array().iter().find(|i| i["label"].str() == "Column").cloned().unwrap_or_default();
    let edits = column["additionalTextEdits"].array();
    client.check(
        &format!("completion of an API name in a .kr file: its import added, among the imports ({})", column.dump()),
        edits.len() == 1
            && edits[0]["newText"].str() == "import dev.kompozr.foundation.Column\n"
            && edits[0]["range"]["start"]["line"].int() == 0
            && edits[0]["range"]["start"]["character"].int() == 0,
    );
    kt.replace(client, "    Colu", "    Text(shown)");
    let r = client.request("textDocument/completion", kt.params(kt.at("    Text(shown)", 6)));
    let text = r["items"].array().iter().find(|i| i["label"].str() == "Text").cloned().unwrap_or_default();
    client.check(
        &format!("completion of a name imported already: no import ({})", text.dump()),
        !text.is_null() && text["additionalTextEdits"].is_null(),
    );
    kt.replace(client, "import dev.kompozr.material3.Text", "import dev.kompozr.mat");
    let r = client.request("textDocument/completion", kt.params(kt.at("import dev.kompozr.mat", 22)));
    let got = labels(&r);
    client.check(
        &format!("completion of an import line: KompozR's packages ({got:?})"),
        got.contains(&"material3".to_string()) && !got.contains(&"foundation".to_string()),
    );
    kt.replace(client, "import dev.kompozr.mat", "import dev.kompozr.material3.Tex");
    let r = client.request("textDocument/completion", kt.params(kt.at("import dev.kompozr.material3.Tex", 32)));
    let got = labels(&r);
    client.check(
        &format!("completion of an import line: the package's names ({got:?})"),
        got.contains(&"Text".to_string()) && got.contains(&"TextButton".to_string()),
    );
    kt.replace(client, "import dev.kompozr.material3.Tex", "import dev.kompozr.material3.Text");
    kt.replace(client, "@Kompozable", "@Kom");
    let r = client.request("textDocument/completion", kt.params(kt.at("@Kom", 4)));
    let kompozable = r["items"].array().iter().find(|i| i["label"].str() == "Kompozable").cloned().unwrap_or_default();
    let edits = kompozable["additionalTextEdits"].array();
    client.check(
        &format!("completion after `@`: @Kompozable, imported from dev.kompozr.runtime ({})", r.dump()),
        labels(&r) == ["Kompozable"]
            && edits.len() == 1
            && edits[0]["newText"].str() == "\nimport dev.kompozr.runtime.Kompozable"
            && edits[0]["range"]["start"]["line"].int() == 0,
    );
    kt.replace(client, "@Kom", "@Kompozable");
    let h = client.request("textDocument/hover", rs.params(rs.at("Column {", 2)));
    client.check(
        &format!("hover on an API name: its import ({})", h.dump()),
        h["contents"]["value"].str().contains("`import dev.kompozr.foundation.Column`"),
    );

    // Definition: a local, the block's declaration, the .kr file's.
    let def = |client: &mut Client, text: &Text, needle: &str, n: usize| {
        client.request("textDocument/definition", text.params(text.at(needle, n)))
    };
    let d = def(client, &rs, "sticker.label", 1);
    client.check(
        &format!("definition of a parameter: its declaration ({})", d.dump()),
        d["uri"].str() == rs.uri && d["range"]["start"]["line"].int() as usize == fun_line - 1,
    );
    let d = def(client, &rs, "Text(StickerGreeting", 6);
    client.check(
        &format!("definition of the block's val ({})", d.dump()),
        d["range"]["start"]["line"].int() as usize == greeting_line - 1,
    );
    let d = def(client, &rs, "+ Shout", 3);
    client.check(
        &format!("definition of the .kr file's val: in it ({})", d.dump()),
        d["uri"].str() == kt.uri
            && d["range"]["start"]["line"].int() == 2
            && d["range"]["start"]["character"].int() == 4,
    );
    // ((stage 17 K11) a property and a function of one name: each its own declaration)
    let d = def(client, &rs, "val read = badge.label", 18);
    client.check(
        &format!("definition of a property beside a function of its name: the property ({})", d.dump()),
        d["range"]["start"]["line"].int() as usize == rs.line_of("class Badge(val label"),
    );
    let d = def(client, &rs, "val called = badge.label()", 20);
    client.check(
        &format!("definition of the function beside a property of its name: the function ({})", d.dump()),
        d["range"]["start"]["line"].int() as usize == rs.line_of("fun label(): String"),
    );
    if with_analyzer {
        let d = def(client, &rs, "helper(sticker.count)", 1);
        let helper_line = rs.line_of("pub fn helper");
        client.check(
            &format!("definition of the crate's Rust function called from the Kotlin: rust-analyzer's ({})", d.dump()),
            d["uri"].str() == rs.uri && d["range"]["start"]["line"].int() as usize == helper_line,
        );
    }

    // Highlights and document symbols.
    let h = client.request("textDocument/documentHighlight", rs.params(rs.at("$prefix", 1)));
    client
        .check(&format!("highlights of a parameter: its declaration and its use ({})", h.dump()), h.array().len() == 2);
    let s = client.request("textDocument/documentSymbol", Json::object([("textDocument", rs.doc())]));
    let names: Vec<&str> = s.array().iter().map(|x| x["name"].str()).collect();
    client.check(
        &format!("document symbols: the Kotlin's declarations ({names:?})"),
        ["Sticker", "StickerGreeting", "StickerRow"].iter().all(|n| names.contains(n)),
    );
    let sticker = s.array().iter().find(|x| x["name"].str() == "Sticker");
    let members: Vec<&str> =
        sticker.map(|x| x["children"].array().iter().map(|c| c["name"].str()).collect()).unwrap_or_default();
    client.check(&format!("a data class's properties under it ({members:?})"), members == ["label", "count"]);
    if with_analyzer {
        client.check("and the Rust's, rust-analyzer's (helper)", names.contains(&"helper"));
    }
    let s = client.request("textDocument/documentSymbol", Json::object([("textDocument", kt.doc())]));
    let names: Vec<&str> = s.array().iter().map(|x| x["name"].str()).collect();
    client.check(
        &format!("the .kr file's symbols ({names:?})"),
        names == ["Shout", "doubled", "Greeting", "Stamp", "level", "level"],
    );

    // Formatting: never of the Kotlin.
    let options = Json::object([("tabSize", 4.into()), ("insertSpaces", true.into())]);
    let r = client
        .request("textDocument/formatting", Json::object([("textDocument", kt.doc()), ("options", options.clone())]));
    client.check("no formatting of a .kr file", r.is_null());
    let r = client.request(
        "textDocument/rangeFormatting",
        Json::object([
            ("textDocument", rs.doc()),
            ("range", Json::object([("start", rs.at("Column", 0)), ("end", rs.at("Column", 3))])),
            ("options", options.clone()),
        ]),
    );
    client.check("no formatting of a range in the Kotlin", r.is_null());
    let r = client.request("textDocument/formatting", Json::object([("textDocument", rs.doc()), ("options", options)]));
    let block = (rs.line_of("kompoz! {"), rs.line_of("kompoz_file!") - 1);
    let touches = r.array().iter().any(|e| {
        let (a, b) = (e["range"]["start"]["line"].int() as usize, e["range"]["end"]["line"].int() as usize);
        a <= block.1 && block.0 < b
    });
    client.check(&format!("rustfmt's edits kept off the Kotlin ({})", r.dump()), !touches);

    // The generator's error in the Kotlin: where it is; fixed: gone.
    rs.replace(client, "StickerRow(", "StickerRow((");
    client.wait_for(
        "the generator's error in the Kotlin: where it is",
        &rs.uri.clone(),
        30,
        on_line(fun_line - 1, Some("kompoz"), None),
    );
    rs.replace(client, "StickerRow((", "StickerRow(");
    client.wait_for("fixed: gone", &rs.uri.clone(), 30, clean);

    // An edit of the .kr file (unsaved) is what the block's Kotlin sees.
    kt.replace(client, "fun Greeting(name: String)", "fun Greeting(name: String, times: Int)");
    let r = client.request("textDocument/hover", rs.params(rs.at("+ Shout", 3)));
    client.check(
        "hover in the block still reads the .kr file as edited",
        r["contents"]["value"].str().contains("val Shout"),
    );
    let r = client.request("textDocument/documentSymbol", Json::object([("textDocument", kt.doc())]));
    let detail = r.array().iter().find(|x| x["name"].str() == "Greeting").map(|x| x["detail"].str().to_string());
    client.check(
        &format!("the .kr file's symbols as edited ({detail:?})"),
        detail.is_some_and(|d| d.contains("times: Int")),
    );
}

fn finish(failures: Vec<String>) {
    assert!(failures.is_empty(), "failed checks:\n  {}", failures.join("\n  "));
}

/// The Kotlin's answers, the server's own (no rust-analyzer).
#[test]
fn kotlin_without_rust_analyzer() {
    let f = Fixture::new();
    let mut client = Client::start(&["--no-rust-analyzer", "--no-shadow"], &f.0);
    let init = initialize(&mut client, &f.0, Json::Null);
    let legend = init["capabilities"]["semanticTokensProvider"]["legend"].clone();
    client.check("a semantic tokens legend", !legend["tokenTypes"].array().is_empty());
    kotlin_checks(&mut client, &f, &legend, false);
    let rs = Text { uri: f.uri("src/lib.rs"), lines: LIB.split('\n').map(str::to_string).collect(), version: 1 };
    let h = client.request("textDocument/hover", rs.params(rs.at("pub fn helper", 8)));
    client.check("no hover in the Rust without rust-analyzer", h.is_null());
    finish(client.stop());
}

fn rust_analyzer_runs() -> bool {
    Command::new("rust-analyzer")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// With rust-analyzer behind the server.
#[test]
fn with_rust_analyzer() {
    if !rust_analyzer_runs() {
        assert!(
            std::env::var("KOMPOZ_RUST_ANALYZER_REQUIRED").as_deref() != Ok("1"),
            "no rust-analyzer (rust-analyzer --version doesn't run) and KOMPOZ_RUST_ANALYZER_REQUIRED=1"
        );
        println!("skipped: no rust-analyzer (rust-analyzer --version doesn't run)");
        return;
    }
    let _one = ANALYZER.lock().unwrap_or_else(|e| e.into_inner());
    let f = Fixture::new();
    let mut client = Client::start(&["--no-shadow"], &f.0);
    // (no cargo check, no build scripts or proc macros: the fixture has no dependency)
    let options = Json::parse(
        r#"{"checkOnSave": false, "cargo": {"buildScripts": {"enable": false}}, "procMacro": {"enable": false},
            "cachePriming": {"enable": false}}"#,
    )
    .unwrap();
    let init = initialize(&mut client, &f.0, options);
    let legend = init["capabilities"]["semanticTokensProvider"]["legend"].clone();
    let mut rs = open(&mut client, &f.uri("src/lib.rs"), LIB, "rust");
    client.wait_for("the file as it is: no diagnostics", &rs.uri.clone(), 180, |d| d.is_empty());
    // An error in the Rust around the Kotlin: where it is (rust-analyzer's).
    rs.replace(&mut client, "pub fn twice", "mod nothere_kz; pub fn twice");
    let module_line = rs.line_of("mod nothere_kz");
    client.wait_for(
        "an error in the Rust around the Kotlin: where it is",
        &rs.uri.clone(),
        120,
        on_line(module_line, Some("rust-analyzer"), None),
    );
    rs.replace(&mut client, "mod nothere_kz; pub fn twice", "pub fn twice");
    client.wait_for("fixed: no diagnostics", &rs.uri.clone(), 120, |d| d.is_empty());
    let h = client.request("textDocument/hover", rs.params(rs.at("pub fn helper", 8)));
    client.check(&format!("rust-analyzer's hover in the Rust ({})", h.dump()), h["contents"].dump().contains("helper"));
    let c = client.request("textDocument/completion", rs.params(rs.at("Text(\"$prefix", 2)));
    let ours = c["items"].array().iter().all(|i| i["data"]["kompoz"].as_bool() == Some(true));
    client.check("completion inside the Kotlin is the server's", ours && !c["items"].array().is_empty());
    client.notify("textDocument/didClose", Json::object([("textDocument", rs.doc())]));
    kotlin_checks(&mut client, &f, &legend, true);
    finish(client.stop());
}

/// rust-analyzer runs one at a time.
static ANALYZER: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The workspace's own Kotlin (it compiles: the generator finds nothing wrong in it), read by the server as an
/// editor opens it — each file with its crate's module table, as the macros read it.
#[test]
fn the_workspaces_kotlin_has_no_errors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let files = [
        "examples/counter-kotlin/src/counter.kr",
        "examples/showcase/src/main.kr",
        "examples/showcase/src/common.kr",
        "examples/showcase/src/material/controls.kr",
        "examples/showcase/src/places/places.kr",
        "crates/core/kompoz/tests/kotlin_classes.rs",
        "crates/core/kompoz/tests/kotlin_lazy.rs",
        "crates/core/kompoz/tests/kr/ui.kr",
    ];
    let mut client = Client::start(&["--no-rust-analyzer", "--no-shadow"], &root);
    initialize(&mut client, &root, Json::Null);
    for f in files {
        let path = root.join(f);
        let text = std::fs::read_to_string(&path).unwrap();
        let uri = kompoz_lsp::doc::path_to_uri(&path);
        let language = if f.ends_with(".kr") { "kotlin" } else { "rust" };
        let doc = open(&mut client, &uri, &text, language);
        let errors = |d: &[Json]| !d.iter().any(|x| x["source"].str() == "kompoz" && x["severity"].int() == 1);
        client.wait_for(&format!("{f}: no errors in its Kotlin"), &uri, 60, errors);
        let s = client.request("textDocument/documentSymbol", Json::object([("textDocument", doc.doc())]));
        client.check(&format!("{f}: its declarations as symbols"), !s.array().is_empty());
        client.notify("textDocument/didClose", Json::object([("textDocument", doc.doc())]));
    }
    finish(client.stop());
}

/// Compose's names in the Kotlin are the generator's errors naming KompozR's (`@Composable` → `@Kompozable`,
/// `import androidx.…` → `import dev.kompozr.…`), and their quick fixes write KompozR's: one each, one for the
/// whole file, and the file's as `source.fixAll` (an editor's fixes on save).
#[test]
fn compose_names_are_quick_fixes() {
    let f = Fixture::new();
    let mut client = Client::start(&["--no-rust-analyzer", "--no-shadow"], &f.0);
    initialize(&mut client, &f.0, Json::Null);
    let text = "import androidx.compose.runtime.Composable\nimport androidx.compose.material3.Text as T\n\n\
                @Composable\nfun Old() {\n    T(\"old\")\n}\n";
    let kt = open(&mut client, &f.uri("src/old.kr"), text, "kotlin");
    let uri = kt.uri.clone();
    client.wait_for("Compose's names: the generator's errors", &uri, 60, |d| {
        d.iter().filter(|x| x["source"].str() == "kompoz" && x["message"].str().contains("use `")).count() >= 3
    });
    let line = |n: usize| {
        Json::object([
            ("start", Json::object([("line", n.into()), ("character", 0.into())])),
            ("end", Json::object([("line", n.into()), ("character", 1.into())])),
        ])
    };
    let actions = |client: &mut Client, range: Json, only: Option<&str>| {
        let mut context = Json::object([("diagnostics", Json::Array(Vec::new()))]);
        if let Some(o) = only {
            context.set("only", Json::Array(vec![o.into()]));
        }
        client.request(
            "textDocument/codeAction",
            Json::object([("textDocument", kt.doc()), ("range", range), ("context", context)]),
        )
    };
    let new_texts = |a: &Json| -> Vec<String> {
        a["edit"]["changes"][uri.as_str()].array().iter().map(|e| e["newText"].str().to_string()).collect()
    };
    let r = actions(&mut client, line(3), None);
    let fix = r.array().iter().find(|a| a["title"].str() == "Use `@Kompozable`").cloned().unwrap_or_default();
    client.check(
        &format!("@Composable: a quick fix writing @Kompozable ({})", r.dump()),
        fix["kind"].str() == "quickfix" && new_texts(&fix) == ["Kompozable"],
    );
    let r = actions(&mut client, line(0), None);
    let fix = r.array().iter().find(|a| a["kind"].str() == "quickfix" && a["isPreferred"].as_bool() == Some(true));
    client.check(
        &format!("import androidx…Composable: the quick fix imports dev.kompozr.runtime.Kompozable ({})", r.dump()),
        fix.is_some_and(|a| new_texts(a) == ["import dev.kompozr.runtime.Kompozable"]),
    );
    let r = actions(&mut client, line(1), None);
    let fix = r.array().iter().find(|a| a["isPreferred"].as_bool() == Some(true));
    client.check(
        &format!("an aliased import: KompozR's, the alias kept ({})", r.dump()),
        fix.is_some_and(|a| new_texts(a) == ["import dev.kompozr.material3.Text as T"]),
    );
    let all = r.array().iter().find(|a| a["title"].str() == "Use KompozR's names throughout the file");
    client.check("and one for the whole file", all.is_some_and(|a| new_texts(a).len() == 3));
    let r = actions(&mut client, line(5), Some("source.fixAll"));
    client.check(
        &format!("source.fixAll: the file's ({})", r.dump()),
        r.array().len() == 1 && r[0]["kind"].str() == "source.fixAll.kompoz" && new_texts(&r[0]).len() == 3,
    );
    let r = actions(&mut client, line(5), None);
    client.check(&format!("nothing to fix on a line without errors ({})", r.dump()), r.array().is_empty());
    finish(client.stop());
}

/// (stage 20) A statement that does nothing, as Kotlin reports it, in the editor: a function's bare name is the
/// generator's error at the name ("function invocation `LazyColumn(...)` expected"), a value's a warning.
#[test]
fn unused_expressions_are_reported() {
    let f = Fixture::new();
    let mut client = Client::start(&["--no-rust-analyzer", "--no-shadow"], &f.0);
    initialize(&mut client, &f.0, Json::Null);
    let text = "@Kompozable\nfun Screen(count: Int) {\n    LazyColumn\n    count\n    Text(\"$count\")\n}\n";
    let kt = open(&mut client, &f.uri("src/unused.kr"), text, "kotlin");
    let uri = kt.uri.clone();
    client.wait_for("a bare name: the generator's error, a bare value: a warning", &uri, 60, |d| {
        d.iter().any(|x| x["message"].str().contains("function invocation `LazyColumn(...)` expected"))
            && d.iter().any(|x| x["message"].str().contains("the expression is unused"))
    });
    let d = client.diagnostics.get(&uri).cloned().unwrap_or_default();
    let at = |needle: &str| d.array().iter().find(|x| x["message"].str().contains(needle)).cloned().unwrap_or_default();
    let call = at("function invocation `LazyColumn(...)` expected");
    client.check(
        &format!("LazyColumn: an error on its name, line 3 ({})", call.dump()),
        call["severity"].int() == 1
            && call["source"].str() == "kompoz"
            && call["range"]["start"]["line"].int() == 2
            && call["range"]["start"]["character"].int() == 4,
    );
    let value = at("the expression is unused");
    client.check(
        &format!("count: a warning on line 4 ({})", value.dump()),
        value["severity"].int() == 2 && value["range"]["start"]["line"].int() == 3,
    );
    finish(client.stop());
}

/// (stage 20) A name several of KompozR's items have, as an editor that shows label details gets it: each candidate
/// a completion item of its own with its package — the table's pick first, said to be the default and importing
/// nothing, the others with their imports —, and the generator's error of a name the table leaves to the import
/// (`MediaInfo`) with one quick fix for each candidate, "Import dev.kompozr.….MediaInfo".
#[test]
fn names_several_items_have() {
    let f = Fixture::new();
    let mut client = Client::start(&["--no-rust-analyzer", "--no-shadow"], &f.0);
    let caps = Json::parse(
        r#"{"textDocument": {"completion": {"completionItem": {"labelDetailsSupport": true}},
            "codeAction": {"codeActionLiteralSupport": {"codeActionKind": {"valueSet": ["quickfix"]}}}}}"#,
    )
    .unwrap();
    let init = client.request(
        "initialize",
        Json::object([
            ("processId", Json::Null),
            ("rootUri", kompoz_lsp::doc::path_to_uri(&f.0).into()),
            ("capabilities", caps),
        ]),
    );
    client.notify("initialized", Json::new_object());
    client.check(
        "the server says it gives label details to an editor that shows them",
        init["capabilities"]["completionProvider"]["completionItem"]["labelDetailsSupport"].as_bool() == Some(true),
    );
    let text = "import dev.kompozr.foundation.Column\n\n@Kompozable\nfun Shared(info: MediaInfo) {\n    Imag\n}\n";
    let kt = open(&mut client, &f.uri("src/shared.kr"), text, "kotlin");
    let uri = kt.uri.clone();
    client.wait_for("a name several items have: the generator's error", &uri, 60, |d| {
        d.iter().any(|x| x["source"].str() == "kompoz" && x["message"].str().contains("more than one item"))
    });
    let r = client.request("textDocument/completion", kt.params(kt.at("    Imag", 8)));
    let images: Vec<(String, Vec<String>)> = r["items"]
        .array()
        .iter()
        .filter(|i| i["label"].str() == "Image")
        .map(|i| {
            let edits = i["additionalTextEdits"].array().iter().map(|e| e["newText"].str().to_string()).collect();
            (i["labelDetails"]["description"].str().to_string(), edits)
        })
        .collect();
    let from = |package: &str| images.iter().filter(|(p, _)| p == package).collect::<Vec<_>>();
    client.check(
        &format!("completion of `Image`: the pick first, the default, no import ({images:?})"),
        images.first().is_some_and(|(p, e)| p == "dev.kompozr.foundation · default" && e.is_empty())
            && from("dev.kompozr.foundation · default").iter().all(|(_, e)| e.is_empty()),
    );
    client.check(
        &format!("completion of `Image`: Coil's after it, with its import ({images:?})"),
        from("dev.kompozr.coil")
            == [&("dev.kompozr.coil".to_string(), vec!["import dev.kompozr.coil.Image\n".to_string()])],
    );
    client.check(
        &format!("completion of `Image`: no icon's name, no package twice with one signature ({images:?})"),
        !images.iter().any(|(p, _)| p.contains("icons")),
    );
    let line = kt.line_of("fun Shared");
    let range = Json::object([
        ("start", Json::object([("line", line.into()), ("character", 0.into())])),
        ("end", Json::object([("line", line.into()), ("character", 30.into())])),
    ]);
    let context = Json::object([("diagnostics", Json::Array(Vec::new()))]);
    let r = client.request(
        "textDocument/codeAction",
        Json::object([("textDocument", kt.doc()), ("range", range), ("context", context)]),
    );
    let fixes: Vec<(String, String)> = r
        .array()
        .iter()
        .map(|a| (a["title"].str().to_string(), a["edit"]["changes"][uri.as_str()][0]["newText"].str().to_string()))
        .collect();
    client.check(
        &format!("the error's quick fixes: an import for each candidate ({fixes:?})"),
        fixes
            == [
                (
                    "Import dev.kompozr.media.engine.MediaInfo".to_string(),
                    "\nimport dev.kompozr.media.engine.MediaInfo".to_string(),
                ),
                ("Import dev.kompozr.ui.MediaInfo".to_string(), "\nimport dev.kompozr.ui.MediaInfo".to_string()),
            ],
    );
    finish(client.stop());
}

/// (stage 20) Completing a callable writes its call's skeleton as Android Studio's completion does: to an editor that
/// takes snippets (VS Code, the JetBrains IDEs, Kate) a snippet with tab stops — `LazyColumn { $0 }`,
/// `Button(onClick = { $1 }) { $0 }` —, each overload whose required parameters differ an item of its own with them
/// beside its label; to one that doesn't, the parentheses and braces as plain text.
#[test]
fn completion_writes_call_skeletons() {
    let f = Fixture::new();
    for snippets in [true, false] {
        let mut client = Client::start(&["--no-rust-analyzer", "--no-shadow"], &f.0);
        let caps = Json::parse(&format!(
            r#"{{"textDocument": {{"completion": {{"completionItem":
                {{"labelDetailsSupport": true, "snippetSupport": {snippets}}}}}}}}}"#
        ))
        .unwrap();
        client.request(
            "initialize",
            Json::object([
                ("processId", Json::Null),
                ("rootUri", kompoz_lsp::doc::path_to_uri(&f.0).into()),
                ("capabilities", caps),
            ]),
        );
        client.notify("initialized", Json::new_object());
        let text = "@Kompozable\nfun Skeletons() {\n    LazyCol\n    Butto\n}\n";
        let kt = open(&mut client, &f.uri("src/skeletons.kr"), text, "kotlin");
        let calls = |client: &mut Client, needle: &str, label: &str| -> Vec<(String, String, Option<i64>)> {
            let r = client.request("textDocument/completion", kt.params(kt.at(needle, needle.len())));
            r["items"]
                .array()
                .iter()
                .filter(|i| i["label"].str() == label)
                .map(|i| {
                    let detail = i["labelDetails"]["detail"].str().to_string();
                    (detail, i["insertText"].str().to_string(), i["insertTextFormat"].as_i64())
                })
                .collect()
        };
        let lazy = calls(&mut client, "    LazyCol", "LazyColumn");
        let buttons = calls(&mut client, "    Butto", "Button");
        let call =
            |detail: &str, text: &str| (detail.to_string(), text.to_string(), if snippets { Some(2) } else { None });
        if snippets {
            client.check(
                &format!("a snippet: LazyColumn's trailing lambda ({lazy:?})"),
                lazy == [call("(…) {…}", "LazyColumn { $0 }")],
            );
            client.check(
                &format!("a snippet of each Button, its parameters beside it ({buttons:?})"),
                buttons
                    == [
                        call("(onClick: () -> Unit, …) {…}", "Button(onClick = { $1 }) { $0 }"),
                        call(
                            "(onClick: () -> Unit, shapes: ButtonShapes, …) {…}",
                            "Button(onClick = { $1 }, shapes = $2) { $0 }",
                        ),
                    ],
            );
        } else {
            client.check(
                &format!("no snippets: the braces as plain text ({lazy:?})"),
                lazy == [call("(…) {…}", "LazyColumn {}")],
            );
            client.check(
                &format!("no snippets: each Button's parentheses and braces ({buttons:?})"),
                buttons
                    == [
                        call("(onClick: () -> Unit, …) {…}", "Button() {}"),
                        call("(onClick: () -> Unit, shapes: ButtonShapes, …) {…}", "Button() {}"),
                    ],
            );
        }
        finish(client.stop());
    }
}

/// (stage 20) An import of KompozR's old root (`plyg.kompozr`) is a warning on its line naming the new import
/// (`dev.kompozr`), one per import line, and its quick fix writes it, an alias kept.
#[test]
fn old_root_imports_are_warnings_with_quick_fixes() {
    let f = Fixture::new();
    let mut client = Client::start(&["--no-rust-analyzer", "--no-shadow"], &f.0);
    initialize(&mut client, &f.0, Json::Null);
    let text = "import plyg.kompozr.material3.Text as T\nimport plyg.kompozr.runtime.*\nimport dev.kompozr.ui.Modifier\n\n\
                @Kompozable\nfun Old() {\n    T(\"old\")\n}\n";
    let kt = open(&mut client, &f.uri("src/old.kr"), text, "kotlin");
    let uri = kt.uri.clone();
    let old = |x: &Json| x["source"].str() == "kompoz" && x["message"].str().contains("imports are deprecated");
    client.wait_for("the old root's imports: warnings", &uri, 60, |d| d.iter().filter(|x| old(x)).count() >= 2);
    let diags: Vec<Json> = client.diagnostics.get(&uri).map(|d| d.array().to_vec()).unwrap_or_default();
    let warnings: Vec<&Json> = diags.iter().filter(|x| old(x)).collect();
    client.check(
        &format!("one warning per old import line, on its line ({})", Json::Array(diags.clone()).dump()),
        warnings.len() == 2
            && warnings.iter().all(|w| w["severity"].as_i64() == Some(2))
            && warnings[0]["range"]["start"]["line"].as_i64() == Some(0)
            && warnings[1]["range"]["start"]["line"].as_i64() == Some(1)
            && warnings[0]["message"].str().starts_with("`plyg.kompozr.material3` is now `dev.kompozr.material3`"),
    );
    client.check(
        &format!("no error: the old imports translate ({})", Json::Array(diags.clone()).dump()),
        !diags.iter().any(|x| x["severity"].as_i64() == Some(1)),
    );
    let range = Json::object([
        ("start", Json::object([("line", 0.into()), ("character", 0.into())])),
        ("end", Json::object([("line", 0.into()), ("character", 1.into())])),
    ]);
    let context = Json::object([("diagnostics", Json::Array(Vec::new()))]);
    let r = client.request(
        "textDocument/codeAction",
        Json::object([("textDocument", kt.doc()), ("range", range), ("context", context)]),
    );
    let new_texts = |a: &Json| -> Vec<String> {
        a["edit"]["changes"][uri.as_str()].array().iter().map(|e| e["newText"].str().to_string()).collect()
    };
    let fix = r.array().iter().find(|a| a["kind"].str() == "quickfix" && a["isPreferred"].as_bool() == Some(true));
    client.check(
        &format!("the quick fix writes the new import, its alias left as it is ({})", r.dump()),
        fix.is_some_and(|a| new_texts(a) == ["import dev.kompozr.material3.Text"]),
    );
    finish(client.stop());
}

/// (stage 20) An app with KompozR libraries, for the compatibility warnings of its `Cargo.toml`: under the target's
/// temporary directory, `app/` (its manifest, its `Cargo.lock` where `lock` gives one), the packages its lock file
/// names as a directory source (`vendor/`, which `.cargo/config.toml` puts in the registry's place: cargo resolves
/// offline, fetching nothing) — a stand-in core 0.3.0 (`kompoz` with the tested set and the matrix beside its
/// manifest, `kompoz-runtime`) and `kompoz-camera` 0.3.1 (for core 0.3) and 0.4.0 (for core 0.4) —, and a cargo home
/// of its own (`home/`) where the registry's sources have the umbrella, as after a build from the registry.
struct CompatFixture(PathBuf);

const COMPAT_SET: &str = "kompoz-set 1\nset\t0.3.0\ncore\t0.3.0\ncrate\tkompoz\t0.3.0\tcore\t-\t-\n\
                          crate\tkompoz-runtime\t0.3.0\tcore\t-\t-\ncrate\tkompoz-camera\t0.3.1\tlibrary\tcamera\t0.3\n";
const COMPAT_MATRIX: &str = "kompoz-compat-matrix 1\ntested\tkompoz-camera\t0.3.0\t0.3.0\n\
                             tested\tkompoz-camera\t0.3.1\t0.3.0\ntested\tkompoz-camera\t0.4.0\t0.4.0\n";
const COMPAT_MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n\n\
                               [dependencies]\n# KompozR\nkompoz = \"0.3\"\nkompoz-camera = \"0.4\"   # the camera\n";

impl CompatFixture {
    /// The checksum the lock file and the directory source both give a package (any, as long as they agree).
    fn checksum(name: &str, version: &str) -> String {
        let hex: String = format!("{name}{version}").bytes().map(|b| format!("{b:02x}")).collect();
        format!("{hex:0<64}")[..64].to_string()
    }

    /// A lock file's record of a registry package.
    fn locked(name: &str, version: &str, deps: &[&str]) -> String {
        let deps = match deps {
            [] => String::new(),
            deps => format!("dependencies = [\n{}]\n", deps.iter().map(|d| format!(" \"{d}\",\n")).collect::<String>()),
        };
        format!(
            "[[package]]\nname = \"{name}\"\nversion = \"{version}\"\nsource = \
             \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"{}\"\n{deps}\n",
            CompatFixture::checksum(name, version)
        )
    }

    /// The lock file of the app depending on `kompoz` and `camera` (a version of `kompoz-camera`).
    fn lock(camera: &str) -> String {
        format!(
            "# This file is automatically @generated by Cargo.\n# It is not intended for manual editing.\nversion = 4\n\n\
             [[package]]\nname = \"app\"\nversion = \"0.1.0\"\ndependencies = [\n \"kompoz\",\n \"kompoz-camera\",\n]\n\n{}{}{}",
            CompatFixture::locked("kompoz", "0.3.0", &["kompoz-runtime"]),
            CompatFixture::locked("kompoz-camera", camera, &[]),
            CompatFixture::locked("kompoz-runtime", "0.3.0", &[]),
        )
    }

    fn new(manifest: &str, lock: Option<&str>) -> CompatFixture {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("lsp-compat-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let write = |rel: &str, text: &str| {
            let file = dir.join(rel);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        };
        let package = |name: &str, version: &str, metadata: &str, deps: &str| {
            let at = format!("vendor/{name}-{version}");
            write(
                &format!("{at}/Cargo.toml"),
                &format!(
                    "[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2021\"\n\n\
                     [package.metadata.kompoz]\n{metadata}\n\n[dependencies]\n{deps}"
                ),
            );
            write(&format!("{at}/src/lib.rs"), "");
            let sum = CompatFixture::checksum(name, version);
            write(&format!("{at}/.cargo-checksum.json"), &format!("{{\"files\":{{}},\"package\":\"{sum}\"}}"));
        };
        package("kompoz", "0.3.0", "part = \"core\"", "kompoz-runtime = \"0.3.0\"\n");
        package("kompoz-runtime", "0.3.0", "part = \"core\"", "");
        package("kompoz-camera", "0.3.1", "part = \"library\"\ncore = \"0.3\"", "");
        package("kompoz-camera", "0.4.0", "part = \"library\"\ncore = \"0.4\"", "");
        // (the umbrella's files: beside its manifest, and in the cargo home's registry sources)
        for umbrella in ["vendor/kompoz-0.3.0", "home/registry/src/index.example-0000/kompoz-0.3.0"] {
            write(&format!("{umbrella}/kompoz-set.txt"), COMPAT_SET);
            write(&format!("{umbrella}/compat-matrix.txt"), COMPAT_MATRIX);
        }
        write("home/registry/src/index.example-0000/kompoz-0.3.0/Cargo.toml", "[package]\nname = \"kompoz\"\n");
        write(
            ".cargo/config.toml",
            "[source.crates-io]\nreplace-with = \"vendored\"\n\n[source.vendored]\ndirectory = \"vendor\"\n",
        );
        write("app/Cargo.toml", manifest);
        write("app/src/lib.rs", "");
        if let Some(lock) = lock {
            write("app/Cargo.lock", lock);
        }
        CompatFixture(dir.canonicalize().unwrap())
    }

    fn app(&self) -> PathBuf {
        self.0.join("app")
    }

    fn client(&self) -> Client {
        let app = self.app();
        let mut client = Client::start_with(
            &["--no-rust-analyzer", "--no-shadow"],
            &app,
            &[("CARGO_HOME", self.0.join("home").as_path())],
        );
        initialize(&mut client, &app, Json::Null);
        client
    }

    fn uri(&self) -> String {
        kompoz_lsp::doc::path_to_uri(&self.app().join("Cargo.toml"))
    }
}

impl Drop for CompatFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A text with LSP's edits (of one line each) made.
fn edited(text: &str, edits: &[Json]) -> String {
    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    let mut edits: Vec<&Json> = edits.iter().collect();
    edits.sort_by_key(|e| {
        std::cmp::Reverse((e["range"]["start"]["line"].int(), e["range"]["start"]["character"].int()))
    });
    for e in edits {
        let (from, to) = (&e["range"]["start"], &e["range"]["end"]);
        assert_eq!(from["line"].int(), to["line"].int());
        let line = &mut lines[from["line"].int() as usize];
        line.replace_range(from["character"].int() as usize..to["character"].int() as usize, e["newText"].str());
    }
    lines.join("\n")
}

fn manifest_actions(client: &mut Client, doc: &Text, needle: &str) -> Json {
    let at = doc.at(needle, 0);
    client.request(
        "textDocument/codeAction",
        Json::object([
            ("textDocument", doc.doc()),
            ("range", Json::object([("start", at.clone()), ("end", at)])),
            ("context", Json::object([("diagnostics", Json::Array(Vec::new()))])),
        ]),
    )
}

/// (stage 20) A `Cargo.toml` opened in an editor: the library that doesn't go with the app's core is an error on its
/// dependency's version, from `kompoz`, saying what `kompoz doctor` says; its preferred quick fix sets the version
/// `kompoz add` would choose, and the error is gone. From the app's resolved graph (its lock file as the manifest
/// asks: `cargo metadata --locked --offline`).
#[test]
fn a_manifests_library_for_another_core_is_an_error_with_a_quick_fix() {
    let f = CompatFixture::new(COMPAT_MANIFEST, Some(&CompatFixture::lock("0.4.0")));
    let mut client = f.client();
    let uri = f.uri();
    let mut doc = open(&mut client, &uri, COMPAT_MANIFEST, "toml");
    client.wait_for("the library for another core: an error on its line", &uri, 120, |d| d.len() == 1);
    let d = client.diagnostics.get(&uri).cloned().unwrap_or_default();
    let d = &d[0];
    let line = doc.line_of("kompoz-camera");
    let column = doc.lines[line].find("\"0.4\"").unwrap();
    client.check(
        &format!("on the version's string, an error from kompoz with its code ({})", d.dump()),
        d["range"]["start"]["line"].int() == line as i64
            && d["range"]["start"]["character"].int() == column as i64
            && d["range"]["end"]["character"].int() == column as i64 + 5
            && d["severity"].int() == 1
            && d["source"].str() == "kompoz"
            && d["code"].str() == "other-core",
    );
    client.check(
        &format!("saying what `kompoz doctor` says ({})", d["message"].str()),
        d["message"].str()
            == "kompoz-camera 0.4.0: works with KompozR's core 0.4, the app's is 0.3.0\n→ use kompoz-camera 0.3.1, \
                the newest one tested with core 0.3.0 (`cargo update -p kompoz-camera --precise 0.3.1`, its \
                requirement in Cargo.toml changed where it doesn't take 0.3.1), or a core it takes (0.4)",
    );
    let actions = manifest_actions(&mut client, &doc, "kompoz-camera");
    let titles: Vec<&str> = actions.array().iter().map(|a| a["title"].str()).collect();
    client.check(
        &format!("two quick fixes: the version for the app's core (preferred), the core it takes ({titles:?})"),
        titles
            == [
                "Use kompoz-camera 0.3.1, the newest one tested with core 0.3.0",
                "Use KompozR's core 0.4.0, which kompoz-camera 0.4.0 works with",
            ]
            && actions.array().iter().all(|a| a["kind"].str() == "quickfix" && a["diagnostics"][0] == *d)
            && actions[0]["isPreferred"].as_bool() == Some(true)
            && actions[1]["isPreferred"].is_null(),
    );
    let raised = edited(COMPAT_MANIFEST, actions[1]["edit"]["changes"][uri.as_str()].array());
    client.check(
        &format!("the core's fix edits the core's dependency ({raised:?})"),
        raised == COMPAT_MANIFEST.replace("kompoz = \"0.3\"", "kompoz = \"0.4.0\""),
    );
    let none = manifest_actions(&mut client, &doc, "kompoz = ");
    client.check(&format!("no fix on a line without a problem ({})", none.dump()), none.array().is_empty());
    // The preferred fix applied, as the editor applies it: the version alone changes, the comments stay.
    let edits = actions[0]["edit"]["changes"][uri.as_str()].array().to_vec();
    let fixed = edited(COMPAT_MANIFEST, &edits);
    client.check(
        &format!("the fix sets the version, the rest of the file as it was ({fixed:?})"),
        fixed
            == COMPAT_MANIFEST
                .replace("kompoz-camera = \"0.4\"   # the camera", "kompoz-camera = \"0.3.1\"   # the camera"),
    );
    doc.replace(&mut client, "\"0.4\"", "\"0.3.1\"");
    client.wait_for("the fix applied: no diagnostic left", &uri, 60, |d| d.is_empty());
    // (and written as it was again: the graph's error again)
    doc.replace(&mut client, "\"0.3.1\"", "\"0.4\"");
    client.wait_for("the version as it was: the error again", &uri, 60, |d| d.len() == 1);
    let hover = client.request("textDocument/hover", doc.params(doc.at("kompoz-camera", 2)));
    client.check("nothing else is answered of a manifest", hover.is_null());
    client.check(&format!("nothing logged ({:?})", client.logs), client.logs.is_empty());
    finish(client.stop());
}

/// (stage 20) Where cargo can't give the graph offline — the manifest asks what the lock file hasn't —, the
/// dependencies are checked as written, against the lock file's core and the matrix of the umbrella in cargo's home;
/// saved with the fix, nothing is left. Before an app's first build (no lock file) nothing is known: nothing is
/// said of the manifest, and the server logs why, once.
#[test]
fn a_manifest_cargo_cant_resolve_is_checked_as_written() {
    // (the lock file is of the app before `kompoz-camera = "0.4"` was written)
    let f = CompatFixture::new(COMPAT_MANIFEST, Some(&CompatFixture::lock("0.3.1")));
    let mut client = f.client();
    let uri = f.uri();
    let mut doc = open(&mut client, &uri, COMPAT_MANIFEST, "toml");
    client.wait_for("as written: the library for another core, an error", &uri, 120, |d| {
        d.len() == 1 && d[0]["code"].str() == "other-core" && d[0]["severity"].int() == 1
    });
    let message = client.diagnostics.get(&uri).map(|d| d[0]["message"].str().to_string()).unwrap_or_default();
    client.check(
        &format!("by the matrix: the cores its version was tested with ({message})"),
        message.starts_with(
            "kompoz-camera 0.4.0: was tested with KompozR's core 0.4.0, the app's is 0.3.0\n→ use kompoz-camera \
             0.3.1, the newest one tested with core 0.3.0",
        ),
    );
    let actions = manifest_actions(&mut client, &doc, "kompoz-camera");
    client.check(
        &format!("the same preferred fix ({})", actions.dump()),
        actions[0]["isPreferred"].as_bool() == Some(true)
            && actions[0]["edit"]["changes"][uri.as_str()][0]["newText"].str() == "0.3.1",
    );
    doc.replace(&mut client, "\"0.4\"", "\"0.3.1\"");
    client.wait_for("the fix applied: no diagnostic left", &uri, 60, |d| d.is_empty());
    // Saved: the lock file is what the manifest asks again, the graph resolves, and it goes together.
    std::fs::write(f.app().join("Cargo.toml"), doc.lines.join("\n")).unwrap();
    client.notify("textDocument/didSave", Json::object([("textDocument", doc.doc())]));
    doc.replace(&mut client, "# KompozR", "# KompozR's");
    client.wait_for("saved with the fix: still nothing", &uri, 60, |d| d.is_empty());
    client.check(&format!("nothing logged ({:?})", client.logs), client.logs.is_empty());
    finish(client.stop());

    let f = CompatFixture::new(COMPAT_MANIFEST, None);
    let mut client = f.client();
    let uri = f.uri();
    let doc = open(&mut client, &uri, COMPAT_MANIFEST, "toml");
    client.wait_for("before the first build: nothing said of the manifest", &uri, 120, |d| d.is_empty());
    let actions = manifest_actions(&mut client, &doc, "kompoz-camera");
    client.check("and no fix", actions.array().is_empty());
    client.check(
        &format!("the server logs why, once ({:?})", client.logs),
        client.logs.len() == 1
            && client.logs[0].contains("isn't checked until cargo has resolved the app once")
            && client.logs[0].contains("Cargo.toml"),
    );
    client.check("no lock file written", !f.app().join("Cargo.lock").exists());
    finish(client.stop());
}

/// (stage 20) A name that needs a library the app hasn't: rustc's error of the umbrella's marker of a feature that
/// is off ("`Icons.Filled.Add` needs the `icons` library (feature `icons` of `kompoz`)", a `compile_error!`, which
/// has no code) reaches the editor with the code `missing-library` and a quick fix, *Add the `icons` library*, that
/// edits the app's Cargo.toml as `kompoz add icons` does; with it written, the error is gone.
///
/// The app here calls the marker itself, in Rust, where the Kotlin syntax's output calls it; its `kompoz` is a
/// stand-in with the umbrella's own markers (`crates/core/kompoz/src/libraries.rs`, the generated file) and nothing
/// else, so that rust-analyzer's `cargo check` of it is short. The error is rustc's, through rust-analyzer.
#[test]
fn a_missing_library_is_added_by_its_quick_fix() {
    if !rust_analyzer_runs() {
        assert!(
            std::env::var("KOMPOZ_RUST_ANALYZER_REQUIRED").as_deref() != Ok("1"),
            "no rust-analyzer (rust-analyzer --version doesn't run) and KOMPOZ_RUST_ANALYZER_REQUIRED=1"
        );
        println!("skipped: no rust-analyzer (rust-analyzer --version doesn't run)");
        return;
    }
    let _one = ANALYZER.lock().unwrap_or_else(|e| e.into_inner());
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("lsp-library-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("kompoz/src")).unwrap();
    let dir = dir.canonicalize().unwrap();
    let markers =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/core/kompoz/src/libraries.rs").canonicalize().unwrap();
    const MANIFEST: &str = "[package]\nname = \"needs_fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n\n\
                            [dependencies]\n# KompozR\nkompoz = { path = \"kompoz\", features = [\"material3\"] }   # the umbrella\n";
    const SOURCE: &str = "//! An app with Material 3 and without the icons.\n\npub fn one() -> i32 {\n    1\n}\n\n\
                          kompoz::__kompoz_feature_icons!(\"Icons.Filled.Add\");\n";
    std::fs::write(dir.join("Cargo.toml"), MANIFEST).unwrap();
    std::fs::write(dir.join("src/lib.rs"), SOURCE).unwrap();
    std::fs::write(
        dir.join("kompoz/Cargo.toml"),
        "[package]\nname = \"kompoz\"\nversion = \"0.4.0\"\nedition = \"2021\"\n\n[features]\nmaterial3 = []\nicons = []\n\n\
         [lints.rust]\nunexpected_cfgs = \"allow\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("kompoz/src/lib.rs"),
        format!("#![allow(dead_code)]\n#[path = {markers:?}]\nmod libraries;\n"),
    )
    .unwrap();

    let mut client = Client::start(&["--no-shadow"], &dir);
    let options = Json::parse(
        r#"{"cargo": {"buildScripts": {"enable": false}}, "procMacro": {"enable": false},
            "cachePriming": {"enable": false}, "check": {"extraArgs": ["--offline"]}}"#,
    )
    .unwrap();
    initialize(&mut client, &dir, options);
    let uri = kompoz_lsp::doc::path_to_uri(&dir.join("src/lib.rs"));
    let manifest_uri = kompoz_lsp::doc::path_to_uri(&dir.join("Cargo.toml"));
    let rs = open(&mut client, &uri, SOURCE, "rust");
    client.notify("textDocument/didSave", Json::object([("textDocument", rs.doc())]));
    let line = rs.line_of("__kompoz_feature_icons") as i64;
    let missing = move |d: &[Json]| {
        d.iter().any(|x| {
            x["code"].str() == "missing-library"
                && x["range"]["start"]["line"].int() == line
                && x["message"]
                    .str()
                    .contains("`Icons.Filled.Add` needs the `icons` library (feature `icons` of `kompoz`)")
        })
    };
    client.wait_for("rustc's error of the marker, with the code of a missing library", &uri, 300, missing);
    let said = client.diagnostics.get(&uri).cloned().unwrap_or_default();
    let d = said.array().iter().find(|x| x["code"].str() == "missing-library").cloned().unwrap_or_default();
    let actions = client.request(
        "textDocument/codeAction",
        Json::object([
            ("textDocument", rs.doc()),
            ("range", d["range"].clone()),
            ("context", Json::object([("diagnostics", Json::Array(vec![d.clone()]))])),
        ]),
    );
    let fix =
        actions.array().iter().find(|a| a["title"].str() == "Add the `icons` library").cloned().unwrap_or_default();
    client.check(
        &format!("its quick fix, the preferred one, of that diagnostic ({})", actions.dump()),
        fix["kind"].str() == "quickfix" && fix["isPreferred"].as_bool() == Some(true) && fix["diagnostics"][0] == d,
    );
    let edits = fix["edit"]["changes"][manifest_uri.as_str()].array().to_vec();
    let fixed = edited(MANIFEST, &edits);
    client.check(
        &format!("it writes the feature as `kompoz add icons` does, the rest of the manifest as it was ({fixed:?})"),
        fixed == MANIFEST.replace("[\"material3\"]", "[\"material3\", \"icons\"]"),
    );
    // Written and saved (as the editor applies a workspace edit): cargo's next check has the feature.
    std::fs::write(dir.join("Cargo.toml"), &fixed).unwrap();
    client.notify("textDocument/didSave", Json::object([("textDocument", rs.doc())]));
    client.wait_for("with the library added: no error", &uri, 300, |d| d.is_empty());
    let again = client.request(
        "textDocument/codeAction",
        Json::object([
            ("textDocument", rs.doc()),
            ("range", d["range"].clone()),
            ("context", Json::object([("diagnostics", Json::Array(Vec::new()))])),
        ]),
    );
    client.check(
        &format!("and no fix to offer ({})", again.dump()),
        !again.array().iter().any(|a| a["title"].str().starts_with("Add the `")),
    );
    let failures = client.stop();
    let _ = std::fs::remove_dir_all(&dir);
    finish(failures);
}
