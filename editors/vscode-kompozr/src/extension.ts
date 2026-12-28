// KompozR in VS Code. KompozR's UI code is Kotlin: inside kompoz! { … } blocks of Rust sources, and in whole .kr
// files read by kompoz_file!. The Kotlin is highlighted as Kotlin (a grammar of .kr files' own, and one injected
// into Rust's for kompoz!), and kompoz-lsp, KompozR's language server, answers for it: the generator's errors on
// the Kotlin's lines (rustc's too, through its shadow-project bridge), hovers, completion, going to definitions.
// In front of the toolchain's rust-analyzer it answers for the Rust around it as well, unless the rust-analyzer
// extension is installed, which then keeps the Rust (kompozr.rustAnalyzer.mode). The preview pane (previewPanel.ts)
// shows a source's previews (#[preview], @Preview) as kompoz-lsp draws them on each save. The kompoz tool (tool.ts)
// runs the app commands: a new app, a library added or removed, the toolchain's report (doctor), a package made.

import * as path from "path";
import * as vscode from "vscode";
import { LanguageClient, LanguageClientOptions, ServerOptions, State } from "vscode-languageclient/node";
import { PreviewsMessage } from "./preview";
import { PreviewPanel } from "./previewPanel";
import { findServer, isManifest, notFoundMessage, onPath, proxiesRust, RustAnalyzerMode, serverArguments, startsServer, workspaceOf } from "./server";
import * as tool from "./tool";

const rustAnalyzerExtension = "rust-lang.rust-analyzer";
let client: LanguageClient | undefined;
let toldMissing = false;  // (kompoz-lsp not found: said once, again after the setting changes or a restart asked for)
let starting: Promise<void> | undefined;
let output: vscode.OutputChannel;
const pending = new Map<string, NodeJS.Timeout>();  // a document's check after its edits, by URI
const previews = new PreviewPanel(() => client);

export function activate(context: vscode.ExtensionContext): void {
    output = vscode.window.createOutputChannel("KompozR");
    context.subscriptions.push(
        output,
        vscode.workspace.onDidOpenTextDocument(check),
        // (After a pause in the typing: a Rust source gains its first kompoz!, a Cargo.toml its first KompozR package.)
        vscode.workspace.onDidChangeTextDocument((e) => {
            if (client || (e.document.languageId !== "rust" && !isManifest(e.document.fileName))) return;
            const key = e.document.uri.toString();
            clearTimeout(pending.get(key));
            pending.set(key, setTimeout(() => {
                pending.delete(key);
                check(e.document);
            }, 500));
        }),
        vscode.workspace.onDidChangeConfiguration((e) => {
            if (!e.affectsConfiguration("kompozr") || e.affectsConfiguration("kompozr.trace")) return;
            if (client) {
                void restart();
            } else if (e.affectsConfiguration("kompozr.server.path")) {
                // (none was found: the path set is looked for now, and said when it isn't there either)
                toldMissing = false;
                vscode.workspace.textDocuments.forEach(check);
            }
        }),
        // (The rust-analyzer extension installed or removed: in the auto mode, who has the Rust changes.)
        vscode.extensions.onDidChange(() => {
            if (client && mode() === "auto" && proxying() !== runningProxied) void restart();
        }),
        vscode.commands.registerCommand("kompozr.restartServer", () => restart(true)),
        vscode.commands.registerCommand("kompozr.showPreview", async () => {
            const document = vscode.window.activeTextEditor?.document;
            if (document) check(document);
            await start(true, fileOf(document));
            previews.show(document);
        }),
        vscode.commands.registerCommand("kompozr.newApp", newApp),
        vscode.commands.registerCommand("kompozr.addLibrary", () => library("add")),
        vscode.commands.registerCommand("kompozr.removeLibrary", () => library("remove")),
        vscode.commands.registerCommand("kompozr.doctor", () => runTool("doctor", ["doctor"], appFolderNow())),
        vscode.commands.registerCommand("kompozr.package", packageApp),
        vscode.window.onDidChangeActiveTextEditor((editor) => previews.follow(editor)),
        previews,
        { dispose: () => void client?.stop() },
    );
    vscode.workspace.textDocuments.forEach(check);
}

export function deactivate(): Thenable<void> | undefined {
    return client?.stop();
}

function settings(): vscode.WorkspaceConfiguration {
    return vscode.workspace.getConfiguration("kompozr");
}

function mode(): RustAnalyzerMode {
    const value = settings().get<string>("rustAnalyzer.mode", "auto");
    return value === "kompozr" || value === "off" ? value : "auto";
}

function proxying(): boolean {
    return proxiesRust({ mode: mode(), rustAnalyzerExtension: vscode.extensions.getExtension(rustAnalyzerExtension) !== undefined });
}

let runningProxied = false;

/** A document that wants the server: started if it isn't. */
function check(document: vscode.TextDocument): void {
    if (client || document.uri.scheme !== "file") return;
    if (startsServer(document.languageId, () => document.getText(), proxying(), document.fileName)) void start(false, fileOf(document));
}

