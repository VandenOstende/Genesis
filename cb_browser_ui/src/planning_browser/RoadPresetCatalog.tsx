/* SPDX-License-Identifier: AGPL-3.0-only */
import * as React from 'react';
import { ROAD_PRESETS, ROAD_SURFACES, selectedSurface, selectedVertical, getRoadPreset } from './roadPresets';

function LaneDiagram({ forward, backward, surface }: { forward: number, backward: number, surface: string }) {
    const total = forward + backward;
    const laneWidth = 9;
    const height = total * laneWidth;
    const top = (62 - height) / 2;
    const forwardStart = top + backward * laneWidth;

    function arrow(y: number, isForward: boolean) {
        return <g key={y} stroke="#f4f8fa" strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round" fill="none">
            {isForward
                ? <path d={`M42 ${y} H57 m-4 -3 l4 3 -4 3`} />
                : <path d={`M57 ${y} H42 m4 -3 l-4 3 4 3`} />}
        </g>;
    }

    return <svg className="cb-road-diagram" viewBox="0 0 100 62" aria-hidden="true" focusable="false">
        <rect x="7" y={top - 2} width="86" height={height + 4} rx="4" fill="#466576" />
        <rect x="8" y={top} width="84" height={height} rx="2" fill={surface === 'Dirt' ? '#805334' : surface === 'Gravel' ? '#a99973' : '#283a47'} />
        {surface === 'Asphalt' && Array.from({ length: total - 1 }, (_, i) => {
            const y = top + (i + 1) * laneWidth;
            const center = backward > 0 && forward > 0 && i + 1 === backward;
            return <line key={i} x1="11" x2="89" y1={y} y2={y}
                stroke={center ? '#70d4c2' : '#b4c3cd'} strokeWidth={center ? 1.65 : 0.9} strokeDasharray={center ? undefined : '5 4'} />;
        })}
        {Array.from({ length: backward }, (_, i) => arrow(top + (i + 0.5) * laneWidth, false))}
        {Array.from({ length: forward }, (_, i) => arrow(forwardStart + (i + 0.5) * laneWidth, true))}
    </svg>;
}

export function RoadPresetCatalog({ intent, drawing, onSelect, onSurface, onVertical, cutaway, onCutaway, roadEdit, onEdit, pieces, onPieces }: {
    intent: any, drawing: boolean, onSelect: (id: string) => void, onSurface: (surface: string) => void, onVertical: (profile:string)=>void, cutaway:boolean,onCutaway:(value:boolean)=>void, roadEdit: boolean, onEdit: (value: boolean) => void, pieces: boolean, onPieces: () => void
}) {
    const config = intent && intent.Road && intent.Road.lane_config;
    const surface = selectedSurface(intent);
    const vertical=selectedVertical(intent);
    const active = config && getRoadPreset(config.n_lanes_forward, config.n_lanes_backward);
    return <div id="road-preset-catalog" className="cb-road-catalog" role="group" aria-label="Road catalog">
        <div className="cb-road-catalog-header">
            <div className="cb-road-catalog-title">
                <strong>ROAD CATALOG</strong><span>{surface} &middot; {vertical}</span>
            </div>
            <span className="cb-road-catalog-hint" aria-live="polite">
                {drawing ? 'Double-click to finish this road.' : pieces ? 'Choose a road type, then click the pieces that should get it.' : roadEdit ? 'Click the centreline to edit; invalid grades are rejected.' : vertical==='Ground'?'Draw a new road. Endpoints snap to surface streets.':'Draw at least 250 m, straight or with gentle bends. Ramps rise 6%.'}
            </span>
        </div>
        <div className="cb-road-tools" role="group" aria-label="Road tools">
            <button type="button" id="road-mode-draw" aria-pressed={!roadEdit&&!pieces} disabled={drawing} onClick={() => onEdit(false)}>Draw</button>
            {typeof (window.cbRustBrowser as any).road_pieces==='function' && <button type="button" id="road-mode-pieces" aria-pressed={pieces} disabled={drawing} onClick={onPieces}>Change pieces</button>}
            <button type="button" id="road-mode-edit" aria-pressed={roadEdit} disabled={drawing} onClick={() => onEdit(true)}>Edit shape</button>
            <span className="cb-road-catalog-hint">{pieces ? "Widen or narrow from node to node" : roadEdit ? "Drag points to move a road" : vertical==="Ground"?"Surface snapping on":"Structure snapping off"}</span>
        </div>
        <div className="cb-road-surfaces" role="group" aria-label="Road surface">
            {ROAD_SURFACES.map(material => <button key={material.id} type="button"
                id={`road-surface-${material.id.toLowerCase()}`} disabled={drawing}
                aria-pressed={surface === material.id} title={material.description}
                onClick={() => onSurface(material.id)}>
                <span className="cb-road-swatch" style={{background:material.swatch}} aria-hidden="true" />
                {material.label}
            </button>)}
            <span className="cb-road-catalog-hint">Visual surface only; traffic uses existing lane rules.</span>
        </div>
        {!pieces && typeof window.cbRustBrowser.new_road_intent_with_profile==='function' && <div className="cb-road-surfaces" role="group" aria-label="Road elevation">
            {["Ground","Bridge","Tunnel"].map(p=><button type="button" key={p}
                id={"road-profile-"+p.toLowerCase()} disabled={drawing}
                aria-pressed={vertical===p} onClick={()=>onVertical(p)}>
                {p==="Ground"?"Surface":p==="Bridge"?"Bridge +6 m":"Tunnel -6 m"}
            </button>)}
            <button type="button" id="road-tunnel-cutaway" aria-pressed={cutaway} onClick={()=>onCutaway(!cutaway)}>{cutaway?"Cutaway ON":"Show tunnel cutaway"}</button>
            <span className="cb-road-catalog-hint">At least 250 m, bends from 60 m radius, 6% ramps. Cross other roads at the level part.</span>
        </div>}
        <div className="cb-road-catalog-grid">
            {ROAD_PRESETS.map(preset => <button
                type="button" className="cb-road-preset" id={`road-preset-${preset.id}`}
                key={preset.id}
                aria-label={`${preset.label}, ${preset.forward} forward and ${preset.backward} backward lanes`}
                aria-pressed={!!active && active.id === preset.id}
                disabled={drawing}
                onClick={() => onSelect(preset.id)}>
                <LaneDiagram forward={preset.forward} backward={preset.backward} surface={surface} />
                <span className="cb-road-preset-label">{preset.label}</span>
                <span className="cb-road-preset-detail">{preset.detail}</span>
            </button>)}
        </div>
    </div>;
}
