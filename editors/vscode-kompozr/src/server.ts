// kompoz-lsp, the server the extension starts: where it is, the arguments it is given, and which documents start
// it. No `vscode` here (the unit tests run it under plain node); extension.ts reads the settings and passes them in.

import * as fs from "fs";
import * as path from "path";

/** Who answers for the Rust in .rs files (the `kompozr.rustAnalyzer.mode` setting). */
export type RustAnalyzerMode = "auto" | "kompozr" | "off";

export interface Where {
    setting: string;          // kompozr.server.path
    env: NodeJS.ProcessEnv;
    folders: string[];        // the workspace folders' paths
    /** The file the server is started for (its Cargo workspace's kompoz-lsp first). */
    file?: string;
    platform: NodeJS.Platform;
    /** The install directories looked in after PATH; installDirectories(env, platform) when not given. */
    installed?: string[];
}

/** Where kompoz-lsp was looked for, and what was found. */
export interface Found {
    /** The kompoz-lsp to start; none when it wasn't found (nothing is started then). */
    server?: string;
    /** The one asked for, in the setting or in KOMPOZ_LSP, when it isn't there or isn't a program. */
    set?: { by: "kompozr.server.path" | "KOMPOZ_LSP"; value: string };
    /** The places looked in, in order, for the notification that it wasn't found. */
    looked: string[];
}

/**
 * Where kompoz-lsp is for a file (editors/server-lookup.json is the rule, and the cases both editors' tests run): the
 * setting; else KOMPOZ_LSP from the environment (a set one that isn't there is none: the one asked for, not another;
 * a relative path is the file's Cargo workspace's, else the first folder's); else the newest built in the file's own
 * Cargo workspace (workspaceOf, workspaceTargets); else the newest built in a target directory of the workspace
 * folders the file is in (targetDirectories, builtIn; all of them for no file); else kompoz-lsp on PATH; else in a
 * directory programs are installed in that an editor started from the desktop may not have on its PATH
 * (installDirectories: ~/.cargo/bin first); else none.
 */
export function findServer(where: Where): Found {
    const windows = where.platform === "win32";
    const name = windows ? "kompoz-lsp.exe" : "kompoz-lsp";
    const workspace = where.file ? workspaceOf(where.file) : undefined;
    const setting = where.setting.trim();
    const fromEnv = where.env.KOMPOZ_LSP?.trim();
    if (setting || fromEnv) {
        const by = setting ? "kompozr.server.path" : "KOMPOZ_LSP";
        const value = setting || fromEnv || "";
        const server = executable(value, where, workspace ?? where.folders[0]);
        return server ? { server, looked: [] } : { set: { by, value }, looked: [`${by} (${value})`] };
    }
    const own = workspace ? workspaceTargets(where.env, workspace) : [];
    const folders = where.file ? foldersOf(where.file, where.folders) : where.folders;
    const project = targetDirectories({ env: where.env, folders }).filter((dir) => !own.includes(dir));
    const installed = where.installed ?? installDirectories(where.env, where.platform);
    const looked = [...own, ...project, "PATH", ...installed];
    for (const targets of [own, project]) {
        let newest: { file: string; time: number } | undefined;
        for (const target of targets) {
            const found = builtIn(target, name);
            if (found && (!newest || found.time > newest.time)) newest = found;
        }
        if (newest) return { server: newest.file, looked };
    }
    const server = onPath(name, where.env, windows) ?? installed.map((dir) => path.join(dir, name)).find((f) => program(f) !== undefined);
    return { server, looked };
}

/** The workspace folders a file is in (none: a file opened from elsewhere). */
export function foldersOf(file: string, folders: string[]): string[] {
    const resolved = path.resolve(file);
    return folders.filter((folder) => {
        const relative = path.relative(path.resolve(folder), resolved);
        return relative !== "" && !relative.startsWith("..") && !path.isAbsolute(relative);
    });
}

