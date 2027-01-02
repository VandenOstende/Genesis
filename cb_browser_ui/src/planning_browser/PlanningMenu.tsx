import colors, { toCSS, fromLinFloat } from '../colors';
import * as React from 'react';
import { useCallback } from 'react';
import { Button, Select, Divider, Icon } from 'antd';
const Option = Select.Option;
import uuid from '../uuid';

import { Toolbar } from '../toolbar';
import { SharedState, ToToolPortal } from '../genesis';
import { Intent } from '../wasm32-unknown-unknown/release/cb_browser_ui';
import { useInputBinding } from '../browser_utils/Utils';
import { applyHistoryAction, getHistoryAvailability } from './historyActions';
import { RoadPresetCatalog } from './RoadPresetCatalog';
import { ActivePathTools } from './ActivePathLayers';
import { activePathIntent } from './activePaths';
import type { PlanningMode } from './Planning';
import { DEFAULT_ROAD_PRESET, getRoadPreset, selectedSurface, selectedVertical, roadIntentForPreset } from './roadPresets';

export function PlanningMenu({ state, planningMode, setPlanningMode, intent, setIntent, resetGesture, drawing, roadEdit, setRoadEdit, roadPieces, setRoadPieces, busy, canInspect, status, cancelDrawing }) {
    return <ToToolPortal>
        <Toolbar id="main-toolbar"
            options={{inspection:{description:"Inspection",disabled:drawing||(busy&&!canInspect)},roads:{description:"Roads",disabled:drawing||busy},roundabout:typeof window.cbRustBrowser.roundabout_visual==='function'?{description:"Roundabouts",disabled:drawing||busy}:null,zoning:{description:"Zones",disabled:drawing||busy},buildings:typeof window.cbRustBrowser.plot_designs==='function'?{description:"Civic and park buildings",disabled:drawing||busy}:null,parking:typeof window.cbRustBrowser.parking_visual==='function'?{description:"Parking",disabled:drawing||busy}:null,paths:typeof window.cbRustBrowser.new_active_path_intent==='function'?{description:"Paths",color:"#b8a78a",disabled:drawing||busy}:null,buses:typeof window.cbRustBrowser.snap_bus_stop==='function'?{description:"Buses",disabled:drawing||busy}:null,bulldozer:{description:"Bulldozer",disabled:drawing||busy}}}
            value={planningMode||'inspection'}
            onChange={mode=>{
                if(drawing||(busy&&!(mode==='inspection'&&canInspect)))return;
                setPlanningMode(mode==='inspection'?null:mode);setRoadEdit(false);setRoadPieces(false);
                setIntent(mode==='roads'?roadIntentForPreset(window.cbRustBrowser,DEFAULT_ROAD_PRESET.id):mode==='zoning'?{Zone:window.cbRustBrowser.new_zone_intent('Residential')}:mode==='parking'?{Parking:{corners:[]}}:mode==='paths'?activePathIntent(window.cbRustBrowser,'Foot'):null);
            }} />
        {planningMode!=="roads" && state.transport?.rendering?.tunnelCutaway && <div className="cb-direct-status" role="status">
            <span>Underground cutaway active (flat terrain hidden around tunnels)</span>
            <button type="button" id="road-cutaway-close" onClick={()=>window.cbReactApp.boundSetState(s=>window.update(s,{transport:{rendering:{tunnelCutaway:{$set:false}}}}))}>Close cutaway</button>
        </div>}
        {planningMode && <div className="cb-direct-status" role="status">
            <span>{drawing?(status.startsWith('Draw at least')||status.startsWith('Invalid')?status:'Add points, then double-click to build.'):status}</span>
            {drawing && <button type="button" onClick={cancelDrawing}>Cancel drawing</button>}
            <button type="button" disabled title="Undo of built infrastructure is not yet available">Undo (WIP)</button>
            <button type="button" disabled title="Redo of built infrastructure is not yet available">Redo (WIP)</button>
        </div>}
        {planningMode === "roads" &&
            <RoadPresetCatalog intent={intent} drawing={drawing||busy} roadEdit={roadEdit} onEdit={edit=>{setRoadPieces(false);setRoadEdit(edit);}} pieces={roadPieces} onPieces={()=>{setRoadEdit(false);setRoadPieces(true);}}
                onSelect={id => {
                    if (drawing||busy) return;
                    const nextIntent = roadIntentForPreset(window.cbRustBrowser, id, selectedSurface(intent),selectedVertical(intent));
                    if (nextIntent) { setRoadEdit(false); setIntent(nextIntent); }
                }} onSurface={surface => {
                    if (drawing||busy) return;
                    const config = intent && intent.Road && intent.Road.lane_config;
                    const preset = config && getRoadPreset(config.n_lanes_forward, config.n_lanes_backward);
                    const nextIntent = roadIntentForPreset(window.cbRustBrowser, (preset || DEFAULT_ROAD_PRESET).id, surface,selectedVertical(intent));
                    if (nextIntent) { setRoadEdit(false); setIntent(nextIntent); }
                }} onVertical={vertical=>{
                    if(drawing||busy)return;
                    const c=intent?.Road?.lane_config;const preset=c&&getRoadPreset(c.n_lanes_forward,c.n_lanes_backward);
                    const next=roadIntentForPreset(window.cbRustBrowser,(preset||DEFAULT_ROAD_PRESET).id,selectedSurface(intent),vertical);
                    if(next){setRoadEdit(false);setIntent(next);}
                }} cutaway={!!state.transport?.rendering?.tunnelCutaway} onCutaway={value=>{
                    window.cbReactApp.boundSetState(s=>window.update(s,{transport:{rendering:{tunnelCutaway:{$set:value}}}}));
                }} />}
        {planningMode === "paths" && <ActivePathTools agents={state.transport.rendering.activeMobility||[]} crossings={state.transport.rendering.crossings||[]} unusable={state.transport.rendering.unusableCrossings||0} intent={intent} busy={drawing||busy} master={state.planning.master} edit={roadEdit} onEdit={setRoadEdit} onSelect={kind=>{if(!drawing&&!busy){setRoadEdit(false);setIntent(activePathIntent(window.cbRustBrowser,kind));}}} />}
        {planningMode == "zoning" &&
            <Toolbar id="zoning-toolbar"
                options={{
                    Residential: { description: "Residential", color: toCSS(fromLinFloat(colors["Residential"])) },
                    Commercial: { description: "Commercial", color: toCSS(fromLinFloat(colors["Commercial"])) },
                    Industrial: { description: "Industrial", color: toCSS(fromLinFloat(colors["Industrial"])) },
                    Agricultural: { description: "Agricultural", color: toCSS(fromLinFloat(colors["Agricultural"])) }
                }}
                value={intent && intent.Zone && intent.Zone.config.land_use}
                onChange={newLandUse => {if(!drawing&&!busy)setIntent({ Zone: cbRustBrowser.new_zone_intent(newLandUse) })}}
            />}
    </ToToolPortal>
}
