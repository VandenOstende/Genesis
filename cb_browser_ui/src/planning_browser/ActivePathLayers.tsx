import * as React from 'react';
import {useMemo} from 'react';
import {RenderLayer} from '../browser_utils/Utils';
import renderOrder from '../renderOrder';
import {PATH_TYPES,activePaths} from './activePaths';
import {crossingStatus} from '../transport_browser/crossingMesh';
const palette={Foot:[.52,.40,.25],Cycle:[.43,.09,.07],Shared:[.13,.29,.36]};
const instances=(kind,preview)=>new Float32Array([0,0,0,1,0,...(palette[kind]||palette.Foot).map(c=>preview?Math.min(1,c+.25):c)]);
export function ActivePathLayers({state,projectId,active}){
 const api:any=window.cbRustBrowser, master=state.planning.master, project=active&&projectId?state.planning.projects[projectId]:null;
 const built=useMemo(()=>activePaths(master),[master]);
 const preview=useMemo(()=>{const original=new Map(built);return activePaths(master,project).filter(([id,p])=>project&&original.get(id)!==p);},[built,master,project]);
 const meshes=useMemo(()=>built.map(([id,p])=>{if(typeof api?.active_path_mesh!=='function'||p.path?.corners?.length<2)return null;try{const mesh=api.active_path_mesh(p);return mesh?.indices?.length?{mesh,instances:instances(p.kind,false)}:null;}catch{return null;}}).filter(Boolean),[built,api]);
 const drafts=useMemo(()=>preview.map(([id,p])=>{if(typeof api?.active_path_mesh!=='function'||p.path?.corners?.length<2)return null;try{const mesh=api.active_path_mesh(p);return mesh?.indices?.length?{mesh,instances:instances(p.kind,true)}:null;}catch{return null;}}).filter(Boolean),[preview,api]);
 return <><RenderLayer renderOrder={renderOrder.asphalt-.2} decal={true} batches={meshes}/><RenderLayer renderOrder={renderOrder.addedGesturesAsphalt-.2} decal={true} batches={drafts}/></>;
}
export function ActivePathTools({intent,busy,onSelect,master,edit,onEdit,agents=[],crossings=[],unusable=0}){
 const api:any=window.cbRustBrowser;
 const graph=useMemo(()=>{try{return typeof api?.active_path_network==='function'?api.active_path_network(activePaths(master)):[];}catch{return[];}},[master,api]);
 const joins=graph.reduce((sum,p)=>sum+(p.links?.length||0),0)/2;
 return <div className="cb-bulldozer-panel" id="active-path-tools"><div className="cb-bulldozer-row" role="group" aria-label="Walking and cycling paths"><strong>PATHS</strong>{PATH_TYPES.map(p=><button type="button" id={'path-'+p.id.toLowerCase()} key={p.id} disabled={busy} aria-pressed={intent?.ActivePath?.kind===p.id} title={p.label+' · '+p.width+' · no motor vehicles'} onClick={()=>onSelect(p.id)} style={{borderBottom:'3px solid '+p.color}}>{p.label} · {p.width}</button>)}<button type="button" id="path-edit" disabled={busy} aria-pressed={edit} onClick={()=>onEdit(!edit)}>{edit?'Editing points':'Draw mode'}</button></div><div className="cb-bulldozer-status">{graph.length} built paths · {joins} compatible connections · {agents.filter(a=>a.mode==='Walk').length} walking · {agents.filter(a=>a.mode==='Bicycle').length} cycling</div><div className="cb-bulldozer-status" id="path-crossings">{crossingStatus(crossings,unusable)}</div><div className="cb-bulldozer-hint">Draw freely. Compatible paths snap and connect; no motor traffic uses them. Local household trips use actual connected paths when their building lot has access. Draw a path straight across a road to make a crossing: cars stop for people who cross. Keep some distance from junctions.</div></div>;
}
