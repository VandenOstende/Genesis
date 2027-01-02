import { PlanningMenu } from './PlanningMenu';
import * as React from 'react';
import { useState, useRef, useLayoutEffect } from 'react';
import GestureCanvas from './GestureCanvas';
import { SharedState, SetSharedState } from '../genesis';
import { Intent } from '../wasm32-unknown-unknown/release/cb_browser_ui';
import { RoadPlanningLayers } from './transport_planning/RoadPlanningLayers';
import { ZonePlanningLayers, LAND_USES } from './ZonePlanningLayers';
import { RoadInteractables } from './transport_planning/RoadInteractables';
import { ControlPoints } from './ControlPoints';
import { BulldozerTool } from './BulldozerTool';
import { ParkingLayers } from './ParkingLayers';
import { ActivePathLayers } from './ActivePathLayers';
import { PlotTool, NO_PLOT } from './PlotTool';
import { RoundaboutTool } from './RoundaboutTool';
import { RoadPieceTool } from './RoadPieceTool';
import { BusLineTool } from './BusLineTool';
import { StructurePreview } from './StructurePreview';
export type PlanningMode = 'roads' | 'zoning' | 'parking' | 'roundabout' | 'buildings' | 'bulldozer' | 'paths' | 'buses' | null;
import update from 'immutability-helper';
import uuid from '../uuid';
import { DirectTransaction } from './directTransaction';
import { managerOrigin } from '../managedSettings';
import { attachChild } from '../managedSave';

type BatchID = string;
type GroupID = string;
type GroupMesh = {};

type Project = {
    gestures: {}
}

type Mesh = {};

export type PlanningSharedState = {
    planningMode: PlanningMode,
    rendering: {
        staticMeshes: {
            GestureDot?: Mesh,
            GestureSplit?: Mesh,
            GestureChangeNLanes?: Mesh
        },
        currentPreview: {
            surfaceGroups: { Asphalt: Map<GroupID, GroupMesh>, Gravel: Map<GroupID, GroupMesh>, Dirt: Map<GroupID, GroupMesh> },
            lanesToConstructMarkerGroups: Map<BatchID, Map<GroupID, GroupMesh>>,
            lanesToConstructMarkerGapsGroups: Map<BatchID, Map<GroupID, GroupMesh>>,
            zoneGroups: Map<BatchID, Map<GroupID, GroupMesh>>,
            zoneOutlineGroups: Map<BatchID, Map<GroupID, GroupMesh>>,
            buildingOutlinesGroup: Map<BatchID, Map<GroupID, GroupMesh>>,
        },
        roadInfos: {}
    },
    master: {
        gestures: {}
    },
    projects: {
        [projectId: string]: {
            undoable_history: Project[],
            redoable_history: Project[]
            ongoing: Project
        }
    },
    currentProject: string | null
}

export const initialState: PlanningSharedState = {
    planningMode: null,
    rendering: {
        staticMeshes: {},
        currentPreview: {
            surfaceGroups: { Asphalt: new Map(), Gravel: new Map(), Dirt: new Map() },
            lanesToConstructMarkerGroups: new Map(),
            lanesToConstructMarkerGapsGroups: new Map(),
            zoneGroups: new Map(LAND_USES.map(landUse => [landUse, new Map()])),
            zoneOutlineGroups: new Map(LAND_USES.map(landUse => [landUse, new Map()])),
            buildingOutlinesGroup: new Map(),
        },
        roadInfos: {}
    },
    master: {
        gestures: {}
    },
    projects: {
    }
};

export const settingsSpec = {
    finishGestureDistance: { default: 3.0, description: "Finish Gesture Double-Click Distance", min: 0.5, max: 10.0, step: 0.1 },
    moveVsClickPointDistance: { default: 3.0, description: "Distance That Determines Move vs. Click", min: 0.5, max: 10.0, step: 0.1 }
}


