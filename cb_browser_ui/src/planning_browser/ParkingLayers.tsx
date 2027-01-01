// SPDX-License-Identifier: AGPL-3.0-only
import * as React from 'react';
import { useMemo } from 'react';
import { RenderLayer } from '../browser_utils/Utils';
import { ToToolPortal } from '../citybound';
import renderOrder from '../renderOrder';

const surface=new Float32Array([0,0,0,1,0,0.13,0.15,0.19]);
const lines=new Float32Array([0,0,0,1,0,0.96,0.94,0.8]);
const previewSurface=new Float32Array([0,0,0,1,0,0.12,0.3,0.38]);
const invalidSurface=new Float32Array([0,0,0,1,0,0.48,0.12,0.08]);
const gateConnected=new Float32Array([0,0,0,1,0,0.12,0.65,0.47]);
const gateDisconnected=new Float32Array([0,0,0,1,0,0.8,0.35,0.1]);

export function ParkingLayers({state,projectId,active}) {
    const master=state.planning.master;
    const project=state.planning.projects[projectId];
    const api=window.cbRustBrowser as any;
    const sites=useMemo(()=>{
        if(!api?.parking_visual)return [];
        const entries=Object.entries(master?.gestures||{}).map(([id,v]:any)=>[id,v?.[0]?.intent]).filter(([,i])=>i);
        return entries.filter(([,intent])=>intent.Parking).map(([id,intent])=>({id,layout:api.parking_visual(intent,entries.filter(([other])=>other!==id).map(([,i])=>i))})).filter(s=>s.layout);
    },[master,api]);
    const staged=useMemo(()=>{
        if(!active||!project||!api?.parking_visual)return [];
        const intents=new Map();
        for(const step of [...(project.undoable_history||[]),project.ongoing||{}]) {
            for(const [id,g] of Object.entries(step.gestures||{}) as any)if(g.intent?.Parking)intents.set(id,g.intent);
        }
        const context=Object.values(master?.gestures||{}).map((v:any)=>v?.[0]?.intent).filter(Boolean);
        return [...intents].map(([id,intent])=>({id,layout:api.parking_visual(intent,context)})).filter(s=>s.layout);
    },[master,project,api,active]);
    const capacity=sites.reduce((sum,s)=>sum+s.layout.capacity,0);
    const connected=sites.filter(s=>s.layout.connected).length;
    return <>
        <RenderLayer renderOrder={renderOrder.parkingSurface} decal={true} batches={[
            ...sites.map(s=>({mesh:s.layout.pavement,instances:surface})),
            ...sites.filter(s=>s.layout.apron.indices.length).map(s=>({mesh:s.layout.apron,instances:surface})),
            ...staged.map(s=>({mesh:s.layout.pavement,instances:s.layout.valid?previewSurface:invalidSurface})),
            ...staged.filter(s=>s.layout.apron.indices.length).map(s=>({mesh:s.layout.apron,instances:s.layout.valid?previewSurface:invalidSurface}))
        ]}/>
        <RenderLayer renderOrder={renderOrder.parkingMarkings} decal={true} batches={[
            ...sites.map(s=>({mesh:s.layout.markings,instances:lines})),
            ...sites.map(s=>({mesh:s.layout.gate,instances:s.layout.connected?gateConnected:gateDisconnected})),
            ...staged.map(s=>({mesh:s.layout.markings,instances:lines})),
            ...staged.map(s=>({mesh:s.layout.gate,instances:s.layout.connected?gateConnected:gateDisconnected}))
        ]}/>
        {active&&<ToToolPortal>
            <div className="cb-bulldozer-panel" id="parking-tools">
                <div className="cb-bulldozer-row"><strong>PARKING AREAS</strong><span><b data-testid="parking-lots">{sites.length}</b> built · <b data-testid="parking-capacity">{capacity}</b> physical bays · {connected} road-adjacent</span></div>
                <div className="cb-bulldozer-status">Draw a convex area along a road; double-click to build. Bays and access aisle must fit. Residents use reachable bays; occupied or reserved sites cannot be demolished.</div>
                {staged.length>0&&<div className="cb-bulldozer-hint" data-testid="parking-preview">{staged[staged.length-1].layout.capacity} bays • {staged[staged.length-1].layout.valid?'Ready to build':'Needs road-adjacent entrance and no road or lot overlap'}</div>}
            </div>
        </ToToolPortal>}
    </>;
}