/** A document's file on disk, if it is one. */
function fileOf(document: vscode.TextDocument | undefined): string | undefined {
    return document?.uri.scheme === "file" ? document.uri.fsPath : undefined;
}

/**
 * The server started if it isn't, found for the document that asks for it (`always`: asked for with the restart
 * command, a missing server said again). One serves the window: the Rust it may answer for, in front of
 * rust-analyzer, is the whole window's, and a document filter can't leave a folder's nested checkout out.
 */
async function start(always = false, file?: string): Promise<void> {
    if (client) return;
    if (starting) return starting;
    starting = startClient(always, file).finally(() => {
        starting = undefined;
    });
    return starting;
}

async function startClient(always: boolean, file: string | undefined): Promise<void> {
    const config = settings();
    const windows = process.platform === "win32";
    const folders = (vscode.workspace.workspaceFolders ?? []).map((f) => f.uri.fsPath);
    // (the file's Cargo workspace's kompoz-lsp first: a checkout nested in the folder opened has its own)
    const found = findServer({ setting: config.get<string>("server.path", ""), env: process.env, folders, file, platform: process.platform });
    const command = found.server;
    if (!command) {
        // (not started: the next file opened, after kompoz-lsp is installed, looks again)
        const message = notFoundMessage(found);
        output.appendLine(message);
        if (toldMissing && !always) return;
        toldMissing = true;
        const choice = await vscode.window.showWarningMessage(message, "Settings");
        if (choice) void vscode.commands.executeCommand("workbench.action.openSettings", "kompozr.server.path");
        return;
    }
    const rustAnalyzerPath = config.get<string>("rustAnalyzer.path", "");
    // The shadow bridge's rust-analyzer when none is set and none is on PATH: the rust-analyzer extension's own.
    const extension = vscode.extensions.getExtension(rustAnalyzerExtension);
    const bundled = extension && !rustAnalyzerPath.trim() && !onPath("rust-analyzer", process.env, windows)
        ? path.join(extension.extensionPath, "server", windows ? "rust-analyzer.exe" : "rust-analyzer")
        : undefined;
    runningProxied = proxying();
    const args = serverArguments({
        mode: mode(),
        rustAnalyzerExtension: extension !== undefined,
        rustAnalyzerPath,
        shadow: config.get<boolean>("shadow.enabled", true),
        extraArgs: config.get<string[]>("server.extraArgs", []),
        bundledRustAnalyzer: bundled,
    });
    output.appendLine(`starting ${command} ${args.join(" ")}`);
    const server: ServerOptions = { command, args, options: { cwd: (file && workspaceOf(file)) || folders[0] } };
    const options: LanguageClientOptions = {
        documentSelector: [
            { scheme: "file", language: "rust" },
            { scheme: "file", language: "kompozr" },
            // (a package's manifest, whatever language an extension gives TOML: the compatibility of its KompozR
            // libraries, on their dependency lines, with quick fixes)
            { scheme: "file", pattern: "**/Cargo.toml" },
        ],
        outputChannel: output,
        // (the previews drawn as sources are saved, for the pane: kompoz-lsp's `kompoz/previews`; (stage 20) the
        // editor commands VS Code runs, which a completion item may carry: signature help opened once a call is written)
        initializationOptions: {
            previews: config.get<boolean>("previews.onSave", true),
            commands: ["editor.action.triggerParameterHints"],
        },
    };
    const created = new LanguageClient("kompozr", "KompozR (kompoz-lsp)", server, options);
    created.onDidChangeState((e) => {
        if (e.newState === State.Stopped) output.appendLine("kompoz-lsp stopped");
    });
    client = created;
    try {
        await created.start();
        created.onNotification("kompoz/previews", (message: PreviewsMessage) => previews.told(message));
    } catch (error) {
        if (client === created) client = undefined;
        const message = `KompozR: ${command} didn't start (${error instanceof Error ? error.message : error}).`;
        const choice = await vscode.window.showErrorMessage(message, "Settings");
        if (choice) void vscode.commands.executeCommand("workbench.action.openSettings", "kompozr.server.path");
    }
}

/** The server stopped and started again (`always`: even with no document asking for it yet). */
async function restart(always = false): Promise<void> {
    await starting;
    const old = client;
    client = undefined;
    await old?.stop();
    const proxied = proxying();
    const wants = (d: vscode.TextDocument) => d.uri.scheme === "file" && startsServer(d.languageId, () => d.getText(), proxied, d.fileName);
    // (found for the active document when it wants the server, else for the first open one that does)
    const active = vscode.window.activeTextEditor?.document;
    const document = active && wants(active) ? active : vscode.workspace.textDocuments.find(wants);
    if (always || document) await start(always, fileOf(document ?? active));
}

// The kompoz tool's commands (tool.ts): each run as a task in the terminal, where it says what it does and asks
// before it installs or downloads anything.

