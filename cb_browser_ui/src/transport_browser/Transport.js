import colors from '../colors';
import renderOrder from '../renderOrder';
import carMesh from './carMesh';
import { mast, gantryMast, mastExtension, crossarm, backplate, head, hoods, redLens, amberLens, greenLens, panelRow, directionCell, arrows, stopLine, buildSignalInstances } from './signalMesh';
import { RenderLayer } from '../browser_utils/Utils';
import React from 'react';
import {meshes as activeMeshes,buildActiveInstances} from './activeMobilityMesh';
import {meshes as busMeshes,buildBusInstances,buildStopInstances,lineStops} from './busMesh';
import {trafficScale,scaledMesh} from './trafficScale';
import {crossingMesh} from './crossingMesh';

export const initialState = {
    rendering: {
        staticMeshes: {
            car: carMesh,
            signalMast: mast,
            signalGantryMast: gantryMast,
            signalMastExtension: mastExtension,
            signalCrossarm: crossarm,
            signalBackplate: backplate,
            signalHead: head,
            signalHoods: hoods,
            signalRedLens: redLens,
            signalAmberLens: amberLens,
            signalGreenLens: greenLens,
            signalPanelRow: panelRow,
            signalDirectionCell: directionCell,
            signalArrows: arrows,
            signalStopLine: stopLine
        },
        laneAsphaltGroups: new Map(),
        laneGravelGroups: new Map(),
        laneDirtGroups: new Map(),
        laneMarkerGroups: new Map(),
        joinMarkerMeshes: [],
        laneMarkerGapGroups: new Map(),
        tunnelCutaway:false,
        structureAsphaltGroups:new Map(),
        structureGravelGroups:new Map(),
        structureDirtGroups:new Map(),
        structureMarkerGroups:new Map(),
        structureGapGroups:new Map(),
        carInstances: [],
        parkedCarInstances: [],
        activeMobility: [],
        crossings: [],
        unusableCrossings: 0,
        busInstances: [],
        transit: {lines: [], people: []},
        signalStates: [],
        signalApproaches: []
    },
    diagnostics: {requestId: 0, lanes: {}, routeResults: {}}
};

const gravelInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.gravel]);
const dirtInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.dirt]);
const asphaltInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.asphalt]);
const roadMarkerInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.roadMarker]);
// Monet gamma-corrects mesh colours; the clear grass colour is already display-space.
const terrainInstance=new Float32Array([0,0,0,1,0,...colors.grass.map(c=>Math.pow(c,2.2))]);
export const bridgeInstance=new Float32Array([0,0,0,1,0,.39,.42,.43]);
export const portalInstance=new Float32Array([0,0,0,1,0,.35,.36,.34]);

