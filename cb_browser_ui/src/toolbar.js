import React from 'react';

// Keep the original action keys for the simulation, but expose a readable label.
const shortLabels = {
    inspection: 'Inspect', zoning: 'Zones', buildings: 'Buildings',
    residential: 'Homes', commercial: 'Shops', industrial: 'Industry',
    agricultural: 'Farms', recreational: 'Parks', administrative: 'Civic'
};

export function Toolbar(props) {
    return <div id={props.id} className="toolbar" role="group" aria-label={props.id.replace(/-/g, ' ')}>{Object.keys(props.options).filter(key => props.options[key]).map(key => {
        const { description, color, disabled } = props.options[key];
        const id = key.toLowerCase();
        const active = key === props.value;
        // The browser's own title always disappears; the former popup could stay on screen after a click.
        return <button type="button" key={key} id={id} title={description} aria-label={description} aria-pressed={props.value !== undefined ? active : undefined}
                className={(active ? "active" : "") + (disabled ? " disabled" : "")}
                disabled={!!disabled} onClick={() => props.onChange(key)}>
                <div style={{ backgroundColor: color }} className="button-icon" aria-hidden="true"></div>
                <span className="cb-tool-label">{shortLabels[id] || description}</span>
            </button>
    })}</div>
}
