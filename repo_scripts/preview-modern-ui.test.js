// SPDX-License-Identifier: AGPL-3.0-only
'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const http = require('http');
const { createPreview, injectStyle, styleUrl } = require('./preview-modern-ui');
const listen = server => new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const url = server => 'http://127.0.0.1:' + server.address().port;
test('stylesheet is linked exactly once, after existing stylesheet', () => {
    const html = '<html><head><link href="/main.css" rel="stylesheet"></head><body></body></html>';
    const result = injectStyle(html);
    assert(result.indexOf('/main.css') < result.indexOf(styleUrl));
    assert(result.includes(styleUrl + '">'));
    assert(result.includes('/__citybound_modern_ui_compat.js'));
    assert.equal(injectStyle(result), result);
    assert.throws(() => injectStyle('not HTML'));
    assert.throws(() => createPreview(1243, '0.0.0.0'));
});
test('preview forwards assets unchanged and only accepts safe reads', async t => {
    const wasm = Buffer.from([0, 97, 115, 109, 1, 0, 0, 0]);
    const upstream = http.createServer((req, res) => {
        if (req.url === '/') { res.writeHead(200, {'Content-Type':'text/html'}); res.end('<head></head><body>Citybound</body>'); }
        else { res.writeHead(200, {'Content-Type':'application/wasm', 'Content-Length':wasm.length}); res.end(wasm); }
    });
    await listen(upstream); t.after(() => upstream.close());
    const preview = createPreview(upstream.address().port);
    await listen(preview); t.after(() => preview.close());
    const origin = url(preview);
    const page = await fetch(origin);
    assert.equal(page.status, 200);
    assert((await page.text()).includes(styleUrl));
    const css = await fetch(origin + styleUrl);
    assert.equal(css.status, 200);
    assert.match(await css.text(), /--cb-dock/);
    const compat = await fetch(origin + '/__citybound_modern_ui_compat.js');
    assert.equal(compat.status, 200);
    assert.match(await compat.text(), /Kalmthout/);
    const asset = await fetch(origin + '/app.wasm');
    assert.equal(asset.headers.get('content-type'), 'application/wasm');
    assert.deepEqual(Buffer.from(await asset.arrayBuffer()), wasm);
    assert.equal((await fetch(origin, {method:'POST'})).status, 405);
});