export function Layers(props) {
    const { state } = props
    const meshes = state.transport.rendering.staticMeshes;
    const signals = buildSignalInstances(state.transport.rendering.signalStates,state.transport.rendering.signalApproaches);
    const activeInstances=buildActiveInstances([...state.transport.rendering.activeMobility,...state.transport.rendering.transit.people]);
    const crossings=state.transport.rendering.crossings,crossingKey=JSON.stringify((crossings||[]).map(c=>[c.points,c.stripes,c.width]));
    const zebra=React.useMemo(()=>crossingMesh(crossings),[crossingKey]);
    const buses=buildBusInstances(state.transport.rendering.busInstances);
    const busStops=buildStopInstances(lineStops(state.transport.rendering.transit));
    const scaleOf=kind=>trafficScale(kind,state.camera.distance,window.innerHeight,state.settings.camera.verticalFov);
    const activeScale={walk:scaleOf('walk'),bike:scaleOf('bicycle')};
    const busScale=scaleOf('bus'),stopScale=scaleOf('busStop');
    const visibleCar=scaledMesh(meshes.car,scaleOf('car'));
    const structureMode=state.transport.rendering.structureAsphaltGroups.size+state.transport.rendering.structureGravelGroups.size+state.transport.rendering.structureDirtGroups.size>0;
    const context=state.planning.master.gestures;
    const roadKey=React.useMemo(()=>JSON.stringify(Object.entries(context||{}).map(([id,v])=>[id,v?.[0]?.intent]).filter(([,i])=>i?.Road).sort(([a],[b])=>a.localeCompare(b))),[context]);
    const visual=React.useMemo(()=>{
        if(typeof window.cbRustBrowser?.vertical_visual_meshes!=='function')return {valid:false};
        return window.cbRustBrowser.vertical_visual_meshes(JSON.parse(roadKey));
    },[roadKey]);
    const showTerrain=structureMode&&visual.valid&&!state.transport.rendering.tunnelCutaway;
    const groundGapInstance=structureMode?new Float32Array([0,0,.12,1,0,...colors.asphalt]):asphaltInstance;

    return [
        <RenderLayer renderOrder={-100} decal={false} batches={showTerrain&&visual.terrain?[{mesh:visual.terrain,instances:terrainInstance}]:[]}/>,
        <RenderLayer
            renderOrder={renderOrder.asphalt}
            decal={!structureMode}
            batches={[
                ...[...state.transport.rendering.laneAsphaltGroups.values()].map(mesh => ({mesh, instances: asphaltInstance})),
                ...[...state.transport.rendering.laneGravelGroups.values()].map(mesh => ({mesh, instances: gravelInstance})),
                ...[...state.transport.rendering.laneDirtGroups.values()].map(mesh => ({mesh, instances: dirtInstance}))
            ]} />,
        <RenderLayer
            renderOrder={renderOrder.asphaltMarker}
            decal={!structureMode}
            batches={[...state.transport.rendering.laneMarkerGroups.values(), ...state.transport.rendering.joinMarkerMeshes].map(groupMesh => ({
                mesh: groupMesh,
                instances: roadMarkerInstance
            }))} />,
        <RenderLayer
            renderOrder={renderOrder.asphaltMarkerGap}
            decal={!structureMode}
            batches={[...state.transport.rendering.laneMarkerGapGroups.values()].map(groupMesh => ({
                mesh: groupMesh,
                instances: groundGapInstance
            }))} />,
        <RenderLayer
            renderOrder={renderOrder.trafficStopLines}
            decal={!structureMode}
            batches={[{mesh:meshes.signalStopLine,instances:signals.stopLine},...(zebra.indices.length?[{mesh:zebra,instances:roadMarkerInstance}]:[])]} />,
        // Supporting geometry is native accepted-section output; depth
        // testing and actual cutout terrain hide underground plateau normally.
        <RenderLayer renderOrder={renderOrder.trafficSignals-.95} decal={false}
            batches={structureMode&&visual.valid?[
                ...(visual.bridge||[]).map(mesh=>({mesh,instances:bridgeInstance})),
                ...(visual.portals||[]).map(mesh=>({mesh,instances:portalInstance}))
            ]:[]}/>,
        <RenderLayer
            renderOrder={renderOrder.trafficSignals-0.8}
            decal={false}
            batches={[
                ...[...state.transport.rendering.structureAsphaltGroups.values()].map(mesh=>({mesh,instances:asphaltInstance})),
                ...[...state.transport.rendering.structureGravelGroups.values()].map(mesh=>({mesh,instances:gravelInstance})),
                ...[...state.transport.rendering.structureDirtGroups.values()].map(mesh=>({mesh,instances:dirtInstance}))
            ]}/>,
        <RenderLayer renderOrder={renderOrder.trafficSignals-0.7} decal={false}
            batches={[...state.transport.rendering.structureMarkerGroups.values()].map(mesh=>({mesh,instances:roadMarkerInstance}))}/>,
        <RenderLayer renderOrder={renderOrder.trafficSignals-0.6} decal={false}
            batches={[...state.transport.rendering.structureGapGroups.values()].map(mesh=>({mesh,instances:asphaltInstance}))}/>,
        <RenderLayer renderOrder={renderOrder.trafficSignals-0.5} decal={false}
            batches={[{mesh:meshes.signalStopLine,instances:signals.structureStopLine}]}/>,
        <RenderLayer
            renderOrder={renderOrder.trafficSignals}
            decal={false}
            batches={[
                {mesh: meshes.signalMast, instances: signals.mast},
                {mesh: meshes.signalGantryMast, instances: signals.gantryMast},
                {mesh: meshes.signalMastExtension, instances: signals.mastExtension},
                {mesh: meshes.signalCrossarm, instances: signals.crossarm},
                {mesh: meshes.signalBackplate, instances: signals.backplate},
                {mesh: meshes.signalHead, instances: signals.head},
                {mesh: meshes.signalHoods, instances: signals.hoods},
                {mesh: meshes.signalRedLens, instances: signals.red},
                {mesh: meshes.signalAmberLens, instances: signals.amber},
                {mesh: meshes.signalGreenLens, instances: signals.green},
                {mesh: meshes.signalPanelRow, instances: signals.panelRow},
                {mesh: meshes.signalDirectionCell, instances: signals.directionCell},
                ...Object.entries(meshes.signalArrows).map(([movement, mesh]) => ({mesh, instances: signals[movement]}))
            ]} />,
        <RenderLayer
            renderOrder={renderOrder.cars}
            decal={false}
            batches={[{
                mesh: visibleCar,
                instances: state.transport.rendering.carInstances
            },...(state.settings.rendering.parkedCars?[{mesh:visibleCar,instances:state.transport.rendering.parkedCarInstances}]:[])]} />,
        <RenderLayer renderOrder={renderOrder.cars+.5} decal={false} batches={[
            ...['body','dark','roof'].map(part=>({mesh:scaledMesh(busMeshes[part],busScale),instances:buses[part]})),
            ...['pole','sign'].map(part=>({mesh:scaledMesh(busMeshes[part],stopScale),instances:busStops[part]}))]}/>,
        <RenderLayer renderOrder={renderOrder.cars+1} decal={false} batches={Object.entries(activeMeshes).map(([key,mesh])=>({mesh:scaledMesh(mesh,key.startsWith('walk')?activeScale.walk:activeScale.bike),instances:activeInstances[key]}))} />
    ];
}
