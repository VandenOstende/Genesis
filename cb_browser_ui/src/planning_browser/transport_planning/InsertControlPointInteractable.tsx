import * as React from 'react';
import { Interactive3DShape, RenderLayer } from '../../browser_utils/Utils';
import { SharedState } from '../../citybound';
import { useState } from 'react';
import colors from '../../colors';
import renderOrder from '../../renderOrder';
import { getGestureAsOf } from '../GestureCanvas';
import { insertRoadCorner, fitRoadDirections, roadDraftValid } from '../roadInteraction';

// TODO: also make this work for generic gestures, not just roads

export function insertControlPoint(tx,state, projectId, gestureId, anchor, point, doneInserting) {
    const next = insertRoadCorner(getGestureAsOf(state, projectId, gestureId)?.intent, anchor, point);
    const fitted=next&&fitRoadDirections(next,window.cbRustBrowser); if(fitted&&roadDraftValid(window.cbRustBrowser,fitted)) tx.set(projectId,gestureId,fitted,doneInserting,doneInserting);
}

export function InsertControlPointInteractable({ tx,gestureId, centerLine, state, currentProject }: {
    tx:any;
    gestureId: string;
    centerLine: any;
    state: SharedState;
    currentProject: string;
}): any {
    const [hoverPoint, setHoverPoint] = useState<[number, number] | null>(null);

    return <>
        {hoverPoint && <RenderLayer
            renderOrder={renderOrder.gestureInteractables}
            decal={true}
            batches={[
                {
                    mesh: state.planning.rendering.staticMeshes.GestureDot,
                    instances: new Float32Array([
                        hoverPoint[0],
                        hoverPoint[1],
                        0.0,
                        0.7, // scaled down
                        0.0,
                        ...colors.controlPointCurrentProject
                    ])
                }
            ]}
        />}

        <Interactive3DShape id={gestureId + "insert"} shape={{
            type: "path",
            path: centerLine,
            maxDistanceLeft: 2,
            maxDistanceRight: 2,
        }} zIndex={4} cursorHover="pointer" cursorActive="grabbing" onEvent={e => {
            if (e.drag && (e.drag.button===undefined||e.drag.button===0)) {
                if (e.drag.end) {
                    insertControlPoint(tx,state, currentProject, gestureId, e.drag.projectedPosition || e.drag.start, e.drag.end, true);
                }
                else if (e.drag.now) {
                    insertControlPoint(tx,state, currentProject, gestureId, e.drag.projectedPosition || e.drag.start, e.drag.now, false);
                }
            }
            if (e.hover) {
                if (e.hover.end) {
                    setHoverPoint(null);
                }
                else if (e.hover.now) {
                    setHoverPoint(e.hover.projectedPosition);
                }
            }
        }} />
    </>;
}
