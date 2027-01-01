/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const PATH_TYPES=Object.freeze([{id:'Foot',label:'Footpath',width:'1.8 m',color:'#b8a78a'},{id:'Cycle',label:'Cycle path',width:'2.6 m',color:'#a74c3e'},{id:'Shared',label:'Shared path',width:'3.5 m',color:'#55849a'}]);
function activePaths(master,project){const paths=new Map();for(const [id,v] of Object.entries(master?.gestures||{})){const i=v?.[0]?.intent;if(i?.ActivePath)paths.set(id,i.ActivePath);}for(const step of project?[...(project.undoable_history||[]),project.ongoing]:[]){for(const [id,g] of Object.entries(step?.gestures||{})){if(g?.intent?.ActivePath)paths.set(id,g.intent.ActivePath);else paths.delete(id);}}return [...paths];}
function activePathIntent(api,kind){return PATH_TYPES.some(p=>p.id===kind)&&typeof api?.new_active_path_intent==='function'?{ActivePath:api.new_active_path_intent(kind)}:null;}
function snapActivePoint(api,master,intent,point,excluded=null){if(!intent?.ActivePath||typeof api?.snap_active_path!=='function')return point;try{const p=api.snap_active_path(activePaths(master),intent.ActivePath.kind,[point[0],point[1]],excluded);return Array.isArray(p)&&p.every(Number.isFinite)?[p[0],p[1],point[2]||0]:point;}catch{return point;}}
module.exports={PATH_TYPES,activePaths,activePathIntent,snapActivePoint};
