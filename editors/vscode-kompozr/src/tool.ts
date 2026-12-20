// The kompoz tool (KompozR's command line, its own repository: kompoz-tool), which the editor's commands run: a new
// app, a library added or removed, the toolchain's report, a package made. Where it is and the arguments each command
// gives it; no `vscode` here (the unit tests run it under plain node): extension.ts asks the user and runs it.

import * as path from "path";
import { installDirectories, onPath } from "./server";
import * as fs from "fs";

export interface ToolWhere {
    setting: string;          // kompozr.tool.path
    env: NodeJS.ProcessEnv;
    platform: NodeJS.Platform;
    /** The install directories looked in after PATH; installDirectories(env, platform) when not given. */
    installed?: string[];
}

/**
 * Where `kompoz` is: the setting (a path, or a name looked for as below); else KOMPOZ_TOOL from the environment;
 * else `kompoz` on PATH; else in the install directories (~/.cargo/bin first: `cargo install` puts it there).
 * None: undefined (the commands say how to install it).
 */
export function findTool(where: ToolWhere): string | undefined {
    const windows = where.platform === "win32";
    const asked = where.setting.trim() || where.env.KOMPOZ_TOOL?.trim() || "";
    if (asked.includes("/") || asked.includes("\\")) return isProgram(asked) ? asked : undefined;
    const name = asked || "kompoz";
    const file = windows && !name.toLowerCase().endsWith(".exe") ? name + ".exe" : name;
    return onPath(name, where.env, windows) ??
        (where.installed ?? installDirectories(where.env, where.platform)).map((d) => path.join(d, file)).find(isProgram);
}

function isProgram(file: string): boolean {
    try {
        fs.accessSync(file, fs.constants.X_OK);
        return fs.statSync(file).isFile();
    } catch {
        return false;
    }
}

/** How to install the tool, for the message when it isn't found. */
export const INSTALL = "cargo install --locked --git https://github.com/kasimtmc/kompoz-tool kompoz-tool";

export function notFoundMessage(): string {
    return `KompozR: the kompoz tool wasn't found (kompozr.tool.path, KOMPOZ_TOOL, PATH, ~/.cargo/bin). Install it: ${INSTALL}`;
}

/** A new app's choices. */
export interface NewApp {
    name: string;
    /** The folder it is made in (the app's own folder is `<folder>/<name>`). */
    folder: string;
    syntax: "kotlin" | "rust";
    android: boolean;
    web: boolean;
}

/** A name `kompoz new` takes: a crate's (lowercase letters, digits, `-` and `_`, a letter first). */
export function validAppName(name: string): string | undefined {
    if (!/^[a-z][a-z0-9_-]*$/.test(name)) return "a crate's name: lowercase letters, digits, - and _, a letter first";
    if (name === "kompoz" || name.startsWith("kompoz-") || name.startsWith("kompoz_")) return "kompoz… names are KompozR's own";
    return undefined;
}

export function newArguments(app: NewApp): string[] {
    const args = ["new", app.name, app.syntax === "rust" ? "--rust" : "--kotlin", "--path", app.folder];
    if (app.android) args.push("--android");
    if (app.web) args.push("--web");
    return args;
}

/** `kompoz add|remove` of the names typed (separated by spaces or commas). */
export function libraryArguments(verb: "add" | "remove", typed: string): string[] {
    const names = typed.split(/[\s,]+/).map((n) => n.trim()).filter((n) => n.length > 0);
    return names.length === 0 ? [] : [verb, ...names];
}

/** The platforms `kompoz package` makes packages for. */
export const PLATFORMS = ["linux", "windows", "macos", "android", "web"] as const;

export function packageArguments(platform: string, check: boolean): string[] {
    return check ? ["package", platform, "--check"] : ["package", platform];
}

/** The folder a command runs in: the active file's crate (the nearest folder up with a Cargo.toml), else the first
 * workspace folder. */
export function appFolder(file: string | undefined, folders: string[], exists: (p: string) => boolean = fs.existsSync): string | undefined {
    if (file) {
        let dir = path.dirname(file);
        for (;;) {
            if (exists(path.join(dir, "Cargo.toml"))) return dir;
            const up = path.dirname(dir);
            if (up === dir) break;
            dir = up;
        }
    }
    return folders[0];
}
