import { test } from "node:test";
import * as assert from "node:assert/strict";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import {
    findServer, foldersOf, hasKompoz, installDirectories, isManifest, namesKompozR, notFoundMessage, onPath, Options, proxiesRust,
    serverArguments, startsServer, targetDirectories, workspaceOf,
} from "../src/server";

function scratch(): string {
    return fs.mkdtempSync(path.join(os.tmpdir(), "kompozr-vscode-"));
}

function built(file: string, seconds: number): string {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, "#!/bin/sh\n", { mode: 0o755 });
    fs.utimesSync(file, seconds, seconds);
    return file;
}

test("kompoz-lsp is the newest built in a workspace target, else on PATH, else in Cargo's bin, else none", () => {
    const root = scratch();
    try {
        const folder = path.join(root, "ws");
        fs.mkdirSync(folder);
        const home = path.join(root, "home");
        const bin = path.join(root, "bin");
        // (the install directories the scratch's: the machine's own, /usr/local/bin, may have a kompoz-lsp)
        const installed = [path.join(home, ".cargo", "bin"), path.join(home, ".local", "bin")];
        const where = { setting: "", env: { PATH: bin }, folders: [folder], platform: "linux" as const, installed };
        const none = findServer(where);
        assert.equal(none.server, undefined);  // (nothing to start)
        assert.equal(none.set, undefined);
        assert.deepEqual(none.looked, [path.join(folder, "target"), "PATH", ...installed]);
        assert.match(notFoundMessage(none), /kompoz-lsp not found\. .*Looked in: .*target, PATH, .*\.cargo.bin.*cargo install --path editors\/kompoz-lsp.*kompozr\.server\.path/);
        const local = built(path.join(home, ".local", "bin", "kompoz-lsp"), 1000);
        assert.equal(findServer(where).server, local);
        const cargo = built(path.join(home, ".cargo", "bin", "kompoz-lsp"), 1000);
        assert.equal(findServer(where).server, cargo);
        const onPathToo = built(path.join(bin, "kompoz-lsp"), 1000);
        assert.equal(findServer(where).server, onPathToo);
        assert.equal(findServer({ ...where, platform: "win32" }).server, undefined);  // (kompoz-lsp.exe there)
        const debug = built(path.join(folder, "target", "debug", "kompoz-lsp"), 1000);
        assert.equal(findServer(where).server, debug);
        const release = built(path.join(folder, "target", "release", "kompoz-lsp"), 2000);
        assert.equal(findServer(where).server, release);
        fs.utimesSync(debug, 3000, 3000);
        assert.equal(findServer(where).server, debug);
        // A custom profile's, and a target triple's profile's (cargo build --target).
        const profile = built(path.join(folder, "target", "release-lto", "kompoz-lsp"), 4000);
        assert.equal(findServer(where).server, profile);
        const triple = built(path.join(folder, "target", "x86_64-unknown-linux-gnu", "release", "kompoz-lsp"), 5000);
        assert.equal(findServer(where).server, triple);
        // (not a triple's: a profile's own subdirectories are left alone; and not executable)
        built(path.join(folder, "target", "debug", "deps", "kompoz-lsp"), 9000);
        assert.equal(findServer(where).server, triple);
        fs.chmodSync(triple, 0o644);
        assert.equal(findServer(where).server, profile);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test("one set in the setting or KOMPOZ_LSP is that one, where it is a program; else none, not another", () => {
    const root = scratch();
    try {
        const folder = path.join(root, "ws");
        built(path.join(folder, "target", "debug", "kompoz-lsp"), 1000);
        const set = built(path.join(root, "opt", "kompoz-lsp"), 1000);
        const bin = path.join(root, "bin");
        const where = { setting: "", env: { PATH: bin }, folders: [folder], platform: "linux" as const, installed: [] };
        assert.equal(findServer({ ...where, env: { ...where.env, KOMPOZ_LSP: set } }).server, set);
        assert.equal(findServer({ ...where, setting: ` ${set} `, env: { KOMPOZ_LSP: "/nowhere/kompoz-lsp" } }).server, set);
        const missing = findServer({ ...where, env: { KOMPOZ_LSP: "/nowhere/kompoz-lsp" } });
        assert.equal(missing.server, undefined);
        assert.deepEqual(missing.set, { by: "KOMPOZ_LSP", value: "/nowhere/kompoz-lsp" });
        assert.match(notFoundMessage(missing), /KOMPOZ_LSP is \/nowhere\/kompoz-lsp, which isn't there or isn't a program/);
        const notProgram = path.join(root, "opt", "plain");
        fs.writeFileSync(notProgram, "");
        assert.deepEqual(findServer({ ...where, setting: notProgram }).set, { by: "kompozr.server.path", value: notProgram });
        // A relative path is the first workspace folder's; a name is looked for on PATH.
        assert.equal(findServer({ ...where, setting: path.join("target", "debug", "kompoz-lsp") }).server, path.join(folder, "target", "debug", "kompoz-lsp"));
        assert.equal(findServer({ ...where, setting: "kompoz-lsp" }).server, undefined);
        const onPathToo = built(path.join(bin, "kompoz-lsp"), 1000);
        assert.equal(findServer({ ...where, setting: "kompoz-lsp" }).server, onPathToo);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test("the target directories: the folders', their Cargo workspace's above, a Cargo project's in them, CARGO_TARGET_DIR's", () => {
    const root = scratch();
    try {
        const workspace = path.join(root, "ws");
        const member = path.join(workspace, "crates", "app");
        fs.mkdirSync(member, { recursive: true });
        fs.writeFileSync(path.join(workspace, "Cargo.toml"), "[workspace]\n");
        const checkout = path.join(member, "kompozr");
        fs.mkdirSync(checkout);
        fs.writeFileSync(path.join(checkout, "Cargo.toml"), "[workspace]\n");
        fs.mkdirSync(path.join(member, "assets"));  // (no Cargo.toml: not a project)
        assert.deepEqual(targetDirectories({ env: {}, folders: [member] }), [
            path.join(member, "target"), path.join(workspace, "target"), path.join(checkout, "target"),
        ]);
        assert.deepEqual(targetDirectories({ env: { CARGO_TARGET_DIR: "/shared" }, folders: [workspace] }), [path.join(workspace, "target"), "/shared"]);
        assert.deepEqual(targetDirectories({ env: { CARGO_BUILD_TARGET_DIR: "out" }, folders: [workspace] }), [
            path.join(workspace, "target"), path.join(workspace, "out"),
        ]);
        // Built in the workspace's target, from a member opened on its own; and in CARGO_TARGET_DIR.
        const inWorkspace = built(path.join(workspace, "target", "debug", "kompoz-lsp"), 1000);
        const where = { setting: "", env: {}, folders: [member], platform: "linux" as const, installed: [] };
        assert.equal(findServer(where).server, inWorkspace);
        const shared = built(path.join(root, "shared-target", "debug", "kompoz-lsp"), 2000);
        assert.equal(findServer({ ...where, env: { CARGO_TARGET_DIR: path.join(root, "shared-target") } }).server, shared);
        const inCheckout = built(path.join(checkout, "target", "release", "kompoz-lsp"), 3000);
        assert.equal(findServer(where).server, inCheckout);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

interface LookupCase {
    name: string;
    files: Record<string, string | number>;
    folders: string[];
    open: string;
    env?: Record<string, string>;
    rawEnv?: Record<string, string>;
    setting?: string;
    workspace: string | null;
    server: string | null;
    looked?: string[];
}

// editors/server-lookup.json: the rule both editors find kompoz-lsp by, and its cases, which the JetBrains plugin's
// tests run too. (out/test/ is where this runs from.)
test("kompoz-lsp is found for a file as editors/server-lookup.json says", () => {
    const lookup = JSON.parse(fs.readFileSync(path.join(__dirname, "..", "..", "..", "server-lookup.json"), "utf8")) as { cases: LookupCase[] };
    assert.ok(lookup.cases.length > 0);
    for (const c of lookup.cases) {
        const root = scratch();
        try {
            const at = (p: string) => path.join(root, ...p.split("/"));
            for (const [file, value] of Object.entries(c.files)) {
                if (typeof value === "number") {
                    built(at(file), value);
                } else {
                    fs.mkdirSync(path.dirname(at(file)), { recursive: true });
                    fs.writeFileSync(at(file), value);
                }
            }
            const env: NodeJS.ProcessEnv = { PATH: at("none") };
            for (const [key, value] of Object.entries(c.env ?? {})) env[key] = at(value);
            Object.assign(env, c.rawEnv ?? {});
            const open = at(c.open);
            assert.equal(workspaceOf(open), c.workspace === null ? undefined : at(c.workspace), c.name);
            const found = findServer({ setting: c.setting ?? "", env, folders: c.folders.map(at), file: open, platform: "linux", installed: [] });
            assert.equal(found.server, c.server === null ? undefined : at(c.server), c.name);
            if (c.looked) assert.deepEqual(found.looked, c.looked.map((p) => (p === "PATH" ? "PATH" : at(p))), c.name);
        } finally {
            fs.rmSync(root, { recursive: true, force: true });
        }
    }
});

test("the workspace folders a file is in", () => {
    assert.deepEqual(foldersOf("/p/a/src/x.kr", ["/p/a", "/p/b", "/p"]), ["/p/a", "/p"]);
    assert.deepEqual(foldersOf("/notes/x.kr", ["/p/a"]), []);
    assert.deepEqual(foldersOf("/p/ab/x.kr", ["/p/a"]), []);
});

test("the install directories: Cargo's first, then the platform's own", () => {
    assert.deepEqual(installDirectories({ HOME: "/h" }, "linux"), [
        "/h/.cargo/bin", "/h/.local/bin", "/h/.nix-profile/bin", "/usr/local/bin", "/home/linuxbrew/.linuxbrew/bin",
    ]);
    assert.deepEqual(installDirectories({ HOME: "/h", CARGO_HOME: "/c", CARGO_INSTALL_ROOT: "/i" }, "darwin"), [
        "/i/bin", "/c/bin", "/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin", "/h/.local/bin",
    ]);
    assert.deepEqual(installDirectories({ USERPROFILE: "/u", LOCALAPPDATA: "/l", HOME: "/h" }, "win32"), [
        path.join("/u", ".cargo", "bin"), path.join("/u", "scoop", "shims"), path.join("/l", "Microsoft", "WinGet", "Links"),
    ]);
    assert.deepEqual(installDirectories({}, "linux"), ["/usr/local/bin", "/home/linuxbrew/.linuxbrew/bin"]);
});

const base: Options = { mode: "auto", rustAnalyzerExtension: false, rustAnalyzerPath: "", shadow: true, extraArgs: [] };

test("the auto mode proxies rust-analyzer unless its extension is installed", () => {
    assert.ok(proxiesRust({ mode: "auto", rustAnalyzerExtension: false }));
    assert.ok(!proxiesRust({ mode: "auto", rustAnalyzerExtension: true }));
    assert.ok(proxiesRust({ mode: "kompozr", rustAnalyzerExtension: true }));
    assert.ok(!proxiesRust({ mode: "off", rustAnalyzerExtension: false }));
});

test("the server is started with --lsp, the rust-analyzer it runs or none, the shadow bridge's, then the extra arguments", () => {
    assert.deepEqual(serverArguments(base), ["--lsp"]);
    assert.deepEqual(serverArguments({ ...base, rustAnalyzerExtension: true }), ["--lsp", "--no-rust-analyzer"]);
    assert.deepEqual(serverArguments({ ...base, mode: "kompozr", rustAnalyzerExtension: true }), ["--lsp"]);
    assert.deepEqual(serverArguments({ ...base, mode: "off" }), ["--lsp", "--no-rust-analyzer"]);
    assert.deepEqual(serverArguments({ ...base, rustAnalyzerPath: " /ra " }), [
        "--lsp", "--rust-analyzer", "/ra", "--shadow-rust-analyzer", "/ra",
    ]);
    // (no rust-analyzer in front, but the shadow bridge still runs one)
    assert.deepEqual(serverArguments({ ...base, mode: "off", rustAnalyzerPath: "/ra" }), [
        "--lsp", "--no-rust-analyzer", "--shadow-rust-analyzer", "/ra",
    ]);
    assert.deepEqual(serverArguments({ ...base, shadow: false, rustAnalyzerPath: "/ra" }), ["--lsp", "--rust-analyzer", "/ra", "--no-shadow"]);
    assert.deepEqual(serverArguments({ ...base, mode: "off", shadow: false }), ["--lsp", "--no-rust-analyzer", "--no-shadow"]);
    assert.deepEqual(serverArguments({ ...base, extraArgs: ["--log-file", "/tmp/ra.log"] }), ["--lsp", "--log-file", "/tmp/ra.log"]);
});

test("the rust-analyzer extension's own server runs the shadow bridge only when none is set", () => {
    const withExtension = { ...base, rustAnalyzerExtension: true, bundledRustAnalyzer: "/ext/server/rust-analyzer" };
    assert.deepEqual(serverArguments(withExtension), ["--lsp", "--no-rust-analyzer", "--shadow-rust-analyzer", "/ext/server/rust-analyzer"]);
    assert.deepEqual(serverArguments({ ...withExtension, rustAnalyzerPath: "/ra" }), [
        "--lsp", "--no-rust-analyzer", "--shadow-rust-analyzer", "/ra",
    ]);
    assert.deepEqual(serverArguments({ ...withExtension, shadow: false }), ["--lsp", "--no-rust-analyzer", "--no-shadow"]);
});

test("Rust sources with kompoz! are told from plain Rust", () => {
    assert.ok(hasKompoz("kompoz! {\n    fun A() {}\n}\n"));
    assert.ok(hasKompoz("let page = kompoz!(Text(\"a\"));"));
    assert.ok(hasKompoz("kompoz::kompoz_file!(\"src/main.kr\");"));
    assert.ok(!hasKompoz("fn main() { println!(\"kompoz\"); }"));
    assert.ok(!hasKompoz("my_kompoz! { }"));
});

test("a .kr file starts the server; a Rust source does with kompoz! in it, or always while proxying rust-analyzer", () => {
    const plain = () => "fn main() {}";
    const kompoz = () => "kompoz! { }";
    assert.ok(startsServer("kompozr", plain, false));
    assert.ok(!startsServer("kotlin", plain, false));
    assert.ok(startsServer("rust", kompoz, false));
    assert.ok(!startsServer("rust", plain, false));
    assert.ok(startsServer("rust", plain, true));
    assert.ok(!startsServer("cpp", kompoz, true));
});

test("a Cargo.toml that names a KompozR package starts the server, whatever its language is", () => {
    assert.ok(isManifest("/home/me/app/Cargo.toml"));
    assert.ok(isManifest("C:\\Users\\me\\app\\Cargo.toml"));
    assert.ok(isManifest("Cargo.toml"));
    assert.ok(!isManifest("/home/me/app/Cargo.lock"));
    assert.ok(!isManifest("/home/me/app/rustfmt.toml"));
    assert.ok(!isManifest("/home/me/app/MyCargo.toml"));

    assert.ok(namesKompozR("[dependencies]\nkompoz = \"0.4\"\n"));
    assert.ok(namesKompozR("[dependencies]\nkompoz-camera = { version = \"0.4\", optional = true }\n"));
    assert.ok(namesKompozR("[dependencies.kompoz-camera]\nversion = \"0.4\"\n"));
    assert.ok(namesKompozR("[dependencies]\nkompoz-camera.workspace = true\n"));
    assert.ok(namesKompozR("[dependencies]\ncamera = { package = \"kompoz-camera\", version = \"0.4\" }\n"));
    assert.ok(namesKompozR("[workspace.dependencies]\n\"kompoz\" = \"0.4\"\n"));
    assert.ok(!namesKompozR("[package]\nname = \"app\"\n\n[dependencies]\nserde = \"1\"\n"));
    assert.ok(!namesKompozR("[dependencies]\nmy-kompoz = \"1\"\nkompozer = \"1\"\n"));
    assert.ok(!namesKompozR("# about kompoz, a word in a comment's sentence\n"));

    const app = () => "[dependencies]\nkompoz = \"0.4\"\n";
    const other = () => "[dependencies]\nserde = \"1\"\n";
    // (no TOML extension: plaintext; with one: toml)
    assert.ok(startsServer("plaintext", app, false, "/app/Cargo.toml"));
    assert.ok(startsServer("toml", app, false, "/app/Cargo.toml"));
    assert.ok(!startsServer("toml", other, false, "/app/Cargo.toml"));
    assert.ok(!startsServer("toml", other, true, "/app/Cargo.toml"));
    assert.ok(!startsServer("toml", app, true, "/app/rustfmt.toml"));
    assert.ok(startsServer("rust", () => "fn main() {}", true, "/app/src/main.rs"));
});

test("a command is found on PATH when it is an executable file there", () => {
    const root = scratch();
    try {
        const dir = path.join(root, "bin");
        const ra = built(path.join(dir, "rust-analyzer"), 1000);
        assert.equal(onPath("rust-analyzer", { PATH: `${path.join(root, "none")}:${dir}` }, false), ra);
        assert.equal(onPath("kompoz-lsp", { PATH: dir }, false), undefined);
        assert.equal(onPath("rust-analyzer", {}, false), undefined);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});