export function PlanningUI(props: { state: SharedState, setState: SetSharedState }) {
    const [planningMode, setPlanningModeState] = useState<PlanningMode>(null);
    const latestMode = useRef<PlanningMode>(null);
    const setPlanningMode = (mode: PlanningMode) => {
        latestMode.current = mode;
        setPlanningModeState(mode);
        props.setState(oldState=>update(oldState,{uiMode:{$set:mode ? 'planning' : 'inspection'}}));
    };
    const [currentProject, setCurrentProject] = [
        props.state.planning.currentProject,
        (newProject) => props.setState(oldState => update(oldState, { planning: { currentProject: { $set: newProject } } }))
    ]
    const [roadEdit, setRoadEditState] = useState(false);
    const roadEditRef = useRef(false);
    const setRoadEdit = (next: boolean) => { roadEditRef.current = next; setRoadEditState(next); };
    const [addToEnd, setAddToEnd] = useState<boolean>(true);
    const [editedGesture, setEditedGesture] = useState<boolean>(false);
    const [intent, setIntentState] = useState<Intent | null>(null);
    // Stage can retain a mouse-down callback until the drag ends. Consult the
    // current tool intent even when the canvas callback predates a UI selection.
    const latestIntent = useRef<Intent | null>(null);
    const setIntent = (next: Intent | null) => {
        latestIntent.current = next;
        setIntentState(next);
    };

    const { state, setState } = props;
    const [bulldozerKind,setBulldozerKind]=useState(typeof window.cbRustBrowser.road_pieces==='function'?'Piece':'Road');
    const [roadPieces,setRoadPieces]=useState(false);
    const [pieceChanges,setPieceChanges]=useState<{before:any[],after:any[]}[]>([]);
    const [status,setStatus] = useState('');
    // Latest roundabout change first, so it can be undone from its tool.
    const [roundaboutChanges,setRoundaboutChanges]=useState<{id:string,before:any}[]>([]);
    const roundaboutChanged=(id:string,before:any)=>setRoundaboutChanges(all=>[{id,before},...all].slice(0,20));
    const [plotChoice,setPlotChoice]=useState(NO_PLOT);
    const [plotChanges,setPlotChanges]=useState<{id:string,before:any}[]>([]);
    const txRef = useRef<any>(null);
    if(!txRef.current) txRef.current = new DirectTransaction(window.cbRustBrowser, uuid, setCurrentProject, setStatus);
    const tx = txRef.current;
    useLayoutEffect(()=>attachChild(window,managerOrigin(window),()=>{
        // Keep the frame alive for native acknowledgement; prevent any new
        // drawing until the parent either saves or releases this request.
        setEditedGesture(false);setPlanningMode(null);
        return tx.prepareSave();
    },()=>tx.resumeAfterSave()),[]);
    useLayoutEffect(()=>{
        tx.observe(state.planning.projects,state.planning.master.gestures);
        if(latestMode.current && tx.phase==='idle'&&!tx.saving)tx.open();
    },[state.planning.projects,state.planning.master.gestures,planningMode,status]);
    const busy = tx.phase==='opening'||tx.phase==='finishing'||tx.phase==='building'||tx.phase==='discarding';
    const isReady = !!currentProject && tx.phase==='ready' && tx.id===currentProject;
    const cancelDrawing = () => {
        if(tx.abandon()){setEditedGesture(false);setAddToEnd(true);}
    };
    // Escape returns to selection; an already submitted build is not rolled back.
    useLayoutEffect(()=>{
        const escape=(event:KeyboardEvent)=>{
            if(event.key!=='Escape'||!latestMode.current||event.repeat)return;
            const target=event.target as HTMLElement|null;
            if(target?.isContentEditable||/^(INPUT|TEXTAREA|SELECT)$/.test(target?.tagName||''))return;
            event.preventDefault();event.stopPropagation();
            if(!tx.saving && tx.phase!=='finishing' && tx.phase!=='building')tx.abandon();
            setEditedGesture(false);setAddToEnd(true);setRoadEdit(false);setRoadPieces(false);setIntent(null);setPlanningMode(null);
        };
        window.addEventListener('keydown',escape,true);
        return ()=>window.removeEventListener('keydown',escape,true);
    },[]);
    const chooseMode = (mode: PlanningMode) => {
        if(tx.saving||editedGesture||tx.phase==='building'||tx.phase==='finishing')return;
        if(!mode&&!tx.abandon())return;
        setPlanningMode(mode);
    };
    const changingPieces = planningMode === 'roads' && roadPieces && !roadEdit && !editedGesture && !!(intent as any)?.Road;
    return <>
        <ParkingLayers state={state} projectId={currentProject} active={planningMode==='parking'} />
        <ActivePathLayers state={state} projectId={currentProject} active={planningMode==='paths'} />
        {isReady && <>
            {!changingPieces && planningMode !== "bulldozer" && planningMode !== "roundabout" && planningMode !== "buses" && planningMode !== "buildings" && <ControlPoints {...{ state, setState, currentProject, planningMode, setEditedGesture, setAddToEnd, tx }} editedGesture={editedGesture || ((planningMode === "roads" || planningMode === "paths") && !roadEdit)} />}

            {!editedGesture && roadEdit && planningMode === "roads" && <RoadInteractables {...{ state, currentProject, tx }} />}

            {!changingPieces && planningMode !== "bulldozer" && planningMode !== "roundabout" && planningMode !== "buses" && planningMode !== "buildings" && <GestureCanvas
                key={currentProject}
                tx={tx}
                state={state}
                currentProject={currentProject}
                editedGesture={editedGesture}
                setEditedGesture={setEditedGesture}
                latestIntent={latestIntent} roadEditRef={roadEditRef}
                addToEnd={addToEnd}
                setAddToEnd={setAddToEnd}
            />}
            <BulldozerTool key={currentProject} state={state} projectId={currentProject}
                active={planningMode === "bulldozer"} latestMode={latestMode} tx={tx} kind={bulldozerKind} setKind={setBulldozerKind} onRoundaboutRemoved={roundaboutChanged}
                onPlotRemoved={(id,before)=>setPlotChanges(all=>[{id,before},...all].slice(0,20))} />
            {(changingPieces || (planningMode === "bulldozer" && bulldozerKind === "Piece")) && <RoadPieceTool state={state} projectId={currentProject} tx={tx}
                lanes={changingPieces ? (intent as any).Road.lane_config : null} changes={pieceChanges} setChanges={setPieceChanges} />}
            {planningMode === "buildings" && <PlotTool state={state} projectId={currentProject} tx={tx} choice={plotChoice} setChoice={setPlotChoice}
                changes={plotChanges} setChanges={setPlotChanges} />}
            {planningMode === "roundabout" && <RoundaboutTool state={state} projectId={currentProject} tx={tx}
                changes={roundaboutChanges} setChanges={setRoundaboutChanges} onBuilt={id=>roundaboutChanged(id,null)} />}

            {planningMode === "buses" && <BusLineTool state={state} projectId={currentProject} tx={tx} />}

            {planningMode === "roads" && (editedGesture||roadEdit) && <RoadPlanningLayers state={state} />}
            {planningMode === "roads" && <StructurePreview state={state} projectId={currentProject} />}
            {(planningMode === "zoning" || planningMode === "buildings") && <ZonePlanningLayers state={state} />}
        </>}

        <PlanningMenu
            state={state}
            planningMode={planningMode}
            setPlanningMode={chooseMode}
            busy={busy} canInspect={tx.phase==='opening'||tx.phase==='discarding'} status={status} cancelDrawing={cancelDrawing}
            intent={intent}
            setIntent={setIntent}
            drawing={!!editedGesture} roadEdit={roadEdit} setRoadEdit={setRoadEdit} roadPieces={roadPieces} setRoadPieces={setRoadPieces}
            resetGesture={() => setEditedGesture(false)} />
    </>
}
