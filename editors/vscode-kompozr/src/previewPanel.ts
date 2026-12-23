// The preview pane in VS Code: a webview beside the editor showing the active source's previews as kompoz-lsp draws
// them (on each save: `kompoz/previews`), following the editor from source to source. "KompozR: Show Previews" (the
// editor's title bar button on Rust and Kotlin files) opens it and asks for the source's previews now.

import * as path from "path";
import * as vscode from "vscode";
import type { LanguageClient } from "vscode-languageclient/node";
import { PreviewModel, previewPage, PreviewsMessage } from "./preview";

export class PreviewPanel {
    private panel: vscode.WebviewPanel | undefined;
    private shown: vscode.Uri | undefined;
    readonly model = new PreviewModel();

    constructor(private readonly client: () => LanguageClient | undefined) {}

    /** The pane opened (or brought forward) on `document`, its previews asked for. */
    show(document: vscode.TextDocument | undefined): void {
        if (!document || !isSource(document)) {
            void vscode.window.showInformationMessage("KompozR: previews are a Rust or Kotlin source's (#[preview], @Preview).");
            return;
        }
        if (!this.panel) {
            this.panel = vscode.window.createWebviewPanel("kompozr.previews", "Previews", { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true }, {
                enableScripts: true,
                localResourceRoots: this.roots(),
            });
            this.panel.onDidDispose(() => {
                this.panel = undefined;
                this.shown = undefined;
            });
            this.panel.webview.onDidReceiveMessage((m: { type: string; line?: number }) => {
                if (m.type === "refresh" && this.shown) this.request(this.shown);
                if (m.type === "reveal" && this.shown && m.line) void this.reveal(this.shown, m.line);
            });
        } else {
            this.panel.reveal(undefined, true);
        }
        this.shown = document.uri;
        this.render();
        this.request(document.uri);
    }

    /** The editor went to another document: the pane follows it, if it is a source. */
    follow(editor: vscode.TextEditor | undefined): void {
        if (!this.panel || !editor || !isSource(editor.document)) return;
        if (this.shown?.toString() === editor.document.uri.toString()) return;
        this.shown = editor.document.uri;
        this.render();
        if (!this.model.get(this.shown.toString())) this.request(this.shown);
    }

    /** kompoz-lsp's `kompoz/previews`. */
    told(message: PreviewsMessage): void {
        const uri = this.model.update(message);
        if (this.panel && this.shown?.toString() === uri) this.render();
    }

    dispose(): void {
        this.panel?.dispose();
    }

    private request(uri: vscode.Uri): void {
        void this.client()?.sendRequest("kompoz/renderPreviews", { uri: uri.toString() });
    }

    private roots(): vscode.Uri[] {
        const folders = (vscode.workspace.workspaceFolders ?? []).map((f) => f.uri);
        return [...folders, ...this.model.directories().map((d) => vscode.Uri.file(d))];
    }

    private render(): void {
        if (!this.panel || !this.shown) return;
        const webview = this.panel.webview;
        webview.options = { enableScripts: true, localResourceRoots: this.roots() };
        const title = path.basename(this.shown.fsPath);
        this.panel.title = `Previews: ${title}`;
        const nonce = Math.random().toString(36).slice(2) + Date.now().toString(36);
        webview.html = previewPage({
            title,
            source: this.model.get(this.shown.toString()),
            image: (item, version) => `${webview.asWebviewUri(vscode.Uri.file(item.png)).toString()}?v=${version}`,
            cspSource: webview.cspSource,
            nonce,
        });
    }

    private async reveal(uri: vscode.Uri, line: number): Promise<void> {
        const document = await vscode.workspace.openTextDocument(uri);
        const position = new vscode.Position(Math.max(0, line - 1), 0);
        await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One, selection: new vscode.Range(position, position) });
    }
}

function isSource(document: vscode.TextDocument): boolean {
    return document.uri.scheme === "file" && (document.languageId === "rust" || document.languageId === "kompozr");
}
