/* SPDX-License-Identifier: AGPL-3.0-only */
// Choose a building, point beside a road, turn it if needed and click to place.
import * as React from 'react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { Interactive3DShape, RenderLayer, useSettings } from '../browser_utils/Utils';
import { ToToolPortal } from '../genesis';
import colors from '../colors';
import renderOrder from '../renderOrder';
import uuid from '../uuid';
import { CATEGORIES, grouped, plotContext, settledPlots } from './plots';

const good=new Float32Array([0,0,0,1,0,0.12,0.65,0.47]);
const bad=new Float32Array([0,0,0,1,0,0.8,0.12,0.05]);
let known:any[]|null=null;
const designs=():any[]=>known||(known=(window.cbRustBrowser as any).plot_designs());

// The choice lives in the planner: this tool starts afresh after every build.
export const NO_PLOT={category:'civic',number:null as number|null,turn:0};

export function PlotTool({state,projectId,tx,choice,setChoice,changes,setChanges}) {
    const api=window.cbRustBrowser as any;
    const master=state.planning.master.gestures;
    const [hover,setHover]=useState<[number,number]|null>(null);
    const {moveVsClickPointDistance}=useSettings().planning;
    // One ID from the first preview until it is built.
    const id=useRef(uuid());
    const design=designs().find(d=>d.number===choice.number);
    const look=point=>api.plot_visual(id.current,choice.number,point,choice.turn,plotContext(master,point));
    const site=useMemo(()=>design&&hover?look(hover):null,[design,hover&&hover[0],hover&&hover[1],choice.turn,master]);
    const turn=()=>setChoice(c=>({...c,turn:(c.turn+1)%4}));
    const undoable=settledPlots(changes,master);
    const undo=()=>{
        const last=undoable[0];
        if(last&&tx.set(projectId,last.id,last.before||'Bulldozed',true,true))setChanges(all=>all.filter(change=>change!==last));
    };
    const place=point=>{
        if(!design)return;
        setHover(point);
        const site=look(point);
        if(!site?.valid||!tx.start(projectId,id.current,site.intent)||!tx.finish(projectId,id.current))return;
        const built=id.current;
        setChanges(all=>[{id:built,before:null},...all].slice(0,20));
        id.current=uuid();setHover(null);
    };
    // Interactive shapes can keep an earlier callback during a drag.
    const latest=useRef<any>(null);
    latest.current={place,turn,design};
    useEffect(()=>{
        const key=(event:KeyboardEvent)=>{
            const target=event.target as HTMLElement|null;
            if(event.key.toLowerCase()!=='r'||event.repeat||event.ctrlKey||event.metaKey||event.altKey||!latest.current.design||
                target?.isContentEditable||/^(INPUT|TEXTAREA|SELECT)$/.test(target?.tagName||''))return;
            latest.current.turn();
        };
        window.addEventListener('keydown',key);
        return ()=>window.removeEventListener('keydown',key);
    },[]);
    const at=point=>point&&Number.isFinite(point[0])&&Number.isFinite(point[1])?[point[0],point[1]] as [number,number]:null;
    return <>
        {site&&<>
            {design.meshes.map(({material,mesh})=><RenderLayer key={material} renderOrder={renderOrder.building3D} decal={false}
                batches={[{mesh,instances:new Float32Array([...site.pose,...(site.valid?colors[material]:[0.8,0.12,0.05])])}]}/>)}
            <RenderLayer renderOrder={renderOrder.gestureInteractables} decal={true} batches={[{mesh:site.outline,instances:site.valid?good:bad}]}/>
        </>}
        <Interactive3DShape id="plot-map" shape={{type:'everywhere'}} zIndex={9} cursorHover="crosshair" cursorActive="crosshair"
            onEvent={e=>{
                if(e.hover?.end)setHover(null);
                else if(e.hover?.now||e.hover?.start)setHover(at(e.hover.now||e.hover.start));
                const d=e.drag;
                if(!d?.end||!d.start||(d.button!==undefined&&d.button!==0))return;
                if(Math.hypot(d.end[0]-d.start[0],d.end[1]-d.start[1])>moveVsClickPointDistance)return;
                const point=at(d.end);if(point)latest.current.place(point);
            }}/>
        <ToToolPortal>
            <div className="cb-bulldozer-panel" id="plot-tools">
                <div className="cb-bulldozer-row" role="group" aria-label="Kind of building">
                    <strong>BUILDINGS</strong>
                    {CATEGORIES.map(([category,label])=><button type="button" key={category} id={'plot-'+category} aria-pressed={choice.category===category}
                        onClick={()=>setChoice({...NO_PLOT,category})}>{label}</button>)}
                    <i/>
                    <button type="button" id="plot-turn" disabled={!design} onClick={turn}>Turn (R)</button>
                    <button type="button" id="plot-cancel" disabled={!design} onClick={()=>{setHover(null);setChoice(c=>({...c,number:null,turn:0}));}}>Cancel</button>
                    <button type="button" id="plot-undo" disabled={!undoable.length} onClick={undo}>
                        {undoable[0]?.before?'Undo removal':'Undo last building'}</button>
                </div>
                {/* The list makes way for the map once a building is chosen. */}
                {!design&&<div className="cb-plot-list">
                    {grouped(designs(),choice.category).map(([group,list])=><div className="cb-bulldozer-row" role="group" aria-label={group} key={group}>
                        <span>{group}</span>
                        {list.map(d=><button type="button" key={d.number} id={'plot-'+d.number} title={d.name} aria-pressed={d.number===choice.number}
                            onClick={()=>setChoice(c=>({...c,number:d.number,turn:0}))}>{d.label} <small>{d.lot[0]}×{d.lot[1]} m</small></button>)}
                    </div>)}
                </div>}
                <div className="cb-bulldozer-status" aria-live="polite" data-testid="plot-status" data-valid={site?String(site.valid):undefined}>
                    {!design?'Choose a building.':!site?design.label+': point beside a road and click to place it.':
                        site.valid?'Click to place the '+design.label.toLowerCase()+' here.':site.reason+'.'}
                </div>
                <div className="cb-bulldozer-hint">These buildings only appear where you place them. Remove them with the bulldozer, under Building lots.</div>
            </div>
        </ToToolPortal>
    </>;
}
