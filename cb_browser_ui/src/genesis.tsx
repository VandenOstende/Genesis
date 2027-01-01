import StackTrace from "stacktrace-js";

function displayError(prefix, error) {
    const el = document.getElementById("errors");
    el.className = "errorsHappened";

    StackTrace.fromError(error).then(stackFrames => {
        document.getElementById("errorsloading").className = "loaded";
        el.insertAdjacentHTML("beforeend", `<h2>${prefix}: ${error.message}</h2>`);
        for (let frame of stackFrames) {
            const fileName = frame.fileName.replace(window.location.origin, "");
            el.insertAdjacentHTML("beforeend", `${frame.functionName} in ${fileName} ${frame.lineNumber}:${frame.columnNumber}<br/>`)
        }
        el.insertAdjacentHTML("beforeend", '<br/>');
    }).catch(() => {
        document.getElementById("errorsloading").className = "loaded";
        el.insertAdjacentHTML("beforeend", `<h2>${prefix}: ${error.message}</h2>`);
        el.insertAdjacentHTML("beforeend", 'failed to gather error origin :(');
    });
}

window.onerror = function (msg, file, line, col, error) {
    displayError("Error", error || { message: msg });
};

window.addEventListener('unhandledrejection', function (e) {
    displayError("Unhandled Rejection", e.reason);
});

import Monet from 'monet';

if (process.env.NODE_ENV === 'production' && window.__REACT_DEVTOOLS_GLOBAL_HOOK__) {
    window.__REACT_DEVTOOLS_GLOBAL_HOOK__.inject = function () { };
    window.__REACT_DEVTOOLS_GLOBAL_HOOK__.checkDCE = function () { };
}

import * as React from 'react';
import * as ReactDOM from 'react-dom';

import ContainerDimensions from 'react-container-dimensions';
import update from 'immutability-helper';
import * as Camera from './camera/Camera';
import * as Planning from './planning_browser/Planning';
import * as Transport from './transport_browser/Transport';
import * as LandUse from './land_use_browser/LandUse';
import * as Households from './households_browser/Households';
import * as Vegetation from './vegetation_browser/Vegetation';
import MainUIModes from './uiModes';
import * as Time from './time_browser/Time';
import * as Debug from './debug/Debug';
import * as Settings from './settings';
import { initManagedSettings, managerOrigin } from './managedSettings';
import { getSpecs, liveSettings } from './settingsSchema';
import MainMenu, * as Menu from './menu';
import * as Utils from './browser_utils/Utils';
import Stage from './stage/Stage';
import { effectiveScale, FramePacer } from './graphicsPerformance';
import colors from './colors';

declare module '../target/wasm32-unknown-unknown/release/cb_browser_ui' {
    type Gesture = { intent: Intent };
    type Intent = { Road?: { path: EditArcLinePath, vertical?: "Ground" | "Bridge" | "Tunnel", lane_config: { n_lanes_forward: number, n_lanes_backward: number, surface: "Asphalt" | "Gravel" | "Dirt" } }, Zone?: { boundary: EditArcLinePath }, Parking?: { corners: [number,number][] }, Roundabout?: { center: [number,number], radius: number }, BusLine?: { stops: [number,number][], buses: number } };
    type EditArcLinePath = { corners: { position: [number, number] }[] };

    export default interface CBRustAPI {
        start(): void;
        new_road_intent_with_surface(forward: number, backward: number, surface: "Asphalt" | "Gravel" | "Dirt"): Intent["Road"];

        set_intent(projectId: string, gestureId: string, intent: Intent, doneAdding: boolean);

        move_gesture_point(projectId: string, gestureId: string, pointIdx: number, position: [number, number], doneMoving: boolean): void;
        start_new_gesture(projectId: string, gestureId: string, intent: Intent): void;
        with_control_point_added(intent: Intent, point: [number, number], addToEnd: boolean): Intent;
        insert_control_point(projectId: string, gestureId: string, point: [number, number], doneInserting: boolean);
        split_gesture(projectId: string, gestureId: string, point: [number, number], doneSplitting: boolean);
        set_n_lanes(projectId: string, gestureId: string, nLanesForward: number, nLanesBackward: number, doneChanging: boolean);
    }
}

