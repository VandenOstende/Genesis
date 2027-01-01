// SPDX-License-Identifier: AGPL-3.0-only
// Run against an ISOLATED, disposable Citybound livebuild (127.0.0.2).
// The script intentionally rejects the user's primary simulation at 127.0.0.1.
'use strict';
const assert = require('node:assert/strict');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { chromium } = require(process.env.CITYBOUND_PLAYWRIGHT_PATH || 'playwright-core');
const address = process.env.CITYBOUND_TEST_URL || 'http://127.0.0.2:1246/';
if (new URL(address).hostname !== '127.0.0.2') throw new Error('Use a separate loopback test server at 127.0.0.2.');
const browserPath = process.env.CITYBOUND_BROWSER_PATH;
async function run() {
    const browser = await chromium.launch({ headless: true, ...(browserPath ? { executablePath: browserPath } : {}) });
    try {
        for (const [width, height] of [[1920,1080],[1280,720],[800,720]]) {
            const page = await browser.newPage({ viewport: {width,height} });
            await page.goto(pathToFileURL(path.resolve(__dirname, 'modern-ui-fixture.html')).href);
            const checks = await page.evaluate(() => document.documentElement.dataset.layoutChecks);
            assert.equal(checks, 'pass', 'Layout '+width+'×'+height);
            console.log('Layout', width, height, 'passed');
            await page.close();
        }
        const page = await browser.newPage({ viewport: {width:1920,height:1080} });
        const errors = [];
        page.on('pageerror', e => errors.push(e.message));
        await page.goto(address, { waitUntil: 'domcontentloaded' });
        await page.locator('#planning').waitFor({state:'visible', timeout:25000});
        await page.waitForFunction(() => {
            const time = document.querySelector('.sim-time');
            return time && !time.textContent.startsWith('00:00');
        }, null, {timeout:20000});
        const start = (await page.locator('.sim-time').innerText()).split('\n')[0];
        const styles = await page.evaluate(() => ({
            dock: getComputedStyle(document.getElementById('tools-root')).backgroundColor,
            label: getComputedStyle(document.getElementById('planning'), '::after').content
        }));
        assert.equal(styles.dock, 'rgb(23, 37, 50)');
        assert.match(styles.label, /Plan/);
        const close = page.locator('.window.menu .close-window');
        if (await close.count()) await close.click();
        await page.locator('.sim-time .ant-slider-mark-text').filter({ hasText: '32x' }).click();
        await page.waitForFunction(time => {
            const el = document.querySelector('.sim-time');
            return el && el.innerText.split('\n')[0] !== time;
        }, start, {timeout:20000});
        console.log('Clock advanced:', start, '→', (await page.locator('.sim-time').innerText()).split('\n')[0]);
        await page.locator('#planning').click();
        if (await page.getByText('Start new project', {exact:true}).isVisible()) {
            await page.getByText('Start new project', {exact:true}).click();
        } else {
            await page.locator('#tools-root .ant-select').click();
            await page.getByText('Start another project', {exact:false}).click();
        }
        await page.locator('#roads').waitFor({state:'visible'});
        await page.locator('#zoning').click();
        await page.locator('#Residential').waitFor({state:'visible'});
        await page.locator('#menu').click();
        await page.locator('.window.menu').waitFor({state:'visible'});
        assert.equal(await page.locator('#errors.errorsHappened').count(),0);
        assert.deepEqual(errors,[]);
        console.log('Livebuild: planning, new project, zones, menu passed.');
    } finally { await browser.close(); }
}
run().catch(error => { console.error(error); process.exitCode = 1; });
