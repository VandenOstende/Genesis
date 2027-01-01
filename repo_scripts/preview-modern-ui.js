// SPDX-License-Identifier: AGPL-3.0-only
// Development-only CSS preview for the official, older Citybound livebuild.
// Only serves on loopback; does not launch or alter the simulation.
'use strict';
const http = require('http');
const fs = require('fs');
const path = require('path');
const stylesheet = path.join(__dirname, '..', 'cb_browser_ui', 'modern-ui.css');
const styleUrl = '/__citybound_modern_ui.css';
const compatUrl = '/__citybound_modern_ui_compat.js';
const compatScript = path.join(__dirname, 'modern-ui-preview-compat.js');
function injectStyle(html) {
    if (html.includes(styleUrl)) return html;
    if (!/<\/head\s*>/i.test(html)) throw new Error('Expected HTML head not found');
    return html.replace(/<\/head\s*>/i, '<link rel="stylesheet" href="' + styleUrl + '">\n<script src="'+compatUrl+'" defer></script>\n</head>');
}
function createPreview(upstreamPort = 1243, loopbackHost = '127.0.0.1') {
    if (!['127.0.0.1', '127.0.0.2'].includes(loopbackHost)) throw new Error('Loopback host only');
    if (!Number.isInteger(upstreamPort) || upstreamPort < 1 || upstreamPort > 65535) throw new Error('Invalid upstream port');
    return http.createServer((request, response) => {
        if (request.method !== 'GET' && request.method !== 'HEAD') {
            response.writeHead(405, { Allow: 'GET, HEAD' }); return response.end();
        }
        // Never allow an arbitrary destination or forward identity headers.
        if (!request.url.startsWith('/') || request.url.startsWith('//')) {
            response.writeHead(400); return response.end('Invalid path');
        }
        if (request.url === compatUrl) {
            fs.readFile(compatScript, (error, script) => {
                if (error) { response.writeHead(500); return response.end("Unable to read preview script"); }
                response.writeHead(200, { "Content-Type": "application/javascript; charset=utf-8", "Cache-Control": "no-store" });
                response.end(request.method === "HEAD" ? undefined : script);
            });
            return;
        }
        if (request.url === styleUrl) {
            fs.readFile(stylesheet, (error, css) => {
                if (error) { response.writeHead(500); return response.end('Unable to read stylesheet'); }
                response.writeHead(200, { 'Content-Type': 'text/css; charset=utf-8', 'Cache-Control': 'no-store' });
                response.end(request.method === 'HEAD' ? undefined : css);
            });
            return;
        }
        const proxyRequest = http.request({
            hostname: loopbackHost, port: upstreamPort, path: request.url,
            method: request.method, headers: { Accept: request.headers.accept || '*/*', 'Accept-Encoding': 'identity' },
            timeout: 10000
        }, upstream => {
            const contentType = upstream.headers['content-type'] || '';
            if (request.method !== 'HEAD' && contentType.includes('text/html') && upstream.statusCode === 200) {
                let body = '', bytes = 0;
                upstream.setEncoding('utf8');
                upstream.on('data', chunk => {
                    bytes += Buffer.byteLength(chunk);
                    if (bytes > 2 * 1024 * 1024) { upstream.destroy(new Error('HTML too large')); return; }
                    body += chunk;
                });
                upstream.on('error', () => { if (!response.headersSent) response.writeHead(502); response.end(); });
                upstream.on('end', () => {
                    try {
                        const styled = injectStyle(body);
                        response.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' });
                        response.end(styled);
                    } catch (_) { response.writeHead(502); response.end('Livebuild HTML not recognized'); }
                });
            } else {
                // Assets, including the original WebAssembly, are served unchanged.
                const headers = {};
                for (const header of ['content-type', 'content-length', 'content-encoding', 'cache-control', 'etag', 'last-modified']) {
                    if (upstream.headers[header] !== undefined) headers[header] = upstream.headers[header];
                }
                response.writeHead(upstream.statusCode, headers);
                upstream.pipe(response);
            }
        });
        proxyRequest.on('timeout', () => proxyRequest.destroy(new Error('Upstream timeout')));
        proxyRequest.on('error', () => {
            if (!response.headersSent) response.writeHead(502, { 'Content-Type': 'text/plain' });
            response.end('Start the local Citybound server first.');
        });
        proxyRequest.end();
    });
}
if (require.main === module) {
    const upstreamPort = Number(process.argv[2] || 1243);
    const previewPort = Number(process.argv[3] || 1244);
    if (!Number.isInteger(previewPort) || previewPort < 1 || previewPort > 65535 || previewPort === upstreamPort) throw new Error('Invalid preview port');
    const loopbackHost = process.argv[4] || '127.0.0.1';
    createPreview(upstreamPort, loopbackHost).listen(previewPort, loopbackHost, () => {
        console.log('Citybound modern style preview: http://' + loopbackHost + ':' + previewPort + '/');
        console.log('Close the original game tab first. The same simulation still uses port 9999.');
    });
}
module.exports = { createPreview, injectStyle, styleUrl };
