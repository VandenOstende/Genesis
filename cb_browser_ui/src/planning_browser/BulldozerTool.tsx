/* SPDX-License-Identifier: AGPL-3.0-only */
import * as React from 'react';
import { useMemo, useRef, useState, useLayoutEffect } from 'react';
import { Interactive3DShape, RenderLayer, useSettings } from '../browser_utils/Utils';
import { ToToolPortal } from '../genesis';
import renderOrder from '../renderOrder';
import { demolitionPlan, candidates, pick } from './bulldozer';
import { isPlotted } from './plots';

const red = new Float32Array([0,0,0,1,0,1.0,0.015,0.01]);
const orange = new Float32Array([0,0,0,1,0,1.0,0.18,0.015]);
const categories = [['Piece','Road pieces'], ['Road','Whole roads'], ['Roundabout','Roundabouts'], ['Zone','Zones'], ['Building','Building lots'], ['Parking','Parking lots'], ['ActivePath','Paths']];

export function BulldozerTool({state, projectId, active, latestMode,tx,kind,setKind,onRoundaboutRemoved,onPlotRemoved}) {
    const [hover, setHover] = useState<{id:string|null,status:string}>({id:null,status:'empty'});
    const [lastAction, setLastAction] = useState('');
    const committed = state.planning.projects[projectId];
    const plan = useMemo(() => demolitionPlan(state.planning.master, committed),
        [state.planning.master, committed]);
    const api: any = window.cbRustBrowser;
    const available = !!(api && api.bulldozer_area && api.bulldozer_outline);
    const targets = useMemo(() => active && available ?
        candidates(plan.current, kind, intent=>api.bulldozer_area(intent)) : [],
        [plan, kind, active, available, api]);
    const pending = useMemo(() => available ? Array.from(plan.pending.entries()).map(([id,intent])=>{
        const area = api.bulldozer_area(intent);
        return area ? {id, mesh:api.bulldozer_outline(area)} : null;
    }).filter(Boolean) : [], [plan, api, available]);
    const hoverMesh = useMemo(() => {
        const target = targets.find(t => t.id === hover.id);
        return target ? api.bulldozer_outline(target.area) : null;
    }, [targets, hover.id, api]);

    // Stage remembers pointer-down handlers. Always consult the newest state
    // and current mode; never allow a drag from an old tool to delete anything.
    const latest = useRef<any>(null);
    latest.current = { state, targets, kind, committed, plan, active };
    useLayoutEffect(()=>()=>{latest.current=null;},[]);
    const queued = useRef<string|null>(null);
    const isQueued = queued.current !== null && plan.current.has(queued.current);
    if (!isQueued) queued.current = null;
    const {moveVsClickPointDistance} = useSettings().planning;
    const selectAt = (point) => {
        const now = latest.current;
        if (!point || ![point[0],point[1]].every(Number.isFinite)) return {status:'empty'};
        if (!now || latestMode.current !== 'bulldozer' || !now.active || !now.committed ||
            now.state.camera.panning || now.state.camera.rotating ||
            now.state.camera.keyboardPanning?.x || now.state.camera.keyboardPanning?.y) {
            return {status:'empty'};
        }
        // A building gesture can outlive a site cut by a later road. Only
        // target lots where an actual rendered building still exists.
        if (now.kind === 'Building' && !Object.values(now.state.households.buildingShapes || {})
            .some(area=>api.point_in_area([point[0],point[1]],area))) return {status:'empty'};
        return pick(now.targets,point,(p,area)=>api.point_in_area(p,area));
    };
    const handleHover = point => {
        const result = selectAt(point);
        const id = result.target ? result.target.id : null;
        setHover(prev => prev.id === id && prev.status === result.status ? prev : {id,status:result.status});
        return result;
    };
    const count = pending.length;
    return <>
        {/* Keep queued removal outlines visible when another planning tool is
            selected. Undo and redo rebuild them from real history. */}
        {pending.length > 0 && <RenderLayer renderOrder={renderOrder.gestureInteractables} decal={true}
            batches={pending.map(p=>({mesh:p.mesh,instances:red}))} />}
        {active && available && kind !== 'Piece' && <>
            {hoverMesh && <RenderLayer renderOrder={renderOrder.gestureInteractables} decal={true}
                batches={[{mesh:hoverMesh,instances:orange}]} />}
            <Interactive3DShape id="bulldozer-map" shape={{type:'everywhere'}} zIndex={9}
                cursorHover="crosshair" cursorActive="crosshair" onEvent={e=>{
                    if (e.hover?.end) setHover({id:null,status:'empty'});
                    else if (e.hover?.start || e.hover?.now) handleHover(e.hover.now || e.hover.start);
                    if (!e.drag?.end || !latest.current || latestMode.current !== 'bulldozer' ||
                        (e.drag.button !== undefined && e.drag.button !== 0)) return;
                    const p=e.drag.end, s=e.drag.start;
                    if (!s || Math.hypot(p[0]-s[0],p[1]-s[1]) > moveVsClickPointDistance) return;
                    const result=handleHover(p);
                    if (queued.current !== null || result.status !== 'selected') return;
                    const id=result.target.id;
                    // Deletion replaces exactly one gesture with a real
                    // tombstone; normal plan service computes destruction.
                    if(!tx.set(projectId,id,'Bulldozed',true,true))return;
                    if(latest.current.kind==='Roundabout')onRoundaboutRemoved?.(id,result.target.intent);
                    if(isPlotted(result.target.intent))onPlotRemoved?.(id,result.target.intent);
                    queued.current=id;
                    setLastAction('Removing '+(latest.current.kind==='ActivePath'?'path':latest.current.kind.toLowerCase())+'.');
                }}/>
        </>}
        {active && <ToToolPortal>
            <div className="cb-bulldozer-panel" id="bulldozer-tools">
                <div className="cb-bulldozer-row" role="group" aria-label="Demolition category">
                    <strong>DEMOLITION</strong>
                    {categories.filter(([id])=>id!=='Piece'||api?.road_pieces).map(([id,label])=><button type="button" key={id}
                        id={'bulldoze-'+id.toLowerCase()} aria-pressed={kind===id}
                        onClick={()=>{setKind(id);setHover({id:null,status:'empty'});setLastAction('');}}>{label}</button>)}
                    <span><b data-testid="bulldozer-pending">{count}</b> pending</span>
                </div>
                {kind !== 'Piece' && <div className="cb-bulldozer-status" aria-live="polite">
                    {!available ? 'Demolition requires matching updated browser and server.' :
                        isQueued ? 'Waiting for updated plan...' :
                        hover.status==='ambiguous' ? 'Multiple objects overlap here. Choose a clear part of the desired object.' :
                        hover.status==='selected' ? 'Click the outlined '+(kind==='ActivePath'?'path':kind.toLowerCase())+' to remove immediately.' :
                        lastAction || 'Hover over an object in the chosen category, then click to remove immediately.'}
                </div>}
                {kind !== 'Piece' && <div className="cb-bulldozer-hint">
                    {kind === 'Road' ? 'Removes the whole drawn road; use a clear section, not a crossing.' :
                     kind === 'Roundabout' ? 'Removes the roundabout; its roads meet in an ordinary junction again.' :
                     kind === 'Zone' ? 'Removes the entire zoning designation; existing buildings are separate.' :
                     kind === 'Parking' ? 'Removes the selected parking lot and releases its footprint for redevelopment.' :
                     kind === 'ActivePath' ? 'Removes the selected walking or cycling path, not nearby roads.' : 'Removes the selected building lot; households leave and the lot can redevelop if still zoned. Buildings you placed yourself do not come back.'}
                    {' '}Clicking applies demolition directly.
                </div>}
            </div>
        </ToToolPortal>}
    </>;
}
