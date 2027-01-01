import React from 'react';
import { Tooltip } from 'antd';

// Keep the original action keys for the simulation, but expose a readable label.
const shortLabels = {
    inspection: 'Inspect', zoning: 'Zones',
    residential: 'Homes', commercial: 'Shops', industrial: 'Industry',
    agricultural: 'Farms', recreational: 'Parks', administrative: 'Civic'
};

export function Toolbar(props) {
    return <div id={props.id} className="toolbar" role="group" aria-label={props.id.replace(/-/g, ' ')}>{Object.keys(props.options).filter(key => props.options[key]).map(key => {
        const { description, color, disabled } = props.options[key];
        const id = key.toLowerCase();
        const active = key === props.value;
        return <Tooltip key={key} title={description} arrowPointAtCenter={true} mouseEnterDelay={0.45} mouseLeaveDelay={0}>
            <button type="button" id={id} aria-label={description} aria-pressed={props.value !== undefined ? active : undefined}
                className={(active ? "active" : "") + (disabled ? " disabled" : "")}
                disabled={!!disabled} onClick={() => props.onChange(key)}>
                <div style={{ backgroundColor: color }} className="button-icon" aria-hidden="true"></div>
                <span className="cb-tool-label">{shortLabels[id] || description}</span>
            </button>
        </Tooltip>
    })}</div>
}
