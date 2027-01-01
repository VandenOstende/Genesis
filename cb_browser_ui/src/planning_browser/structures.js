/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
// The newest version of the bridge or tunnel that a project is changing.
function structureDraft(project){
    if(!project)return null;
    const steps=[...(project.undoable_history||[]),project.ongoing].filter(Boolean);
    for(const step of steps.reverse()){
        for(const [id,gesture] of Object.entries(step.gestures||{})){
            const road=gesture?.intent?.Road;
            if(!road)continue;
            return road.vertical&&road.vertical!=='Ground'&&road.path?.corners?.length>=2?{id,intent:gesture.intent}:null;
        }
    }
    return null;
}
module.exports={structureDraft};