type CBRustAPI = import('../target/wasm32-unknown-unknown/release/cb_browser_ui').default;

declare global {
    interface Window {
        update: typeof update;
        cbRustBrowser: CBRustAPI;
        cbversion: string;
        __REACT_DEVTOOLS_GLOBAL_HOOK__?: any;
    }

    const process: { env: any }
}

export type SharedState = {
    uiMode: 'inspection' | 'planning',
    planning: Planning.PlanningSharedState,
    transport: any,
    landUse: any,
    households: any,
    vegetation: any,
    debug: any,
    system: {
        networkingTurns: string
    },
    rendering: {
        enabled: boolean
    },
    time: any,
    camera: any,

    settings: any
}

export type SetSharedState = (updater: (oldState: SharedState) => SharedState) => void;

export function ToToolPortal(props: { children: React.ReactNode }) {
    const toolsRoot = document.getElementById('tools-root');
    return ReactDOM.createPortal(props.children, toolsRoot);
}

export function ToWindowPortal(props: { children: React.ReactNode }) {
    const windowsRoot = document.getElementById('windows-root');
    return ReactDOM.createPortal(props.children, windowsRoot);
}

window.update = update;

/* stdweb exports a CommonJS Promise. Do not dynamic-import the thenable:
   module namespace wrapping can copy Promise.prototype.then to a non-Promise. */
