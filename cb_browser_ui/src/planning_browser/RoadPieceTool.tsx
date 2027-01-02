/* SPDX-License-Identifier: AGPL-3.0-only */
// Change or remove roads piece by piece, from node to node. Click one piece,
// or drag along a road for several. Which changes fit comes from the simulation.
import * as React from 'react';
import { useMemo, useRef, useState } from 'react';
import { Interactive3DShape, RenderLayer } from '../browser_utils/Utils';
import { ToToolPortal } from '../genesis';
import renderOrder from '../renderOrder';
import uuid from '../uuid';
import { entries } from './roundabouts';
import { before, fromApi, key, lanesFor, nodesOf, pieceAt, piecesBetween, undoable } from './roadPieces';

const change=new Float32Array([0,0,0,1,0,0.1,0.55,0.42]);
const remove=new Float32Array([0,0,0,1,0,1.0,0.18,0.015]);

// Without `lanes`, the pieces are removed.
export function RoadPieceTool({state,projectId,tx,lanes,changes,setChanges}) {
    const api=window.cbRustBrowser as any;
    const master=state.planning.master.gestures;
    const context=useMemo(()=>entries(master),[master]);
    const pieces=useMemo(()=>fromApi(api.road_pieces(context)),[context]);
    const nodes=useMemo(()=>{
        const at=nodesOf(pieces),instances=new Float32Array(at.length*8);
        at.forEach(([x,y],i)=>instances.set([x,y,0,1,0,0.9,0.95,1.0],i*8));
        return instances;
    },[pieces]);
    const [shown,setShown]=useState<any[]>([]);
    const [problem,setProblem]=useState('');
    // Several pointer events can arrive before the next render.
    const drag=useRef<{last:any,found:Map<string,any>}|null>(null);
    const show=(next:any[])=>setShown(old=>old.length===next.length&&old.every((p,i)=>p===next[i])?old:next);
    const meshes=useMemo(()=>shown.map(p=>api.road_piece_mesh(p.points,p.left,p.right)),[shown]);
    const last=changes.find(c=>undoable(c,master));

    const build=(selected:any[])=>{
        const target=lanes&&lanesFor(selected,lanes);
        if(lanes&&!target){setProblem('This piece already is this type.');return;}
        const fresh=Array.from({length:selected.length*2+2},()=>uuid());
        const result=api.change_road_pieces(context,selected.map(p=>[p.road,p.index]),target||null,fresh);
        if(result.reason){setProblem(result.reason+'.');return;}
        if(!result.changed.length)return;
        const record={before:before(master,result.changed),after:result.changed};
        if(tx.apply(projectId,result.changed)){setProblem('');setChanges([record,...changes].slice(0,20));}
    };
    const pointer=e=>{
        const d=e.drag;
        if(d){
            if(d.button!==undefined&&d.button!==0)return;
            const point=d.end||d.now||d.start;
            if(!point)return;
            if(d.start&&!d.now&&!d.end){drag.current={last:point,found:new Map()};setProblem('');}
            const now=drag.current;
            if(!now)return;
            for(const piece of piecesBetween(pieces,now.last,point))now.found.set(key(piece),piece);
            now.last=point;
            const found=Array.from(now.found.values());
            show(found);
            if(d.end){drag.current=null;if(found.length)build(found);}
        }else if(e.hover?.now||e.hover?.start){
            if(drag.current)return;
            const piece=pieceAt(pieces,e.hover.now||e.hover.start);
            show(piece?[piece]:[]);
        }else if(e.hover?.end&&!drag.current)show([]);
    };
    // Interactive shapes can keep an earlier callback during a drag.
    const latest=useRef(pointer);
    latest.current=pointer;
    const undo=()=>{
        if(!last)return;
        const reason=api.road_change_refused(context,last.before);
        if(reason){setProblem(reason+'.');return;}
        if(tx.apply(projectId,last.before)){setProblem('');setChanges(changes.filter(c=>c!==last));}
    };
    const one=shown[0],count=shown.length,dot=state.planning.rendering.staticMeshes.GestureDot;
    const width=one&&one.config.n_lanes_forward+' + '+one.config.n_lanes_backward+' lanes';
    const length=shown.reduce((sum,p)=>sum+p.points.slice(1).reduce((s,q,i)=>s+Math.hypot(q[0]-p.points[i][0],q[1]-p.points[i][1]),0),0);
    return <>
        {meshes.length>0&&<RenderLayer renderOrder={renderOrder.gestureInteractables} decal={true}
            batches={meshes.map(mesh=>({mesh,instances:lanes?change:remove}))}/>}
        {dot&&nodes.length>0&&<RenderLayer renderOrder={renderOrder.gestureInteractables} decal={true} batches={[{mesh:dot,instances:nodes}]}/>}
        <Interactive3DShape id="road-piece-map" shape={{type:'everywhere'}} zIndex={9} cursorHover="crosshair" cursorActive="crosshair"
            onEvent={e=>latest.current(e)}/>
        <ToToolPortal>
            <div className="cb-bulldozer-panel" id="road-piece-tools">
                <div className="cb-bulldozer-row" role="group" aria-label="Road pieces">
                    <strong>{lanes?'CHANGE ROAD PIECES':'REMOVE ROAD PIECES'}</strong>
                    <span><b data-testid="road-pieces">{pieces.length}</b> pieces</span>
                    <button type="button" id="road-piece-undo" disabled={!last} onClick={undo}>Undo last change</button>
                </div>
                <div className="cb-bulldozer-status" aria-live="polite" data-testid="road-piece-status" data-selected={count}>
                    {problem||(!one?'Point at a road piece. Click it, or drag along the road for several pieces.':
                        (count>1?count+' pieces, ':one.whole?'Whole bridge or tunnel, ':'Piece of ')+Math.round(length)+' m, '+width+'. '+
                        (lanes?'Click to give it the chosen road type.':'Click to remove it.'))}
                </div>
                <div className="cb-bulldozer-hint">{lanes?'Choose a wider or narrower road type above. Clicking a one-way or asymmetric piece again turns it around. ':''}
                    Nodes lie at road ends and crossings, and every 15 m in between. Bridges and tunnels change as a whole.</div>
            </div>
        </ToToolPortal>
    </>;
}
