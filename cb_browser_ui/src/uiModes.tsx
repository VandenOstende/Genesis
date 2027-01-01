import * as React from 'react';
import { ToToolPortal, ToWindowPortal } from './citybound';
import { Toolbar } from './toolbar';
import { PlanningUI } from './planning_browser/Planning';
import * as Households from './households_browser/Households';
import {TrafficDashboard} from './transport_browser/TrafficDashboard';
import update from 'immutability-helper';

export default function MainUIModes(props: { state, setState, project2dTo3d, project3dTo2d }) {
    return <>
        <PlanningUI state={props.state} setState={props.setState} />
        <TrafficDashboard state={props.state} />
        {props.state.uiMode !== 'planning' &&
            <InspectionUI state={props.state} setState={props.setState} project2dTo3d={props.project2dTo3d} project3dTo2d={props.project3dTo2d} />}
    </>
}

function InspectionUI(props: { state, setState, project2dTo3d, project3dTo2d }) {
    return <>
        <Households.Shapes state={props.state} setState={props.setState} project2dTo3d={props.project2dTo3d} project3dTo2d={props.project3dTo2d} />
        <ToWindowPortal>
            <Households.Windows state={props.state} setState={props.setState} project2dTo3d={props.project2dTo3d} project3dTo2d={props.project3dTo2d} />
        </ToWindowPortal>
    </>
}
