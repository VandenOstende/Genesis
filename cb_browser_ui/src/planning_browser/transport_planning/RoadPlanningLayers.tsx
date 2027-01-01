import * as React from 'react';
import renderOrder from '../../renderOrder';
import { RenderLayer } from '../../browser_utils/Utils';
import { SharedState } from '../../citybound';
import colors from '../../colors';

// TODO: share constants with Rust somehow
export const LANE_DISTANCE = 0.8 * 3.9;

const destructedAsphaltInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.destructedAsphalt]);
const plannedAsphaltInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.plannedAsphalt]);
const plannedGravelInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.plannedGravel]);
const plannedDirtInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.plannedDirt]);
const plannedRoadMarkerInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.plannedRoadMarker]);

export function RoadPlanningLayers({ state }: {
    state: SharedState;
}) {
    const { surfaceGroups, lanesToConstructMarkerGroups, lanesToConstructMarkerGapsGroups, } = state.planning.rendering.currentPreview;
    return <>
        <RenderLayer renderOrder={renderOrder.addedGesturesAsphalt} decal={true} batches={[
            ...[...surfaceGroups.Asphalt.values()].map(mesh => ({mesh, instances: plannedAsphaltInstance})),
            ...[...surfaceGroups.Gravel.values()].map(mesh => ({mesh, instances: plannedGravelInstance})),
            ...[...surfaceGroups.Dirt.values()].map(mesh => ({mesh, instances: plannedDirtInstance}))
        ]} />
        <RenderLayer renderOrder={renderOrder.addedGesturesMarker} decal={true} batches={[...lanesToConstructMarkerGroups.values()].map(groupMesh => ({
            mesh: groupMesh,
            instances: plannedRoadMarkerInstance
        }))} />
        <RenderLayer renderOrder={renderOrder.addedGesturesMarkerGap} decal={true} batches={[...lanesToConstructMarkerGapsGroups.values()].map(groupMesh => ({
            mesh: groupMesh,
            instances: plannedAsphaltInstance
        }))} />
    </>;
}