/** The folder the app commands run in: the active file's crate, else the first workspace folder. */
function appFolderNow(): string | undefined {
    const file = vscode.window.activeTextEditor?.document.uri;
    const folders = (vscode.workspace.workspaceFolders ?? []).map((f) => f.uri.fsPath);
    return tool.appFolder(file?.scheme === "file" ? file.fsPath : undefined, folders);
}

/** `kompoz <args>` run in `cwd` as a task; resolves with its exit code (undefined: not run). */
async function runTool(name: string, args: string[], cwd: string | undefined): Promise<number | undefined> {
    const program = tool.findTool({ setting: settings().get<string>("tool.path", ""), env: process.env, platform: process.platform });
    if (!program) {
        const message = tool.notFoundMessage();
        output.appendLine(message);
        const choice = await vscode.window.showWarningMessage(message, "Copy the command", "Settings");
        if (choice === "Copy the command") await vscode.env.clipboard.writeText(tool.INSTALL);
        if (choice === "Settings") void vscode.commands.executeCommand("workbench.action.openSettings", "kompozr.tool.path");
        return undefined;
    }
    if (!cwd) {
        void vscode.window.showWarningMessage("KompozR: open the app's folder first.");
        return undefined;
    }
    output.appendLine(`running ${program} ${args.join(" ")} in ${cwd}`);
    const task = new vscode.Task(
        { type: "kompozr", command: name },
        vscode.TaskScope.Workspace,
        `kompoz ${args.join(" ")}`,
        "KompozR",
        new vscode.ProcessExecution(program, args, { cwd }),
    );
    task.presentationOptions = { reveal: vscode.TaskRevealKind.Always, focus: true, clear: true };
    const execution = await vscode.tasks.executeTask(task);
    return new Promise((resolve) => {
        const done = vscode.tasks.onDidEndTaskProcess((e) => {
            if (e.execution === execution) {
                done.dispose();
                resolve(e.exitCode);
            }
        });
    });
}

/** KompozR: New App — `kompoz new`, then the app opened. */
async function newApp(): Promise<void> {
    const name = await vscode.window.showInputBox({ prompt: "The app's name (its crate's)", placeHolder: "my-app", validateInput: (v) => tool.validAppName(v.trim()) });
    if (!name) return;
    const syntax = await vscode.window.showQuickPick(
        [{ label: "Kotlin", description: "its UI in Kotlin's syntax (src/app.kr)", value: "kotlin" as const }, { label: "Rust", description: "its UI in Rust (src/lib.rs)", value: "rust" as const }],
        { placeHolder: "The UI's syntax" },
    );
    if (!syntax) return;
    const extras = await vscode.window.showQuickPick(
        [{ label: "Android", description: "its Android project (android/)", picked: false }, { label: "Web", description: "its web page", picked: false }],
        { placeHolder: "With (none: the desktops only)", canPickMany: true },
    );
    if (!extras) return;
    const folder = await vscode.window.showOpenDialog({ canSelectFolders: true, canSelectFiles: false, openLabel: "Make it here" });
    if (!folder?.[0]) return;
    const app: tool.NewApp = {
        name: name.trim(),
        folder: folder[0].fsPath,
        syntax: syntax.value,
        android: extras.some((e) => e.label === "Android"),
        web: extras.some((e) => e.label === "Web"),
    };
    const code = await runTool("new", tool.newArguments(app), app.folder);
    if (code !== 0) return;
    const open = await vscode.window.showInformationMessage(`KompozR: ${app.name} made.`, "Open", "Open in a new window");
    if (open) {
        const uri = vscode.Uri.file(path.join(app.folder, app.name));
        void vscode.commands.executeCommand("vscode.openFolder", uri, { forceNewWindow: open !== "Open" });
    }
}

/** KompozR: Add Library / Remove Library — `kompoz add|remove` in the active file's app. */
async function library(verb: "add" | "remove"): Promise<void> {
    const typed = await vscode.window.showInputBox({
        prompt: verb === "add"
            ? "The libraries to add (KompozR's: media, camera, icons…; a feature; or any crate, name@version)"
            : "The libraries to remove",
        placeHolder: verb === "add" ? "media camera" : "camera",
    });
    if (!typed) return;
    const args = tool.libraryArguments(verb, typed);
    if (args.length === 0) return;
    await runTool(verb, args, appFolderNow());
}

/** KompozR: Package App — `kompoz package <platform>` in the active file's app. */
async function packageApp(): Promise<void> {
    const platform = await vscode.window.showQuickPick([...tool.PLATFORMS], { placeHolder: "Package for" });
    if (!platform) return;
    const check = await vscode.window.showQuickPick(["Make them", "Make them and run each as a user gets it (--check)"], { placeHolder: "Check them?" });
    if (!check) return;
    await runTool("package", tool.packageArguments(platform, check.includes("--check")), appFolderNow());
}
