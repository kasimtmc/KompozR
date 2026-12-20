import { test } from "node:test";
import * as assert from "node:assert/strict";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import { appFolder, findTool, libraryArguments, newArguments, packageArguments, validAppName } from "../src/tool";

test("kompoz is the setting's, else KOMPOZ_TOOL's, else on PATH, else in Cargo's bin, else none", () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "kompozr-vscode-tool-"));
    try {
        const program = (file: string) => {
            fs.mkdirSync(path.dirname(file), { recursive: true });
            fs.writeFileSync(file, "#!/bin/sh\n", { mode: 0o755 });
            return file;
        };
        const cargoBin = path.join(root, "home", ".cargo", "bin");
        const where = { setting: "", env: { PATH: path.join(root, "bin") }, platform: "linux" as const, installed: [cargoBin] };
        assert.equal(findTool(where), undefined);
        const installed = program(path.join(cargoBin, "kompoz"));
        assert.equal(findTool(where), installed);
        const onPath = program(path.join(root, "bin", "kompoz"));
        assert.equal(findTool(where), onPath);
        const own = program(path.join(root, "own", "kompoz"));
        assert.equal(findTool({ ...where, env: { ...where.env, KOMPOZ_TOOL: own } }), own);
        assert.equal(findTool({ ...where, setting: path.join(root, "missing", "kompoz") }), undefined);
    } finally {
        fs.rmSync(root, { recursive: true, force: true });
    }
});

test("the commands' arguments", () => {
    assert.deepEqual(newArguments({ name: "my-app", folder: "/w", syntax: "rust", android: true, web: false }), ["new", "my-app", "--rust", "--path", "/w", "--android"]);
    assert.deepEqual(newArguments({ name: "a", folder: "/w", syntax: "kotlin", android: false, web: true }), ["new", "a", "--kotlin", "--path", "/w", "--web"]);
    assert.equal(validAppName("my-app"), undefined);
    assert.notEqual(validAppName("My App"), undefined);
    assert.notEqual(validAppName("kompoz-x"), undefined);
    assert.deepEqual(libraryArguments("add", " media, camera  kompoz-maps@1.2 "), ["add", "media", "camera", "kompoz-maps@1.2"]);
    assert.deepEqual(libraryArguments("remove", "  "), []);
    assert.deepEqual(packageArguments("linux", true), ["package", "linux", "--check"]);
});

test("the app's folder is the active file's crate", () => {
    const crates = new Set(["/w/app/Cargo.toml", "/w/Cargo.toml"]);
    const exists = (p: string) => crates.has(p);
    assert.equal(appFolder("/w/app/src/main.rs", ["/w"], exists), "/w/app");
    assert.equal(appFolder("/x/notes.txt", ["/w"], exists), "/w");
    assert.equal(appFolder(undefined, [], exists), undefined);
});