/** A Cargo.toml as the workspace lookup reads it: a [workspace] table, package.workspace. */
function manifest(file: string): { workspace: boolean; named?: string } | undefined {
    let text: string;
    try {
        text = fs.readFileSync(file, "utf8");
    } catch {
        return undefined;  // (not there)
    }
    const named = /^\s*workspace\s*=\s*["']([^"']+)["']/m.exec(text)?.[1];
    return { workspace: /^\s*\[workspace[.\]]/m.test(text), named };
}

/**
 * A file's Cargo workspace: the nearest directory above it whose Cargo.toml has a [workspace] table (or the one its
 * package's package.workspace names), else the nearest one with a Cargo.toml (a package of its own), else none.
 */
export function workspaceOf(file: string): string | undefined {
    let pkg: string | undefined;
    for (let dir = path.dirname(path.resolve(file)); ; dir = path.dirname(dir)) {
        const found = manifest(path.join(dir, "Cargo.toml"));
        if (found?.workspace) return dir;
        if (found && pkg === undefined) {
            if (found.named) return path.resolve(dir, found.named);
            pkg = dir;
        }
        if (dir === path.dirname(dir)) return pkg;
    }
}

/** A Cargo workspace's own target directories: its target/, CARGO_TARGET_DIR's (a relative one the workspace's). */
export function workspaceTargets(env: NodeJS.ProcessEnv, workspace: string): string[] {
    const targets = [path.join(workspace, "target")];
    const cargoTarget = (env.CARGO_TARGET_DIR || env.CARGO_BUILD_TARGET_DIR)?.trim();
    if (cargoTarget) {
        const dir = path.isAbsolute(cargoTarget) ? cargoTarget : path.join(workspace, cargoTarget);
        if (!targets.includes(dir)) targets.push(dir);
    }
    return targets;
}

// A path as it is (a relative one from the directory given: the file's workspace, else the first workspace folder,
// where the server runs), where it is a program; a name on PATH or in the install directories (on Windows with .exe
// added, as the server's own name has it).
function executable(command: string, where: Where, base: string | undefined): string | undefined {
    const windows = where.platform === "win32";
    if (command.includes("/") || command.includes("\\")) {
        const file = path.isAbsolute(command) || base === undefined ? command : path.join(base, command);
        return program(file) !== undefined ? file : undefined;
    }
    const file = windows && !command.toLowerCase().endsWith(".exe") ? command + ".exe" : command;
    return onPath(command, where.env, windows) ??
        (where.installed ?? installDirectories(where.env, where.platform)).map((dir) => path.join(dir, file)).find((f) => program(f) !== undefined);
}

/** A file's modification time, where it is an executable file. */
function program(file: string): number | undefined {
    try {
        fs.accessSync(file, fs.constants.X_OK);
        const stat = fs.statSync(file);
        return stat.isFile() ? stat.mtimeMs : undefined;
    } catch {
        return undefined;  // (not there)
    }
}

