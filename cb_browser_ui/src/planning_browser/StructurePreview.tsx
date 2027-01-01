/* SPDX-License-Identifier: AGPL-3.0-only */
// A bridge or tunnel looks the same while it is drawn as after it is built.
// The road surface itself comes from the ordinary construction preview.
import * as React from 'react';
import { useMemo } from 'react';
import { RenderLayer } from '../browser_utils/Utils';
import { ToToolPortal } from '../genesis';
import renderOrder from '../renderOrder';
import { bridgeInstance, portalInstance } from '../transport_browser/Transport';
import { entries } from './roundabouts';
import { structureDraft } from './structures';

const refused=new Float32Array([0,0,0,1,0,0.8,0.12,0.05]);

export function StructurePreview({state,projectId}) {
    const api=window.cbRustBrowser as any;
    const master=state.planning.master.gestures;
    const draft=structureDraft(state.planning.projects[projectId]);
    const key=draft&&JSON.stringify(draft);
    const preview=useMemo(()=>{
        if(!draft||typeof api.structure_preview!=='function')return null;
        return api.structure_preview(draft.id,draft.intent,entries(master).filter(([,intent])=>intent.Road));
    },[key,master]);
    if(!draft||!preview)return null;
    const name=draft.intent.Road.vertical;
    return <>
        <RenderLayer renderOrder={renderOrder.addedGesturesAsphalt-.5} decal={false} batches={[
            ...preview.bridge.map(mesh=>({mesh,instances:bridgeInstance})),
            ...preview.portals.map(mesh=>({mesh,instances:portalInstance}))]}/>
        {preview.shape&&<RenderLayer renderOrder={renderOrder.addedGesturesAsphalt-.5} decal={true} batches={[{mesh:preview.shape,instances:refused}]}/>}
        <ToToolPortal>
            <div className="cb-structure-status" role="status" data-testid="structure-status" data-valid={String(preview.valid)}>
                <span>{preview.valid?name+' fits here. Double-click to build, or add points to extend it.':preview.reason+'.'}</span>
            </div>
        </ToToolPortal>
    </>;
}
