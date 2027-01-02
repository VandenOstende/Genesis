/* SPDX-License-Identifier: AGPL-3.0-only */
// The first click puts the centre down, then the ring follows the mouse until
// the next click builds it. Holding the button and letting go works as well.
// Shape and validity come from the simulation's own road planner.
import * as React from 'react';
import { useMemo, useRef, useState } from 'react';
import { Interactive3DShape, RenderLayer } from '../browser_utils/Utils';
import { ToToolPortal } from '../genesis';
import renderOrder from '../renderOrder';
import uuid from '../uuid';
import { entries, leastRadius, radiusAt, settled } from './roundabouts';

const road=new Float32Array([0,0,0,1,0,0.12,0.3,0.38]);
const good=new Float32Array([0,0,0,1,0,0.12,0.65,0.47]);
const bad=new Float32Array([0,0,0,1,0,0.8,0.12,0.05]);

// A press that moved this many metres was a drag, not a click.
const PULL=8;
type Point=[number,number];
type Ring={center:Point,least:number,radius:number};

// This tool starts afresh after every build.
export function RoundaboutTool({state,projectId,tx,changes,setChanges,onBuilt}) {
    const api=window.cbRustBrowser as any;
    const master=state.planning.master.gestures;
    const [hover,setHover]=useState<Ring|null>(null);
    const [placed,setPlacedState]=useState<Ring|null>(null);
    const limits=useMemo(()=>api.roundabout_radius_limits() as [number,number],[]);
    const context=useMemo(()=>entries(master),[master]);
    // One ID from the first preview until it is built.
    const id=useRef(uuid());
    const ring=placed||hover;
    const look=(center:Point,radius:number)=>api.roundabout_visual(id.current,{Roundabout:{center,radius}},context);
    const site=useMemo(()=>ring&&look(ring.center,ring.radius),[ring&&ring.center[0],ring&&ring.center[1],ring&&ring.radius,context]);
    // Several pointer events can arrive before the next render.
    const held=useRef<Ring|null>(null);
    const setPlaced=(next:Ring|null)=>{held.current=next;setPlacedState(next);};
    const press=useRef<{placed:boolean}|null>(null);
    const at=point=>point&&Number.isFinite(point[0])&&Number.isFinite(point[1])?[point[0],point[1]] as Point:null;
    const ringAt=(point:Point):Ring=>{
        const p=api.snap_roundabout(point,context),center:Point=[p[0],p[1]];
        // Pointing along the same spot needs no new search.
        if(hover&&hover.center[0]===center[0]&&hover.center[1]===center[1])return hover;
        const least=leastRadius(radius=>look(center,radius)?.valid,limits);
        return {center,least,radius:least};
    };
    const sized=(ring:Ring,point:Point):Ring=>({...ring,radius:radiusAt(ring.center,point,[ring.least,limits[1]])});
    const built=Object.values(master).filter((v:any)=>v?.[0]?.intent?.Roundabout).length;
    const undoable=settled(changes,master);
    const build=({center,radius}:Ring)=>{
        if(!look(center,radius)?.valid)return false;
        if(!tx.start(projectId,id.current,{Roundabout:{center,radius}})||!tx.finish(projectId,id.current))return false;
        onBuilt(id.current);
        id.current=uuid();setPlaced(null);setHover(null);
        return true;
    };
    const pointer=e=>{
        const d=e.drag;
        if(d){
            if(d.button!==undefined&&d.button!==0)return;
            if(!d.now&&!d.end){
                const point=at(d.start),first=!held.current;
                press.current={placed:first};
                if(point&&first)setPlaced(ringAt(point));
                return;
            }
            const point=at(d.end||d.now),start=at(d.start),ring=held.current;
            if(!point||!start||!ring)return;
            const pulled=Math.hypot(point[0]-start[0],point[1]-start[1])>PULL,next=sized(ring,point);
            // A slightly unsteady first click still only places the centre.
            if(press.current?.placed&&!pulled)return;
            setPlaced(next);
            if(!d.end||build(next))return;
            // It does not fit: a click well outside the ring starts over there.
            if(!pulled&&Math.hypot(point[0]-ring.center[0],point[1]-ring.center[1])>limits[1]+PULL)setPlaced(ringAt(point));
        }else if(e.hover?.now||e.hover?.start){
            const point=at(e.hover.now||e.hover.start);
            if(!point)return;
            if(held.current)setPlaced(sized(held.current,point));else setHover(ringAt(point));
        }else if(e.hover?.end)setHover(null);
    };
    // Interactive shapes can keep an earlier callback during a drag.
    const latest=useRef(pointer);
    latest.current=pointer;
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
            onEvent={e=>latest.current(e)}/>
        <ToToolPortal>
            <div className="cb-bulldozer-panel" id="roundabout-tools">
                <div className="cb-bulldozer-row" role="group" aria-label="Roundabout actions">
                    <strong>ROUNDABOUTS</strong>
                    <span><b data-testid="roundabouts-built">{built}</b> built</span>
                    <button type="button" id="roundabout-cancel" disabled={!placed} onClick={()=>{setPlaced(null);setHover(null);}}>Cancel</button>
                    <button type="button" id="roundabout-undo" disabled={!undoable.length} onClick={undo}>
                        {undoable[0]?.before?'Undo removal':'Undo last roundabout'}</button>
                </div>
                <div className="cb-bulldozer-status" aria-live="polite" data-testid="roundabout-status" data-valid={site?String(site.valid):undefined}>
                    {!site||!ring?'Point at a crossing or a road and click to place a roundabout.':
                        placed?<><b data-testid="roundabout-size">{2*ring.radius} m across.</b> {site.valid?'Move the mouse to change the size, then click to build.':site.reason+'.'}</>:
                        site.valid?'Click to place the centre here.':site.reason+'.'}
                </div>
                <div className="cb-bulldozer-hint">Cars on the ring have priority. Roads must point towards the centre. Remove roundabouts with the bulldozer.</div>
            </div>
        </ToToolPortal>
    </>;
}
