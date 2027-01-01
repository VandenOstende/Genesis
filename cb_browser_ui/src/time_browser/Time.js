import React from 'react';
import { Slider } from 'antd';
import update from 'immutability-helper';
import { centerOnCity } from '../camera/Camera';

export const initialState = {
    ticks: 0,
    time: [0, 0],
    speed: 1
}

export function Windows(props) {
    const { state, setState } = props;

    // A clicked slider would keep the arrow keys, which also move the map. Tab can still focus it.
    const releaseAfterClick = () => window.addEventListener('mouseup', () => setTimeout(() => {
        if (document.activeElement && document.activeElement.closest('.sim-time')) document.activeElement.blur();
    }, 0), { once: true });

    return <div className="sim-time" onMouseDown={releaseAfterClick}>
        {(state.time.time[0] + "").padStart(2, "0")}
        <span className="sim-time-colon">:</span>
        {(state.time.time[1] + "").padStart(2, "0")}
        <Slider className="sim-speed"
            value={state.time.speed == 0 ? 0 : Math.log2(state.time.speed) + 1}
            min={0} max={6}
            marks={{ 0: "||", 1: "1x", 3: "4x", 6: "32x" }}
            onChange={newSpeedLog => {
                const newSpeed = newSpeedLog == 0 ? 0 : Math.pow(2, newSpeedLog - 1);
                cbRustBrowser.set_sim_speed(newSpeed);
                setState(oldState => update(oldState, { time: { speed: { $set: newSpeed } } }));
            }}
            tipFormatter={speed => speed ? `Speed: ${Math.pow(2, speed - 1)}x` : "Pause"}
        />
        <button type="button" id="center-city" title="Move the camera back to your city" onClick={() => centerOnCity(setState)}>Center city</button>
    </div>
}