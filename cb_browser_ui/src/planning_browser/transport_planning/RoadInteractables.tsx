import * as React from 'react';
import { SharedState } from '../../citybound';
import { InsertControlPointInteractable } from './InsertControlPointInteractable';
import { ChangeNLanesInteractable } from './ChangeNLanesInteractable';

export function RoadInteractables({ tx,state, currentProject }: {
    tx:any;
    state: SharedState;
    currentProject: string;
}) {
    return <>
        {Object.keys(state.planning.rendering.roadInfos).map(gestureId => {
            let { centerLine, outline, nLanesForward, nLanesBackward } = state.planning.rendering.roadInfos[gestureId];
            return <>
                <InsertControlPointInteractable {...{ tx,gestureId, centerLine, state, currentProject }} />
                <ChangeNLanesInteractable {...{ tx,gestureId, centerLine, nLanesBackward, nLanesForward, state, currentProject }} />
            </>;
        })}
    </>;
}
