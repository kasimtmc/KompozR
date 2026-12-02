// The preview pane's model and page (what doesn't need VS Code, so the unit tests run it in Node): kompoz-lsp tells
// a source's previews with the notification `kompoz/previews` — `{ uri, state: "rendering" }` as it starts drawing
// them after a save, then `{ uri, state: "done", previews: [{ id, name, line, png, pngUri, width, height, error? }],
// error? }` —; the model keeps the last of each source, and the page shows a source's: each preview's PNG under its
// name, a link to its line, what went wrong where something did.

export interface PreviewItem {
    id: string;
    name: string;
    line: number;
    png: string;
    pngUri: string;
    width: number;
    height: number;
    error?: string;
}

export interface PreviewsMessage {
    uri: string;
    state: "rendering" | "done";
    previews?: PreviewItem[];
    error?: string;
}

/** A source's previews as last told. */
export interface SourcePreviews {
    /** Being drawn (a save's), the last drawing's still shown meanwhile. */
    rendering: boolean;
    previews: PreviewItem[];
    error?: string;
    /** Which drawing this is: the images' cache key (a PNG's name stays the same as it is drawn again). */
    version: number;
}

export class PreviewModel {
    private sources = new Map<string, SourcePreviews>();
    private drawings = 0;

    /** A notification taken in; the source it is about. */
    update(message: PreviewsMessage): string {
        const before = this.sources.get(message.uri);
        if (message.state === "rendering") {
            this.sources.set(message.uri, {
                rendering: true,
                previews: before?.previews ?? [],
                error: before?.error,
                version: before?.version ?? 0,
            });
        } else {
            this.drawings += 1;
            this.sources.set(message.uri, {
                rendering: false,
                previews: message.previews ?? [],
                error: message.error,
                version: this.drawings,
            });
        }
        return message.uri;
    }

    get(uri: string): SourcePreviews | undefined {
        return this.sources.get(uri);
    }

    /** The directories the sources' PNGs are in (what the page may load). */
    directories(): string[] {
        const dirs = new Set<string>();
        for (const s of this.sources.values()) {
            for (const p of s.previews) dirs.add(p.png.replace(/[\\/][^\\/]*$/, ""));
        }
        return [...dirs];
    }
}

function escape(text: string): string {
    return text.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);
}

export interface PageOptions {
    /** The source's name, as the title says it. */
    title: string;
    source: SourcePreviews | undefined;
    /** A PNG's address in the page (a webview's URI for the file), with the drawing's version. */
    image: (item: PreviewItem, version: number) => string;
    /** The page's content security policy's source of local resources (`webview.cspSource`). */
    cspSource: string;
    /** The page's script's nonce. */
    nonce: string;
}

/**
 * The page: the source's previews in its order, each under its name, at its size in CSS pixels (a PNG drawn at
 * the device's density, `devicePixelRatio` pixels a CSS pixel on a HiDPI screen: shown at its own pixels' size
 * divided by 2.625, the default device's density, when it is that big); clicking a name reveals its line; the
 * refresh button draws them again.
 */
export function previewPage(o: PageOptions): string {
    const s = o.source;
    let body: string;
    if (!s) {
        body = `<p class="note">Save the file to draw its previews (#[preview], @Preview).</p>`;
    } else {
        const status = s.rendering ? `<p class="note" id="status">Drawing…</p>` : "";
        const error = s.error ? `<pre class="error">${escape(s.error)}</pre>` : "";
        const empty = !s.rendering && !s.error && s.previews.length === 0
            ? `<p class="note">No previews in this file (#[preview] on a #[kompozable] function, Kotlin's @Preview on a @Kompozable one).</p>`
            : "";
        const items = s.previews.map((p) => {
            const head = `<a href="#" class="name" data-line="${p.line}">${escape(p.name)}</a> <span class="line">line ${p.line}</span>`;
            const picture = p.error
                ? `<pre class="error">${escape(p.error)}</pre>`
                : `<img src="${escape(o.image(p, s.version))}" alt="${escape(p.name)}" width="${Math.round(p.width / 2.625)}" data-id="${escape(p.id)}">`;
            return `<section class="preview">${head}<div class="picture">${picture}</div></section>`;
        });
        body = status + error + empty + items.join("\n");
    }
    return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src ${o.cspSource}; style-src 'unsafe-inline'; script-src 'nonce-${o.nonce}';">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>${escape(o.title)}</title>
<style>
body { font-family: var(--vscode-font-family); color: var(--vscode-foreground); padding: 8px 12px; }
header { display: flex; align-items: center; gap: 8px; margin-bottom: 8px; }
header h1 { font-size: 1.1em; margin: 0; flex: 1; }
.preview { margin: 12px 0 20px; }
.name { font-weight: 600; color: var(--vscode-textLink-foreground); text-decoration: none; }
.line, .note { color: var(--vscode-descriptionForeground); }
.picture { margin-top: 6px; }
.picture img { max-width: 100%; height: auto; outline: 1px dashed var(--vscode-editorWidget-border); background:
  repeating-conic-gradient(#8882 0% 25%, transparent 0% 50%) 50% / 16px 16px; }
.error { color: var(--vscode-errorForeground); white-space: pre-wrap; }
</style>
</head>
<body>
<header><h1>${escape(o.title)}</h1><button id="refresh" title="Draw the previews again">Refresh</button></header>
${body}
<script nonce="${o.nonce}">
const vscode = acquireVsCodeApi();
document.getElementById("refresh").addEventListener("click", () => vscode.postMessage({ type: "refresh" }));
for (const a of document.querySelectorAll("a.name")) {
    a.addEventListener("click", (e) => {
        e.preventDefault();
        vscode.postMessage({ type: "reveal", line: Number(a.dataset.line) });
    });
}
</script>
</body>
</html>`;
}
