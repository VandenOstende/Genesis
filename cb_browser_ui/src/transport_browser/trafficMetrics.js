/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const PARKING_INTERVAL_MS=5000;
const PARKING_AUTO_INTERVAL_MS=10000;
const PARKING_TIMEOUT_MS=12000;
const PARKING_STALE_MS=15000;
function motorInstances(buffer){
    // Native flatten_instances publishes position(3), direction(2), colour(3).
    // Initial UI state is a plain empty array, not a received native buffer.
    return ArrayBuffer.isView(buffer)&&Number.isSafeInteger(buffer.length)&&buffer.length%8===0?buffer.length/8:null;
}
function rendererMetrics(rendering){
    const motor=motorInstances(rendering?.carInstances);
    // The global renderer counts represent reported actors/instances, not a
    // viewport cull, population, cumulative trips or speed measurements.
    if(motor===null)return{motor:null,walking:null,cycling:null,approaches:null,green:null,red:null};
    const active=new Map();
    for(const a of rendering.activeMobility||[])if(typeof a?.trip==='string'&&(a.mode==='Walk'||a.mode==='Bicycle'))active.set(a.trip,a.mode);
    const signals=new Map();
    for(const [id,s] of rendering.signalStates||[])if(typeof id==='string'&&typeof s?.green==='boolean')signals.set(id,s.green);
    const approaches=new Set((rendering.signalApproaches||[]).filter(pair=>Array.isArray(pair)&&typeof pair[0]==='string').map(pair=>pair[0]));
    const modes=[...active.values()],phases=[...signals.values()];
    return{motor,walking:modes.filter(m=>m==='Walk').length,cycling:modes.filter(m=>m==='Bicycle').length,
        approaches:approaches.size,green:phases.filter(g=>g).length,red:phases.filter(g=>!g).length};
}
function parkingSnapshotForRequest(response,id){
    if(response?.requestId!==id||!Number.isInteger(id)||id<=0)return null;
    const s=response.snapshot;if(!s)return null;
    for(const k of ['sites','accessible','free','reserved','occupied'])if(!Number.isSafeInteger(s[k])||s[k]<0)return null;
    return{sites:s.sites,accessible:s.accessible,free:s.free,reserved:s.reserved,occupied:s.occupied};
}
function canRequestParking(now,lastRequest,pending){return !pending&&now-lastRequest>=PARKING_INTERVAL_MS;}
function isParkingStale(now,receivedAt){return receivedAt===null||now-receivedAt>=PARKING_STALE_MS;}
module.exports={rendererMetrics,motorInstances,parkingSnapshotForRequest,canRequestParking,isParkingStale,PARKING_INTERVAL_MS,PARKING_AUTO_INTERVAL_MS,PARKING_TIMEOUT_MS,PARKING_STALE_MS};

