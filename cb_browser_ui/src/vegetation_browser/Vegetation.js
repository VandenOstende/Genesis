import { RenderLayer } from "../browser_utils/Utils";
import colors from '../colors';
import renderOrder from '../renderOrder';
import {thinInstances} from '../graphicsPerformance';

export const initialState = {
    trunkInstances: [],
    smallCanopyInstances: [],
    mediumCanopyInstances: [],
    largeCanopyInstances: []
}

import React from 'react';

export function Layers(props) {
    let { state } = props;

    const density=state.settings.rendering.vegetationDetail;
    const trunk=React.useMemo(()=>thinInstances(state.vegetation.trunkInstances,density),[state.vegetation.trunkInstances,density]);
    const small=React.useMemo(()=>thinInstances(state.vegetation.smallCanopyInstances,density),[state.vegetation.smallCanopyInstances,density]);
    const medium=React.useMemo(()=>thinInstances(state.vegetation.mediumCanopyInstances,density),[state.vegetation.mediumCanopyInstances,density]);
    const large=React.useMemo(()=>thinInstances(state.vegetation.largeCanopyInstances,density),[state.vegetation.largeCanopyInstances,density]);
    return <RenderLayer
        key="vegetation"
        decal={false}
        renderOrder={renderOrder.vegetation}
        batches={[{
            mesh: state.vegetation.trunkMesh,
            instances: trunk
        }, {
            mesh: state.vegetation.smallCanopyMesh,
            instances: small
        },{
            mesh: state.vegetation.mediumCanopyMesh,
            instances: medium
        },{
            mesh: state.vegetation.largeCanopyMesh,
            instances: large
        }]} />;
}