function subdirectories(dir: string): string[] {
    try {
        return fs.readdirSync(dir, { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => path.join(dir, e.name));
    } catch {
        return [];
    }
}

function isFile(file: string): boolean {
    try {
        return fs.statSync(file).isFile();
    } catch {
        return false;
    }
}

/**
 * The Cargo target directories kompoz-lsp may be built in: each workspace folder's target/; the target/ of the Cargo
 * workspace a folder is in (an ancestor with a Cargo.toml: a member crate opened on its own); the target/ of a Cargo
 * project directly in a folder (KompozR's repository checked out in it, a submodule); and CARGO_TARGET_DIR's (or
 * CARGO_BUILD_TARGET_DIR's), absolute or a folder's.
 */
export function targetDirectories(where: Pick<Where, "env" | "folders">): string[] {
    const targets: string[] = [];
    const add = (dir: string) => {
        if (!targets.includes(dir)) targets.push(dir);
    };
    for (const folder of where.folders) {
        add(path.join(folder, "target"));
        for (let dir = path.dirname(folder); dir !== path.dirname(dir); dir = path.dirname(dir)) {
            if (isFile(path.join(dir, "Cargo.toml"))) add(path.join(dir, "target"));
        }
        for (const sub of subdirectories(folder)) {
            if (isFile(path.join(sub, "Cargo.toml"))) add(path.join(sub, "target"));
        }
    }
    const cargoTarget = (where.env.CARGO_TARGET_DIR || where.env.CARGO_BUILD_TARGET_DIR)?.trim();
    if (cargoTarget) {
        if (path.isAbsolute(cargoTarget)) add(cargoTarget);
        else where.folders.forEach((folder) => add(path.join(folder, cargoTarget)));
    }
    return targets;
}

/**
 * The newest kompoz-lsp built in a target directory: in a profile's directory (debug, release, a custom profile's),
 * or in one under a target triple's (`cargo build --target`: target/<triple>/<profile>; a triple has dashes in its
 * name, so a profile's own subdirectories, deps/ and build/, are left alone).
 */
export function builtIn(target: string, name: string): { file: string; time: number } | undefined {
    let newest: { file: string; time: number } | undefined;
    const consider = (file: string) => {
        const time = program(file);
        if (time !== undefined && (!newest || time > newest.time)) newest = { file, time };
    };
    for (const dir of subdirectories(target)) {
        consider(path.join(dir, name));
        if (path.basename(dir).includes("-")) subdirectories(dir).forEach((profile) => consider(path.join(profile, name)));
    }
    return newest;
}

/**
 * The directories programs are installed in that an editor started from the desktop may not have on its PATH (a
 * shell's profile adds them): Cargo's (CARGO_INSTALL_ROOT's bin, CARGO_HOME's, else ~/.cargo/bin: where
 * `cargo install` puts kompoz-lsp), then the platform's own: ~/.local/bin, Nix's profile, /usr/local/bin and
 * Homebrew's on Linux; Homebrew's (Apple silicon's, Intel's), MacPorts' and ~/.local/bin on macOS; Scoop's shims and
 * WinGet's links on Windows.
 */
export function installDirectories(env: NodeJS.ProcessEnv, platform: NodeJS.Platform): string[] {
    const windows = platform === "win32";
    const home = (windows ? env.USERPROFILE : env.HOME)?.trim();
    const dirs: string[] = [];
    const installRoot = env.CARGO_INSTALL_ROOT?.trim();
    const cargoHome = env.CARGO_HOME?.trim() || (home ? path.join(home, ".cargo") : undefined);
    if (installRoot) dirs.push(path.join(installRoot, "bin"));
    if (cargoHome) dirs.push(path.join(cargoHome, "bin"));
    if (windows) {
        if (home) dirs.push(path.join(home, "scoop", "shims"));
        const localAppData = env.LOCALAPPDATA?.trim();
        if (localAppData) dirs.push(path.join(localAppData, "Microsoft", "WinGet", "Links"));
    } else if (platform === "darwin") {
        dirs.push("/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin");
        if (home) dirs.push(path.join(home, ".local", "bin"));
    } else {
        if (home) dirs.push(path.join(home, ".local", "bin"), path.join(home, ".nix-profile", "bin"));
        dirs.push("/usr/local/bin", "/home/linuxbrew/.linuxbrew/bin");
    }
    return dirs.filter((dir, i) => dirs.indexOf(dir) === i);
}

/** What the notification says when kompoz-lsp isn't found: where it was looked for, how to install it or set it. */
export function notFoundMessage(found: Found): string {
    const what = "KompozR's language server, kompoz-lsp, answers for the Kotlin in kompoz! blocks and .kr files.";
    const install =
        "Install it with `cargo install --path editors/kompoz-lsp` in KompozR's repository (or build it there with " +
        "`cargo build -p kompoz-lsp`), then open the file again; or set its path in the kompozr.server.path setting.";
    if (found.set) {
        return `KompozR: kompoz-lsp not found: ${found.set.by} is ${found.set.value}, which isn't there or isn't a program. ` +
            `${what} ${install}`;
    }
    return `KompozR: kompoz-lsp not found. ${what} Looked in: ${found.looked.join(", ")}. ${install}`;
}

export interface Options {
    mode: RustAnalyzerMode;
    rustAnalyzerExtension: boolean;   // rust-lang.rust-analyzer installed
    rustAnalyzerPath: string;         // kompozr.rustAnalyzer.path
    shadow: boolean;                  // kompozr.shadow.enabled
    extraArgs: string[];              // kompozr.server.extraArgs
    /** The rust-analyzer extension's own server, for the shadow bridge when no rust-analyzer is set. */
    bundledRustAnalyzer?: string;
}

/** Whether kompoz-lsp runs rust-analyzer for the Rust (else the Kotlin's answers only). */
export function proxiesRust(options: Pick<Options, "mode" | "rustAnalyzerExtension">): boolean {
    switch (options.mode) {
        case "kompozr":
            return true;
        case "off":
            return false;
        default:
            return !options.rustAnalyzerExtension;
    }
}

/**
 * kompoz-lsp's arguments: --lsp; the rust-analyzer it runs (--rust-analyzer PATH) or none (--no-rust-analyzer); the
 * shadow-project bridge's rust-analyzer (--shadow-rust-analyzer PATH: the one set, else the rust-analyzer extension's
 * own server when it is installed) or no bridge (--no-shadow); then the extra
 * arguments, rust-analyzer's own, passed on.
 */
export function serverArguments(options: Options): string[] {
    const args = ["--lsp"];
    const rustAnalyzer = options.rustAnalyzerPath.trim();
    if (!proxiesRust(options)) args.push("--no-rust-analyzer");
    else if (rustAnalyzer) args.push("--rust-analyzer", rustAnalyzer);
    const shadowAnalyzer = rustAnalyzer || options.bundledRustAnalyzer?.trim();
    if (!options.shadow) args.push("--no-shadow");
    else if (shadowAnalyzer) args.push("--shadow-rust-analyzer", shadowAnalyzer);
    return args.concat(options.extraArgs);
}

/** Whether a Rust source has KompozR's Kotlin in it (a kompoz! block, a kompoz_file!). */
export function hasKompoz(text: string): boolean {
    return /\bkompoz(?:_file)?!/.test(text);
}

/** Whether a file is a package's manifest: by its name (VS Code has no language of its own for TOML). */
export function isManifest(fileName: string): boolean {
    return /(^|[\\/])Cargo\.toml$/.test(fileName);
}

/**
 * Whether a manifest names a KompozR package (kompoz, kompoz-camera …): as a dependency's key, a table's name or a
 * renamed dependency's `package`. Such a manifest is an app's, or a library's, whose KompozR packages kompoz-lsp
 * checks for going together.
 */
export function namesKompozR(text: string): boolean {
    return /(^|[\s.\[{,])kompoz(-[A-Za-z0-9_-]+)?\s*[=.\]]|["']kompoz(-[A-Za-z0-9_-]+)?["']/m.test(text);
}

/**
 * Whether an opened document starts the server: a .kr file; a Rust source with kompoz! in it; any Rust source when
 * kompoz-lsp is the one in front of rust-analyzer (there is no other server for the Rust then); a Cargo.toml that
 * names a KompozR package (its compatibility warnings and their quick fixes are the server's).
 */
export function startsServer(languageId: string, text: () => string, proxying: boolean, fileName = ""): boolean {
    if (languageId === "kompozr") return true;
    if (isManifest(fileName)) return namesKompozR(text());
    if (languageId !== "rust") return false;
    return proxying || hasKompoz(text());
}

/** The file a command of this name runs from PATH, if there is one. */
export function onPath(name: string, env: NodeJS.ProcessEnv, windows: boolean): string | undefined {
    const dirs = (env.PATH ?? env.Path ?? "").split(windows ? ";" : ":").filter((d) => d);
    const names = windows
        ? (env.PATHEXT ?? ".EXE;.CMD;.BAT").split(";").filter((e) => e).map((ext) => name + ext.toLowerCase()).concat(name)
        : [name];
    for (const dir of dirs) {
        for (const candidate of names) {
            const file = path.join(dir, candidate);
            if (program(file) !== undefined) return file;
        }
    }
    return undefined;
}
