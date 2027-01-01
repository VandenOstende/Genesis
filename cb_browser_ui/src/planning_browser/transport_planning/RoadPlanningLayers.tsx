import * as React from 'react';
import renderOrder from '../../renderOrder';
import { RenderLayer } from '../../browser_utils/Utils';
import { SharedState } from '../../genesis';
import colors from '../../colors';

// TODO: share constants with Rust somehow
export const LANE_DISTANCE = 0.8 * 3.9;

// A road being drawn looks like the built road; there is no separate planning look.
const asphaltInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.asphalt]);
const gravelInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.gravel]);
const dirtInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.dirt]);
const roadMarkerInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.roadMarker]);

export function RoadPlanningLayers({ state }: {
    state: SharedState;
}) {
    const { surfaceGroups, lanesToConstructMarkerGroups, lanesToConstructMarkerGapsGroups, } = state.planning.rendering.currentPreview;
    return <>
        <RenderLayer renderOrder={renderOrder.addedGesturesAsphalt} decal={true} batches={[
            ...[...surfaceGroups.Asphalt.values()].map(mesh => ({mesh, instances: asphaltInstance})),
            ...[...surfaceGroups.Gravel.values()].map(mesh => ({mesh, instances: gravelInstance})),
            ...[...surfaceGroups.Dirt.values()].map(mesh => ({mesh, instances: dirtInstance}))
        ]} />
        <RenderLayer renderOrder={renderOrder.addedGesturesMarker} decal={true} batches={[...lanesToConstructMarkerGroups.values()].map(groupMesh => ({
            mesh: groupMesh,
            instances: roadMarkerInstance
        }))} />
        <RenderLayer renderOrder={renderOrder.addedGesturesMarkerGap} decal={true} batches={[...lanesToConstructMarkerGapsGroups.values()].map(groupMesh => ({
            mesh: groupMesh,
            instances: asphaltInstance
        }))} />
    </>;
}
