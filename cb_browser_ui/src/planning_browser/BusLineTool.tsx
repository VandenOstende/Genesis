/* SPDX-License-Identifier: AGPL-3.0-only */
// Click the stops in driving order and build the line. The simulation decides
// where a stop can stand and reports how the built lines are doing.
import * as React from 'react';
import { useRef, useState } from 'react';
import { Interactive3DShape, RenderLayer, useSettings } from '../browser_utils/Utils';
import { ToToolPortal } from '../genesis';
import renderOrder from '../renderOrder';
import uuid from '../uuid';
import { buildStopInstances, cssOf, colorOf, meshes } from '../transport_browser/busMesh';
import { trafficScale, scaledMesh } from '../transport_browser/trafficScale';
import { ribbon, lineStatus, lineName } from './busLines';

type Stop = { position: [number, number], direction: [number, number] };
const strip = (color: number[]) => new Float32Array([0, 0, 0, 1, 0, ...color]);
const NEW = [0.12, 0.65, 0.47];

export function BusLineTool({ state, projectId, tx }) {
    const api = window.cbRustBrowser as any;
    const [stops, setStops] = useState<Stop[]>([]);
    const [buses, setBuses] = useState(2);
    const [hover, setHover] = useState<Stop | null>(null);
    const { moveVsClickPointDistance } = useSettings().planning;
    const id = useRef(uuid());
    const lines = state.transport.rendering.transit.lines;
    const place = (point): Stop | null => {
        if (!point || !Number.isFinite(point[0]) || !Number.isFinite(point[1])) return null;
        const found = api.snap_bus_stop([point[0], point[1]]);
        return found && { position: [found[0][0], found[0][1]], direction: [found[1][0], found[1][1]] };
    };
    const positions = stops.map(s => s.position);
    const problem = stops.length ? tx.busLineProblem(positions) : null;
    const reset = () => { id.current = uuid(); setStops([]); setHover(null); };
    const build = () => {
        if (problem || !stops.length) return;
        if (!tx.start(projectId, id.current, { BusLine: { stops: positions, buses } })) return;
        if (tx.finish(projectId, id.current)) reset();
    };
    const remove = line => tx.set(projectId, line, 'Bulldozed', true, true);
    const scale = trafficScale('busStop', state.camera.distance, window.innerHeight, state.settings.camera.verticalFov);
    const markers = buildStopInstances([...stops, ...(hover ? [hover] : [])].map(s => ({ ...s, color: 2 })));
    return <>
        <RenderLayer renderOrder={renderOrder.gestureInteractables} decal={true} batches={[
            ...lines.map(l => ({ mesh: ribbon(l.stops.map(s => s.position), true), instances: strip(colorOf(l.color)) })),
            { mesh: ribbon(hover ? [...positions, hover.position] : positions, false), instances: strip(NEW) }
        ].filter(b => b.mesh)} />
        <RenderLayer renderOrder={renderOrder.cars + 2} decal={false} batches={[{ mesh: scaledMesh(meshes.pole, scale), instances: markers.pole }, { mesh: scaledMesh(meshes.sign, scale), instances: markers.sign }]} />
        <Interactive3DShape id="bus-line-map" shape={{ type: 'everywhere' }} zIndex={9} cursorHover="crosshair" cursorActive="crosshair"
            onEvent={e => {
                if (e.hover?.end) setHover(null);
                else if (e.hover?.now || e.hover?.start) setHover(place(e.hover.now || e.hover.start));
                const d = e.drag;
                if (!d?.end || !d.start || (d.button !== undefined && d.button !== 0)) return;
                if (Math.hypot(d.end[0] - d.start[0], d.end[1] - d.start[1]) > moveVsClickPointDistance) return;
                const stop = place(d.end);
                if (stop) setStops(all => all.length < 24 ? [...all, stop] : all);
            }} />
        <ToToolPortal>
            <div className="cb-bulldozer-panel" id="bus-tools">
                <div className="cb-bulldozer-row" role="group" aria-label="New bus line">
                    <strong>BUS LINES</strong>
                    <button type="button" id="bus-fewer" aria-label="Fewer buses" disabled={buses <= 1} onClick={() => setBuses(buses - 1)}>−</button>
                    <b data-testid="bus-count">{buses} {buses === 1 ? 'bus' : 'buses'}</b>
                    <button type="button" id="bus-more" aria-label="More buses" disabled={buses >= 12} onClick={() => setBuses(buses + 1)}>+</button>
                    <button type="button" id="bus-build" disabled={!stops.length || !!problem} onClick={build}>Build line</button>
                    <button type="button" id="bus-undo-stop" disabled={!stops.length} onClick={() => setStops(stops.slice(0, -1))}>Remove last stop</button>
                    <button type="button" id="bus-cancel" disabled={!stops.length} onClick={reset}>Cancel</button>
                    <span><b data-testid="bus-stops">{stops.length}</b> new stops</span>
                </div>
                <div className="cb-bulldozer-status" aria-live="polite" data-testid="bus-status" data-valid={stops.length > 1 ? String(!problem) : undefined}>
                    {!stops.length ? 'Click beside a road to place the first stop.' : stops.length === 1 ? 'Click the next stop. Stops are visited in this order.' :
                        problem || 'Ready to build. After the last stop the buses return to the first.'}
                </div>
                <div className="cb-bus-lines" data-testid="bus-lines">{lines.map((l, i) => <div className="cb-bulldozer-row cb-bus-line" key={l.line} data-testid="bus-line" data-operating={String(l.operating)} style={{ borderLeftColor: cssOf(l.color) }}>
                    <b>{lineName(i)}</b>{lineStatus(l)}
                    <button type="button" aria-label={'Remove ' + lineName(i).toLowerCase()} onClick={() => remove(l.line)}>Remove</button>
                </div>)}</div>
                <div className="cb-bulldozer-hint">Traffic drives on the right, and a stop serves buildings on its own side of the road within 250 m. Place stops on both sides for the way back. People take the bus when it beats the car, including 3 minutes for parking and walking.</div>
            </div>
        </ToToolPortal>
    </>;
}
