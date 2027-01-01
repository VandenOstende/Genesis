import * as React from 'react';
import { useState } from 'react';
import { Toolbar } from './toolbar';
import { Settings } from './settings';
import { Tabs } from 'antd';
import kvoMonogram from '../assets/nacre/kvo-monogram-light.svg';
import { ToToolPortal, ToWindowPortal } from './citybound';

import { DEFAULT_REPOSITORY, repoName, loadGithubStatus } from './githubStatus';
const TabPane = Tabs.TabPane;

function GenesisLogo() {
    return <div className="genesis-wordmark" role="img" aria-label="Genesis">GENESIS</div>;
}

function GithubStatus() {
    let repository = DEFAULT_REPOSITORY;
    try { repository = repoName((window as any).cbGithubRepository || DEFAULT_REPOSITORY); } catch (_) {}
    const [status, setStatus] = useState<any>(null);
    const [loading, setLoading] = useState(false);
    const [failed, setFailed] = useState(false);
    async function refresh() {
        setLoading(true); setFailed(false);
        const controller = new AbortController();
        const timeout = setTimeout(() => controller.abort(), 8000);
        try {
            setStatus(await loadGithubStatus(window.fetch.bind(window), repository, controller.signal));
        } catch (_) {
            setFailed(true);
        } finally {
            clearTimeout(timeout); setLoading(false);
        }
    }
    return <section className="cb-github-status" aria-label="GitHub repository status">
        <h3>GitHub repository status</h3>
        <p>Separate from this local development build. Repository: <a href={'https://github.com/' + repository} target="_blank" rel="noopener noreferrer">{repository}</a>.</p>
        <button type="button" className="cb-action" disabled={loading} onClick={refresh}>{loading ? 'Checking GitHub...' : 'Check GitHub status'}</button>
        <div aria-live="polite">
            {failed && <p className="cb-status-warning">GitHub unavailable. No release information has been assumed. {status ? 'Previous result retained.' : ''}</p>}
            {status && <>
                <p><strong>Latest published release:</strong> {status.release ? <a href={'https://github.com/' + repository + '/releases/tag/' + encodeURIComponent(status.release.tag)} target="_blank" rel="noopener noreferrer">{status.release.tag}</a> : 'No published release returned'}</p>
                {status.milestone ? <><p><strong>Upcoming milestone:</strong> <a href={'https://github.com/' + repository + '/milestone/' + status.milestone.number} target="_blank" rel="noopener noreferrer">{status.milestone.title}</a></p><p><strong>TODO:</strong> {status.milestone.todo === null ? 'Unknown' : status.milestone.todo} &nbsp; <strong>DONE:</strong> {status.milestone.done === null ? 'Unknown' : status.milestone.done}</p></> : <p>No open milestone returned.</p>}
            </>}
        </div>
    </section>;
}

