/* SPDX-License-Identifier: AGPL-3.0-only */
// Point at a crossing, click to place, check the preview, then build. Shape
// and validity come from the simulation's own road planner.
import * as React from 'react';
import { useMemo, useRef, useState } from 'react';
import { Interactive3DShape, RenderLayer, useSettings } from '../browser_utils/Utils';
import { ToToolPortal } from '../genesis';
import renderOrder from '../renderOrder';
import uuid from '../uuid';
import { SIZES, entries, settled } from './roundabouts';

const road=new Float32Array([0,0,0,1,0,0.12,0.3,0.38]);
const good=new Float32Array([0,0,0,1,0,0.12,0.65,0.47]);
const bad=new Float32Array([0,0,0,1,0,0.8,0.12,0.05]);

export const DEFAULT_RADIUS=SIZES[1].radius;

// The size lives in the planner: this tool starts afresh after every build.
export function RoundaboutTool({state,projectId,tx,radius,setRadius,changes,setChanges,onBuilt}) {
    const api=window.cbRustBrowser as any;
    const master=state.planning.master.gestures;
    const [hover,setHover]=useState<[number,number]|null>(null);
    const [placed,setPlaced]=useState<[number,number]|null>(null);
    const {moveVsClickPointDistance}=useSettings().planning;
    const context=useMemo(()=>entries(master),[master]);
    // One ID from the first preview until it is built.
    const id=useRef(uuid());
    const center=placed||hover;
    const site=useMemo(()=>center&&api.roundabout_visual(id.current,{Roundabout:{center,radius}},context),
        [center&&center[0],center&&center[1],radius,context]);
    // Interactive shapes can keep an earlier callback during a drag.
    const latest=useRef<any>(null);
    latest.current={context,placed};
    const snap=point=>{
        if(!point||!Number.isFinite(point[0])||!Number.isFinite(point[1]))return null;
        const p=api.snap_roundabout([point[0],point[1]],latest.current.context);
        return [p[0],p[1]] as [number,number];
    };
    const built=Object.values(master).filter((v:any)=>v?.[0]?.intent?.Roundabout).length;
    const undoable=settled(changes,master);
    const build=()=>{
        if(!placed||!site?.valid)return;
        if(!tx.start(projectId,id.current,{Roundabout:{center:placed,radius}}))return;
        if(!tx.finish(projectId,id.current))return;
        onBuilt(id.current);
        id.current=uuid();setPlaced(null);setHover(null);
    };
    const undo=()=>{
        const last=undoable[0];
        if(last&&tx.set(projectId,last.id,last.before||'Bulldozed',true,true)){setPlaced(null);setChanges(changes.filter(change=>change!==last));}
    };
    return <>
        {site&&<>
            <RenderLayer renderOrder={renderOrder.addedGesturesAsphalt} decal={true} batches={[{mesh:site.lanes,instances:site.valid?road:bad}]}/>
            <RenderLayer renderOrder={renderOrder.gestureInteractables} decal={true} batches={[{mesh:site.outline,instances:site.valid?good:bad}]}/>
        </>}
        <Interactive3DShape id="roundabout-map" shape={{type:'everywhere'}} zIndex={9} cursorHover="crosshair" cursorActive="crosshair"
            onEvent={e=>{
                if(e.hover?.end)setHover(null);
                else if((e.hover?.now||e.hover?.start)&&!latest.current.placed)setHover(snap(e.hover.now||e.hover.start));
                const d=e.drag;
                if(!d?.end||!d.start||(d.button!==undefined&&d.button!==0))return;
                if(Math.hypot(d.end[0]-d.start[0],d.end[1]-d.start[1])>moveVsClickPointDistance)return;
                const point=snap(d.end);if(point)setPlaced(point);
            }}/>
        <ToToolPortal>
            <div className="cb-bulldozer-panel" id="roundabout-tools">
                <div className="cb-bulldozer-row" role="group" aria-label="Roundabout size">
                    <strong>ROUNDABOUTS</strong>
                    {SIZES.map(size=><button type="button" key={size.id} id={'roundabout-'+size.id} aria-pressed={radius===size.radius}
                        onClick={()=>setRadius(size.radius)}>{size.label}</button>)}
                    <span><b data-testid="roundabouts-built">{built}</b> built</span>
                </div>
                <div className="cb-bulldozer-row" role="group" aria-label="Roundabout actions">
                    <button type="button" id="roundabout-build" disabled={!placed||!site?.valid} onClick={build}>Build</button>
                    <button type="button" id="roundabout-cancel" disabled={!placed} onClick={()=>{setPlaced(null);setHover(null);}}>Cancel</button>
                    <button type="button" id="roundabout-undo" disabled={!undoable.length} onClick={undo}>
                        {undoable[0]?.before?'Undo removal':'Undo last roundabout'}</button>
                </div>
                <div className="cb-bulldozer-status" aria-live="polite" data-testid="roundabout-status" data-valid={site?String(site.valid):undefined}>
                    {!site?'Point at a crossing or a road and click to place a roundabout.':
                        !site.valid?site.reason+'.':
                        placed?'This roundabout fits. Build it, or click elsewhere to move it.':'Click to place the roundabout here.'}
                </div>
                <div className="cb-bulldozer-hint">Cars on the ring have priority. Roads must point towards the centre. Remove roundabouts with the bulldozer.</div>
            </div>
        </ToToolPortal>
    </>;
}
