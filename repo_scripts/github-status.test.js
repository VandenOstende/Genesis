/* SPDX-License-Identifier: AGPL-3.0-only */
const assert = require('node:assert/strict');
const { test } = require('node:test');
const { repoName, loadGithubStatus } = require('../cb_browser_ui/src/githubStatus');
const response = (status, data) => ({ status, ok: status >= 200 && status < 300, json: async () => data });
test('reads actual release and milestone counts without credentials', async () => {
    const calls = [];
    const result = await loadGithubStatus(async (url, opts) => {
        calls.push(url); assert.equal(opts.credentials, 'omit');
        return url.includes('/releases/') ? response(200, {tag_name:'v2', published_at:'2026-01-02'}) :
            response(200, [{number:5, title:'Version 3', open_issues:3, closed_issues:7}]);
    }, 'example/citybound');
    assert.equal(result.release.tag,'v2');
    assert.deepEqual(result.milestone,{number:5,title:'Version 3',todo:3,done:7,due:null});
    assert.equal(calls.length,2);
});
test('no release or milestone is represented as unavailable, not zero progress', async () => {
    const result = await loadGithubStatus(async url => url.includes('/releases/') ? response(404) : response(200, []), 'example/citybound');
    assert.equal(result.release,null); assert.equal(result.milestone,null);
});
test('rejects rate limits and malicious repository input', async () => {
    assert.throws(() => repoName('https://example.com/a'), /Invalid/);
    await assert.rejects(loadGithubStatus(async () => response(403), 'example/citybound'), /HTTP 403/);
});