export default function MainMenu(props: { state, setState, settingSpecs }) {
    // Only hide the legacy overlay after the parent launcher answered the origin-checked handshake.
    if ((window as any).cbManagedMainMenu) return null;
    const [visible, setVisible] = useState<boolean>(() => {
        try { return !localStorage.getItem('cb-hide-menu'); } catch (_) { return false; }
    });
    const closeMenu = () => {
        setVisible(false);
        try { localStorage.setItem('cb-hide-menu', '1'); } catch (_) { /* storage unavailable */ }
    };
    const [tabKey, setTabKey] = useState<'about' | 'credits' | 'tutorial' | 'settings'>('credits');


    return <>
        <ToToolPortal>
            <Toolbar id="menu-toolbar"
                options={{ menu: { description: "Menu" } }}
                value={visible && "menu"}
                onChange={() => visible ? closeMenu() : setVisible(true)}
            />
        </ToToolPortal>

        {visible && <ToWindowPortal>
            <div key="debug" className="window menu">
                <button type="button" className="close-window" aria-label="Close menu" onClick={closeMenu}>×</button>
                <Tabs type="card" size="large" activeKey={tabKey} onChange={newTabKey => setTabKey(newTabKey as 'about' | 'credits' | 'tutorial' | 'settings')}>
                    <TabPane tab="About" key="about">
                        <GenesisLogo />

                        <h2 className="cb-version-wip">v{(window as any).genesisReleaseVersion || window.cbversion}</h2>
                        <p className="cb-build-notice">Alpha build · Not final · Work in progress</p>
                        <p>Draw roads and zones directly, inspect households and watch the city develop. No project setup is required.</p>
                        <section className="cb-release-wip" aria-label="Release information, work in progress" aria-disabled="true">
                            <h3>Upcoming Release <span className="cb-wip-badge">Work in progress</span></h3>
                            <h2>Milestone — Work in progress</h2>
                            <h3>TODO: <small>Awaiting GitHub milestone</small></h3>
                            <h3>DONE: <small>Awaiting GitHub milestone</small></h3>
                        </section>
                        <GithubStatus />
                        <h3>Getting started</h3>
                        <p>Open the Tutorial tab for controls and planning tips. Genesis is an independent open-source continuation of Citybound, originally created by Anselm Eickhoff and contributors.</p>
                        <div className="cb-menu-links">
                            <a href="https://github.com/citybound/citybound" target="_blank" rel="noopener noreferrer">Original Citybound source</a>
                            <a href="https://github.com/citybound/citybound/issues" target="_blank" rel="noopener noreferrer">Upstream issues</a>
                            <a href="https://github.com/citybound/citybound/blob/master/LICENSE.txt" target="_blank" rel="noopener noreferrer">AGPL-3.0 license</a>
                        </div>
                    </TabPane>
                    <TabPane tab="Credits" key="credits">
                        <GenesisLogo />
                        <p>Independent open-source continuation of Citybound.</p>
                        <section className="cb-contributor-credit">
                            <img className="cb-revivor-monogram" src={kvoMonogram} alt="KVO monogram" />
                            <h4>Project Revivor</h4>
                            <p><strong>Kevin Vanden Ostende</strong></p>
                            <p>Independent development and modernization.</p>
                            <p><a href="mailto:kevin@vandenostende.net">kevin@vandenostende.net</a></p>
                        </section>
                        <h4>Open-source commitment</h4>
                        <p>Free to play and open source under <a href="https://github.com/citybound/citybound/blob/master/LICENSE.txt">GNU AGPL-3.0</a>. Modified 2026–2027. Provided without warranty.</p>
                        <h4>Original authorship &amp; attribution</h4>
                        <p>Original Citybound developer: <strong>Anselm Eickhoff</strong> (ae play), and upstream contributors. Genesis uses its own icon set.</p>
                        <p>Original copyright and third-party license notices remain intact. This is an independent continuation.</p>
                    </TabPane>
                    <TabPane tab="Tutorial" key="tutorial">
                        <p>Please note that this tutorial is super bare-bones, but it should get you going.</p>
                        <p>(You can open and close this whole window while following the tutorial by clicking the menu icon)</p>
                        <p><em>Camera:</em> hold the right mouse button and drag to rotate, or middle mouse button and drag to pan. Scroll to zoom; use the configured pan keys to move.</p>
                        <p><em>1) Choose Roads, Zones or Bulldozer from the tools.</em></p>
                        <p><em>2) Draw a road or zone directly; double-click the last point to build.</em></p>
                        <h2>Building Roads</h2>
                        <p><em>1) Go to road planning mode by clicking the road icon.</em></p>
                        <p><em>2) Start a new road by clicking on the map</em> and continue to click to add road nodes.</p>
                        <p><em>3) To finish a road, double-click when placing the last node.</em></p>
                        <p>You can move control points of existing points around, but nothing more yet (delete, extend road yet).</p>
                        <p>Roads that lead further away automatically get a neighboring town connection (double arrow). These move as you expand your town.</p>
                        <h2>Building Zones</h2>
                        <p><em>1) Go to zone planning mode by clicking the zone icon</em> next to the road icon.</p>
                        <p><em>2) Draw zone shapes by selecting a zone type, then clicking on the map</em> to define its corners.</p>
                        <p><em>3) Double clicking finishes a shape.</em> (A zone has to touch a road to become useable)</p>
                        <p>Completed zone shapes take effect directly.</p>
                        <h2>Further Steps</h2>
                        <p><em>Speed up time using the slider next to the clock in the top left corner</em> and see what happens.</p>
                        <p><em>Click on the eye icon and hover/click on buildings to inspect them</em></p>
                    </TabPane>
                    <TabPane tab="Settings &amp; Controls" key="settings">
                        <Settings currentSettings={props.state.settings} specs={props.settingSpecs} setState={props.setState} />
                    </TabPane>
                </Tabs>
            </div>
        </ToWindowPortal>}
    </>;
}

