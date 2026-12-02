import { test } from "node:test";
import * as assert from "node:assert/strict";
import { PreviewModel, previewPage, PreviewItem } from "../src/preview";

const item = (name: string, line: number, extra: Partial<PreviewItem> = {}): PreviewItem => ({
    id: `app::${name}`,
    name,
    line,
    png: `/w/target/kompoz-previews/app/lib/app.${name}.png`,
    pngUri: `file:///w/target/kompoz-previews/app/lib/app.${name}.png`,
    width: 315,
    height: 210,
    ...extra,
});

const page = (model: PreviewModel, uri: string) => previewPage({
    title: "lib.rs",
    source: model.get(uri),
    image: (p, v) => `vscode-resource:${p.png}?v=${v}`,
    cspSource: "vscode-resource:",
    nonce: "n0nce",
});

test("a source's previews: drawing, drawn, drawn again after a save (the images' cache key changing)", () => {
    const model = new PreviewModel();
    const uri = "file:///w/src/lib.rs";
    assert.equal(model.get(uri), undefined);
    assert.match(page(model, uri), /Save the file to draw its previews/);
    model.update({ uri, state: "rendering" });
    assert.deepEqual(model.get(uri), { rendering: true, previews: [], error: undefined, version: 0 });
    assert.match(page(model, uri), /Drawing…/);
    model.update({ uri, state: "done", previews: [item("Light", 10), item("Dark", 10)] });
    const first = model.get(uri)!;
    assert.equal(first.rendering, false);
    assert.equal(first.version, 1);
    const html = page(model, uri);
    assert.doesNotMatch(html, /Drawing…/);
    assert.match(html, /<img src="vscode-resource:\/w\/target\/kompoz-previews\/app\/lib\/app\.Light\.png\?v=1" alt="Light" width="120"/);
    assert.match(html, /data-line="10">Dark<\/a>/);
    // The next save: the last ones shown while it draws, then the new ones, the images asked for anew.
    model.update({ uri, state: "rendering" });
    assert.equal(model.get(uri)!.previews.length, 2);
    assert.match(page(model, uri), /Drawing…[\s\S]*app\.Light\.png\?v=1/);
    model.update({ uri, state: "done", previews: [item("Light", 12)] });
    assert.match(page(model, uri), /app\.Light\.png\?v=2/);
    assert.doesNotMatch(page(model, uri), /Dark/);
    assert.deepEqual(model.directories(), ["/w/target/kompoz-previews/app/lib"]);
});

test("a provider's values (@PreviewParameter): each its own preview, on its function's line", () => {
    const model = new PreviewModel();
    const uri = "file:///w/src/users.rs";
    const value = (name: string, index: number) => item(name, 20, {
        id: `app::UserPreview[${index}]`,
        png: `/w/target/kompoz-previews/app/users/app.UserPreview.0.${index}.png`,
    });
    model.update({ uri, state: "done", previews: [value("UserPreview (First)", 0), value("UserPreview (user 1)", 1)] });
    const html = page(model, uri);
    assert.match(html, /data-line="20">UserPreview \(First\)<\/a>/);
    assert.match(html, /data-line="20">UserPreview \(user 1\)<\/a>/);
    assert.match(html, /app\.UserPreview\.0\.1\.png\?v=1" alt="UserPreview \(user 1\)"[^>]*data-id="app::UserPreview\[1\]"/);
});

test("what went wrong is shown, escaped; no previews said so", () => {
    const model = new PreviewModel();
    model.update({ uri: "a", state: "done", previews: [], error: "error[E0308]: mismatched types <&>" });
    assert.match(page(model, "a"), /<pre class="error">error\[E0308\]: mismatched types &lt;&amp;&gt;<\/pre>/);
    model.update({ uri: "b", state: "done", previews: [] });
    assert.match(page(model, "b"), /No previews in this file/);
    model.update({ uri: "c", state: "done", previews: [item("Broken", 3, { error: "its content wasn't laid out" })] });
    const html = page(model, "c");
    assert.match(html, /its content wasn&#39;t laid out/);
    assert.doesNotMatch(html, /<img/);
});

test("the page's policy: images from the webview's resources, its one script by its nonce", () => {
    const html = page(new PreviewModel(), "x");
    assert.match(html, /default-src 'none'; img-src vscode-resource:; style-src 'unsafe-inline'; script-src 'nonce-n0nce';/);
    assert.match(html, /<script nonce="n0nce">/);
    assert.equal((html.match(/<script/g) ?? []).length, 1);
});
