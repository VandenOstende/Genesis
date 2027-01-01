/* SPDX-License-Identifier: AGPL-3.0-only
 * Local preview adapter for the historical livebuild; not needed by the rebuilt source frontend.
 * It styles only the old About/Credits panels, preserving original credits and simulation controls.
 */
(function () {
    'use strict';
    const name = 'Kevin Vanden Ostende';
    const email = 'kevin@vandenostende.net';
    function apply() {
        const paneRoot = document.querySelector('#windows-root .window.menu .ant-tabs-content');
        if (!paneRoot) return;
        const panes = Array.from(paneRoot.querySelectorAll('.ant-tabs-tabpane'));
        const about = panes.find(pane => Array.from(pane.querySelectorAll('h3')).some(h => h.textContent.trim() === 'Upcoming Release:'));
        if (about) {
            const headings = Array.from(about.querySelectorAll('h2,h3'));
            const version = headings.find(h => /^v?\d+\.\d+\.\d+/.test(h.textContent.trim()));
            if (version) version.classList.add('cb-version-wip');
            for (const h of headings) {
                const label = h.textContent.trim();
                if (['Upcoming Release:', 'TODO:', 'DONE:'].includes(label)) h.classList.add('cb-release-wip-label');
                if (/milestone/i.test(label) && h.tagName === 'H2') {
                    h.classList.add('cb-release-wip-label', 'cb-release-milestone');
                    if (label !== 'Milestone — Work in progress') h.textContent = 'Milestone — Work in progress';
                }
            }
            const progress = about.querySelector('.ant-progress');
            if (progress) progress.classList.add('cb-release-progress-wip');
        }
        const credits = panes.find(pane => Array.from(pane.querySelectorAll('h4')).some(h => h.textContent.includes('Cities I developed Citybound in')));
        if (credits) {
            const patronTitle = Array.from(credits.querySelectorAll('h4')).find(h => h.textContent.includes('generous support'));
            if (patronTitle && !credits.querySelector('.cb-contributor-credit')) {
                const section = document.createElement('section');
                section.className = 'cb-contributor-credit';
                const title = document.createElement('h4');
                title.textContent = 'Contributor · modern UI';
                const p = document.createElement('p');
                p.appendChild(document.createTextNode(name + ' — '));
                const link = document.createElement('a');
                link.href = 'mailto:' + email;
                link.textContent = email;
                p.appendChild(link);
                section.appendChild(title);
                section.appendChild(p);
                patronTitle.parentNode.insertBefore(section, patronTitle);
            }
            const cities = Array.from(credits.querySelectorAll('ul')).find(ul => Array.from(ul.children).some(li => li.textContent.trim() === 'Munich'));
            if (cities && !Array.from(cities.children).some(li => li.textContent.includes('Kalmthout'))) {
                const item = document.createElement('li');
                item.textContent = 'Kalmthout, Belgium — ' + name;
                cities.appendChild(item);
            }
        }
    }
    function boot() {
        let scheduled = false;
        const observer = new MutationObserver(() => {
            if (scheduled) return;
            scheduled = true;
            requestAnimationFrame(() => { scheduled = false; apply(); });
        });
        observer.observe(document.getElementById('windows-root'), { childList: true, subtree: true, characterData: true });
        apply();
    }
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
    else boot();
}());
