import * as React from 'react';
import renderOrder from '../renderOrder';
import { RenderLayer } from '../browser_utils/Utils';
import { SharedState, ToWindowPortal } from '../genesis';
import { shadersForLandUses } from './stripedShaders';
import colors from '../colors';
import { zonesWithoutRoad } from './zoneRoads';

export const LAND_USES = [
    "Residential",
    "Commercial",
    "Industrial",
    "Agricultural",
    "Recreational",
    "Administrative",
];

const landUseInstances = new Map(LAND_USES.map(landUse => [landUse, new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors[landUse]])]));
const buildingOutlinesInstance = new Float32Array([0.0, 0.0, 0.0, 1.0, 0.0, ...colors.buildingOutlines]);

export function ZonePlanningLayers({ state }: {
    state: SharedState;
}) {
    const { zoneGroups, zoneOutlineGroups, buildingOutlinesGroup } = state.planning.rendering.currentPreview;
    const gestures = state.planning.master.gestures;
    const loose = React.useMemo(() => zonesWithoutRoad(gestures, intent => (window.cbRustBrowser as any).bulldozer_area(intent)), [gestures]);
    return <>
        {loose > 0 && <ToWindowPortal><div className="zone-road-hint" role="status">
            {loose === 1 ? 'One zone does' : loose + ' zones do'} not touch a road, so nothing can be built there.
            Draw the zone up to or over the edge of a road, or build a road along it.
        </div></ToWindowPortal>}
        {[...zoneGroups.entries()].map(([landUse, groups]) => <RenderLayer renderOrder={renderOrder.addedGesturesZones} decal={true} batches={[...groups.values()].map(groupMesh => ({
            mesh: groupMesh,
            instances: landUseInstances.get(landUse)
        }))} />)}
        {[...zoneGroups.entries()].reverse().map(([landUse, groups]) => <RenderLayer renderOrder={renderOrder.addedGesturesZonesStipple} decal={true} shader={shadersForLandUses[landUse]} batches={[...groups.values()].map(groupMesh => ({
            mesh: groupMesh,
            instances: landUseInstances.get(landUse)
        }))} />)}
        {[...zoneOutlineGroups.entries()].map(([landUse, groups]) => <RenderLayer renderOrder={renderOrder.addedGesturesZonesOutlines} decal={true} batches={[...groups.values()].map(groupMesh => ({
            mesh: groupMesh,
            instances: landUseInstances.get(landUse)
        }))} />)}
        <RenderLayer renderOrder={renderOrder.buildingOutlines} decal={true} batches={[...buildingOutlinesGroup.values()].map(groupMesh => ({
            mesh: groupMesh,
            instances: buildingOutlinesInstance
        }))} />
    </>;
}