const rustModule = require('../target/wasm32-unknown-unknown/release/cb_browser_ui');
Promise.resolve(rustModule && rustModule.default ? rustModule.default : rustModule).then(async (cbRustBrowser: CBRustAPI) => {
    window.cbRustBrowser = cbRustBrowser;

    // Shared schema gives the standalone UI and the launcher identical defaults.
    const settingSpecs = getSpecs(navigator.platform);
    const managedSettings = await initManagedSettings(window, settingSpecs, Settings.loadSettings(settingSpecs));
    (window as any).cbManagedMainMenu = managedSettings.managed;
    // The local launcher is a cross-origin frame parent. Accept only the
    // exact verified manager origin and parent window, not arbitrary messages.
    const focusOrigin=managerOrigin(window);
    if(focusOrigin)window.addEventListener('message',e=>{
        if(e.source===window.parent&&e.origin===focusOrigin&&e.data?.channel==='genesis-input-v1'&&e.data?.type==='reset')window.dispatchEvent(new Event('genesis-input-reset'));
    });

    class GenesisReactApp extends React.Component {
        renderer: React.RefObject<Monet>;
        state: SharedState;
        boundSetState: SetSharedState;
        framePacer = new FramePacer();
        performanceHud = React.createRef<HTMLDivElement>();
        graphicsMetrics = {drawn:0, fps:0, sampleStart:0, sampleDraws:0, submitMs:0, width:0, height:0};

        constructor(props) {
            super(props);

            this.state = {
                uiMode: 'inspection',
                planning: Planning.initialState,
                transport: Transport.initialState,
                landUse: LandUse.initialState,
                households: Households.initialState,
                vegetation: Vegetation.initialState,
                debug: Debug.initialState,
                system: {
                    networkingTurns: ""
                },
                rendering: {
                    enabled: true
                },
                time: Time.initialState,
                camera: Camera.initialState,

                settings: managedSettings.values
            }

            this.renderer = React.createRef();
            this.boundSetState = this.setState.bind(this);
        }

        componentDidMount() {
            Camera.bindInputs(this.state, this.boundSetState);
            Debug.bindInputs(this.state, this.boundSetState);
            managedSettings.subscribe(values => this.setState(oldState => ({ settings: liveSettings(values, oldState.settings, settingSpecs) })));
        }

        onFrame() {
            if (this.state.rendering.enabled) {
                Camera.onFrame(this.state, this.boundSetState);
                const now=performance.now();
                const settings=this.state.settings.rendering;
                if(!this.framePacer.allow(now,settings.fpsLimit)||!this.renderer.current)return;
                const renderer=this.renderer.current as any;
                renderer.renderFrame();
                const stats=this.graphicsMetrics;
                stats.drawn++;stats.sampleDraws++;stats.submitMs+=performance.now()-now;
                const canvas=renderer.canvasRef?.current;
                if(canvas){stats.width=canvas.width;stats.height=canvas.height;}
                if(!stats.sampleStart)stats.sampleStart=now;
                const elapsed=now-stats.sampleStart;
                if(elapsed>=750){
                    stats.fps=Math.round(stats.sampleDraws*1000/elapsed);
                    const hud=this.performanceHud.current;
                    if(hud&&settings.fpsOverlay)hud.textContent=stats.fps+' FPS | '+stats.width+' x '+stats.height+' | '+(stats.submitMs/stats.sampleDraws).toFixed(1)+' ms CPU draw';
                    stats.sampleStart=now;stats.sampleDraws=0;stats.submitMs=0;
                }
            }
        }

        render() {
            let layers = [];
            let interactive3Dshapes = [];

            return <div style={{ width: "100%", height: "100%" }}>
                <ContainerDimensions style={{ width: "100%", height: "100%", position: "relative" }}>{({ width, height }) =>
                    <Camera.Camera state={this.state} {... { width, height }}>
                        {({ project2dTo3d, project3dTo2d, view, perspective }) =>
                            <div style={{ width, height }}>
                                <Utils.SettingsContext.Provider value={this.state.settings} >
                                    <ToWindowPortal>
                                        <Time.Windows state={this.state} setState={this.boundSetState} />
                                        <Debug.Windows state={this.state} setState={this.boundSetState} />
                                    </ToWindowPortal>

                                    <Utils.Interactive3DContext.Provider value={interactive3Dshapes} >
                                        <Utils.RenderContext.Provider value={layers} >
                                            <MainUIModes state={this.state} setState={this.boundSetState} project2dTo3d={project2dTo3d} project3dTo2d={project3dTo2d} />

                                            <LandUse.Layers state={this.state} />
                                            <Vegetation.Layers state={this.state} />
                                            <Transport.Layers state={this.state} />

                                        </Utils.RenderContext.Provider>
                                    </Utils.Interactive3DContext.Provider>

                                    <MainMenu state={this.state} setState={this.boundSetState} settingSpecs={settingSpecs} />
                                </Utils.SettingsContext.Provider>

                                <Monet key="canvas" ref={this.renderer}
                                    retinaFactor={effectiveScale(this.state.settings.rendering.retinaFactor,width,height)}
                                    clearColor={[...colors.grass, 1.0]}
                                    {... { layers, width, height, viewMatrix: view, perspectiveMatrix: perspective }} />

                                {this.state.settings.rendering.fpsOverlay&&<div ref={this.performanceHud} className="genesis-performance-hud">Measuring render FPS...</div>}
                                <Stage key="stage"
                                    requestedProjections={this.state.requestedProjections}
                                    style={{ width, height, position: "absolute", top: 0, left: 0 }}
                                    onWheel={e => {
                                        Camera.onWheel(e, this.state, this.boundSetState);
                                        e.preventDefault();
                                        return false;
                                    }}
                                    onMouseMove={e => {
                                        Camera.onMouseMove(e, this.state, this.boundSetState);
                                    }}
                                    onCameraRotate={(dx, dy) => Camera.rotateByDrag(dx, dy, this.boundSetState)}
                                    onCameraPan={(dx, dy) => Camera.panByDrag(dx, dy, this.boundSetState)}
                                    onCameraPointerReset={() => Camera.resetMouseTracking(this.boundSetState)}
                                    {...{ interactables: interactive3Dshapes, width, height, project2dTo3d }}
                                />
                            </div>
                        }</Camera.Camera>
                }</ContainerDimensions>
            </div >;
        }
    }

    window.cbReactApp = ReactDOM.render(<GenesisReactApp />, document.getElementById('layers-root'));

    cbRustBrowser.start();
});
