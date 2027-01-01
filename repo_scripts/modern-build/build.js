/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const fs = require('node:fs/promises');
const path = require('node:path');
const esbuild = require('esbuild');
const less = require('less');
const ui = path.resolve(__dirname, '../../cb_browser_ui');
const output = process.argv[2] ? path.resolve(process.argv[2]) : path.join(ui, 'dist');
async function main() {
    await fs.access(path.join(__dirname, 'node_modules', 'react'));
    const wasm = path.join(ui, 'target', 'wasm32-unknown-unknown', 'release', 'cb_browser_ui.wasm');
    await fs.access(wasm);
    await fs.mkdir(output, {recursive:true});
    const result = await esbuild.build({
        absWorkingDir: ui,
        alias: Object.fromEntries(['react','react-dom','antd','gl-matrix','immutability-helper','monet','mousetrap','react-container-dimensions','stacktrace-js'].map(name => [name, path.join(__dirname, 'node_modules', name)])),
        entryPoints: { 'genesis-modern': 'src/genesis.tsx', 'main-modern': 'main.less', 'modern-ui': 'modern-ui.css' },
        outdir: output,
        bundle: true,
        platform: 'browser',
        format: 'iife',
        target: ['es2019'],
        define: { 'process.env.NODE_ENV': '"production"' },
        loader: { '.js':'jsx', '.png':'file', '.svg':'file', '.woff':'file', '.woff2':'file', '.jpg':'file', '.gif':'file', '.ttf':'file' },
        assetNames: 'assets/[name]-[hash]',
        metafile: true,
        plugins: [{
            name: 'genesis-less-and-wasm',
            setup(build) {
                build.onLoad({filter: /\.less$/}, async args => {
                    let source = await fs.readFile(args.path, 'utf8');
                    source = source.replace('./node_modules/antd/dist/antd.less', path.join(__dirname, 'node_modules', 'antd', 'dist', 'antd.less').split(path.sep).join('/'));
                    const rendered = await less.render(source, {filename: args.path, javascriptEnabled: true, rewriteUrls: 'all', math: 'always'});
                    return {contents:rendered.css, loader:'css', resolveDir:path.dirname(args.path)};
                });
                // Generated stdweb glue has a Node-only filesystem branch; it must
                // remain unreachable in the browser. Do not polyfill Node APIs.
                build.onResolve({filter:/^(fs|path)$/}, args => {
                    if (args.importer.endsWith('cb_browser_ui.js')) return {path:args.path, namespace:'wasm-node-only'};
                });
                build.onLoad({filter:/.*/, namespace:'wasm-node-only'}, () => ({contents:'module.exports = {};',loader:'js'}));
            }
        }]
    });
    let html = await fs.readFile(path.join(ui, 'index.html'), 'utf8');
    const release = JSON.parse(await fs.readFile(path.join(ui,'..','GENESIS_VERSION.json'),'utf8'));
    if(release.stage!=='alpha'||!/^0\.(0|[1-9]\d*)\.(0|[1-9]\d*)-alpha\.[1-9]\d*$/.test(release.version))throw Error('Invalid Genesis alpha semantic version');
    if(!html.includes('GENESIS_RELEASE_VERSION'))throw Error('Missing Genesis version marker');
    html = html.replace(/GENESIS_RELEASE_VERSION/g,release.version);
    await fs.writeFile(path.join(output,'genesis-release.json'),JSON.stringify(release,null,2)+'\n');
    const { repoName, DEFAULT_REPOSITORY } = require(path.join(ui, 'src/githubStatus'));
    const githubRepository = repoName(process.env.GENESIS_GITHUB_REPOSITORY || DEFAULT_REPOSITORY);
    html = html.replace('window.cbversion =', 'window.cbGithubRepository = ' + JSON.stringify(githubRepository) + '; window.cbversion =');
    html = html.replace('href="main.less"', 'href="main-modern.css"').replace('src="./src/genesis.tsx"', 'src="genesis-modern.js"');
    // Keep HTML replacement tokens expected by the native server.
    if (!html.includes('CB_VERSION') || html.includes('main.less') || html.includes('src="./src/genesis.tsx"')) throw new Error('Unexpected index template');
    await fs.copyFile(wasm, path.join(output, 'cb_browser_ui.wasm'));
    for (const name of ['Comfortaa-OFL.txt','Inter-OFL.txt']) await fs.copyFile(path.join(ui,'assets','nacre',name),path.join(output,'assets',name));
    // Favicon keeps the unhashed path used in index.html.
    await fs.mkdir(path.join(output,'assets','branding'), {recursive:true});
    await fs.copyFile(path.join(ui,'assets','branding','genesis-icon.png'), path.join(output,'assets','branding','genesis-icon.png'));
    await fs.writeFile(path.join(output, 'index.html'), html);
    console.log('Built modern browser assets:', Object.keys(result.metafile.outputs).length, 'outputs, Node', process.version);
}
main().catch(error => { console.error(error); process.exitCode = 1; });
