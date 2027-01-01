import * as React from 'react';
import { useCallback, useRef } from 'react';
import { Interactive3DShape, useSettings } from '../browser_utils/Utils';
import { vec3 } from 'gl-matrix';
import uuid from '../uuid';
import { SharedState } from '../genesis';
import { snapRoadPoint, fitRoadDirections, roadDraftValid } from './roadInteraction';
import { snapActivePoint } from './activePaths';
import { snapToRoundabout } from './roundabouts';

export default function GestureCanvas({ tx, state, currentProject, editedGesture, setEditedGesture, latestIntent, roadEditRef, addToEnd, setAddToEnd }: { tx:any, state: SharedState, currentProject, editedGesture, setEditedGesture, latestIntent, roadEditRef, addToEnd, setAddToEnd }) {
    const snapRoad = (api, roads, point, excluded = null) => snapToRoundabout(state.planning.master.gestures, point) || snapRoadPoint(api, roads, point, excluded);
    const { finishGestureDistance } = useSettings().planning;

    const lastClick = useRef<[number, number] | null>(null);
    const setPreviousClick = (point) => {lastClick.current=point?[point[0],point[1]]:null;};

    const startNewGesture = useCallback((startPoint: [number, number, number]) => {
        const intent = latestIntent.current;
        if (!intent || ((intent.Road || intent.ActivePath) && roadEditRef.current)) return;
        let gestureId = uuid();

        if(!tx.start(
            currentProject,
            gestureId,
            window.cbRustBrowser.with_control_point_added(intent, [startPoint[0], startPoint[1]], true)
        )) return;

        setEditedGesture(gestureId);
        setAddToEnd(true);
        setPreviousClick(startPoint)
    }, [setEditedGesture, setAddToEnd, setPreviousClick, currentProject, latestIntent]);

    const finishGesture = useCallback(() => {
        if(!tx.finish(currentProject,editedGesture))return;
        setEditedGesture(null);
        setPreviousClick(null);
    }, [setEditedGesture, setPreviousClick,tx,currentProject,editedGesture]);

    const addControlPoint = useCallback((point: [number, number, number], doneAdding) => {
        const currentIntent = getGestureAsOf(state, currentProject, editedGesture)?.intent;
        if (currentIntent) {
            const added=window.cbRustBrowser.with_control_point_added(currentIntent, [point[0], point[1]], addToEnd);
            const next=currentIntent.Road?fitRoadDirections(added,window.cbRustBrowser):added;
            if(!next || (next.Road&&!roadDraftValid(window.cbRustBrowser,next))) {
                // Hover right on the committed endpoint: remove stale preview
                // instead of sending a duplicate/zero-length road.
                if(!doneAdding)tx.set(currentProject,editedGesture,currentIntent,false);
                if(next)tx.message("Invalid road: incomplete, too tight or crossing itself. Use separate connected roads.");
                return false;
            }
            if(tx.status?.startsWith("Invalid road:"))tx.message("Add points, then double-click to build.");
            return tx.set(currentProject, editedGesture, next, doneAdding);
        } else {
            console.error("Couldn't get existing gesture state for gesture:" + editedGesture);
        }
    }, [state, currentProject, editedGesture, addToEnd]);

    return <Interactive3DShape
        id="planningCanvas"
        key="planningCanvas"
        shape={{
            type: "everywhere",
        }}
        zIndex={1}
        cursorHover={"crosshair"}
        cursorActive="pointer"
        onEvent={e => {
            if (e.hover && e.hover.now) {
                if (editedGesture) { const i = getGestureAsOf(state, currentProject, editedGesture)?.intent; const point = i?.Road ? (i.Road.vertical&&i.Road.vertical!=="Ground"?e.hover.now:snapRoad(window.cbRustBrowser, state.planning.rendering.roadInfos, e.hover.now, editedGesture)) : i?.ActivePath ? snapActivePoint(window.cbRustBrowser,state.planning.master,i,e.hover.now,editedGesture) : e.hover.now; addControlPoint(point, false); }
            }
            if (e.drag && e.drag.end && (e.drag.button===undefined||e.drag.button===0) && vec3.dist(e.drag.start,e.drag.end)<finishGestureDistance) {
                if (editedGesture) {
                    const i = getGestureAsOf(state, currentProject, editedGesture)?.intent;
                    const point = i?.Road ? (i.Road.vertical&&i.Road.vertical!=="Ground"?e.drag.end:snapRoad(window.cbRustBrowser, state.planning.rendering.roadInfos, e.drag.end, editedGesture)) : i?.ActivePath ? snapActivePoint(window.cbRustBrowser,state.planning.master,i,e.drag.end,editedGesture) : e.drag.end;
                    const corners=i?.Road?.path?.corners||i?.ActivePath?.path?.corners||i?.Zone?.boundary?.corners||i?.Parking?.corners?.map(position=>({position}));
                    const committedEnd=corners && corners[addToEnd?corners.length-1:0]?.position;
                    const last=lastClick.current||committedEnd;
                    if (last && Math.hypot(point[0]-last[0],point[1]-last[1]) < finishGestureDistance) {
                        finishGesture();
                    } else {
                        if(addControlPoint(point, true))setPreviousClick(point);
                    }
                } else if (latestIntent.current) {
                    const point = latestIntent.current.Road ? (latestIntent.current.Road.vertical&&latestIntent.current.Road.vertical!=="Ground"?e.drag.end:snapRoad(window.cbRustBrowser, state.planning.rendering.roadInfos, e.drag.end)) : latestIntent.current.ActivePath ? snapActivePoint(window.cbRustBrowser,state.planning.master,latestIntent.current,e.drag.end) : e.drag.end;
                    startNewGesture(point);
                }
            }
        }} />
}

export function getGestureAsOf(state, projectId, gestureId) {
    if (projectId && state.planning.projects[projectId]) {
        let project = state.planning.projects[projectId];
        for (let i = project.undoable_history.length - 1; i >= 0; i--) {
            let gestureInStep = project.undoable_history[i].gestures[gestureId];
            if (gestureInStep) {
                return gestureInStep;
            }
        }
    }
    return state.planning.master.gestures[gestureId]?.[0];
}
