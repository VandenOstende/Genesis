/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const test=require('node:test'),assert=require('node:assert/strict');
const {rendererMetrics,motorInstances,parkingSnapshotForRequest,canRequestParking,isParkingStale,PARKING_INTERVAL_MS,PARKING_AUTO_INTERVAL_MS}=require('../cb_browser_ui/src/transport_browser/trafficMetrics');
test('native eight-float instance count does not invent cars from ordinary empty arrays or malformed buffers',()=>{
    assert.equal(motorInstances([]),null);assert.equal(motorInstances(new Float32Array(0)),0);assert.equal(motorInstances(new Float32Array(24)),3);assert.equal(motorInstances(new Float32Array(7)),null);
});
test('the global feed counts actual active members and individual signal movements only',()=>{
    assert.deepEqual(rendererMetrics({carInstances:new Float32Array(24),activeMobility:[{trip:'A',mode:'Walk'},{trip:'B',mode:'Bicycle'},{trip:'B',mode:'Bicycle'},{trip:'C',mode:'Walk'}],signalStates:[['S1',{green:true}],['S2',{green:false}],['S3',{green:false}]],signalApproaches:[['L1',{}],['L2',{}],['L2',{}]]}),{motor:3,walking:2,cycling:1,approaches:2,green:1,red:2});
});
test('unreceived renderer data stays unknown rather than zero',()=>{assert.deepEqual(rendererMetrics({carInstances:[]}),{motor:null,walking:null,cycling:null,approaches:null,green:null,red:null});});
test('zero native snapshot is legitimate while stale or malformed parking replies are unavailable',()=>{const zero={sites:0,accessible:0,free:0,reserved:0,occupied:0};assert.deepEqual(parkingSnapshotForRequest({requestId:11,snapshot:zero},11),zero);assert.equal(parkingSnapshotForRequest({requestId:10,snapshot:zero},11),null);assert.equal(parkingSnapshotForRequest({requestId:0,snapshot:zero},0),null);assert.equal(parkingSnapshotForRequest({requestId:11,snapshot:{...zero,occupied:-1}},11),null);assert.equal(parkingSnapshotForRequest({requestId:11,snapshot:{...zero,free:undefined}},11),null);});
test('parking records remain native quantities including accessible records and retained slots',()=>{let snapshot={sites:1,accessible:2,free:4,reserved:1,occupied:2,parked:[{}]};assert.deepEqual(parkingSnapshotForRequest({requestId:5,snapshot},5),{sites:1,accessible:2,free:4,reserved:1,occupied:2});});
test('bounded manual refresh and single-flight guard',()=>{assert.equal(canRequestParking(1000,-Infinity,null),true);assert.equal(canRequestParking(1000,0,null),false);assert.equal(canRequestParking(PARKING_INTERVAL_MS,0,null),true);assert.equal(canRequestParking(PARKING_AUTO_INTERVAL_MS,0,{id:5}),false);assert.ok(PARKING_AUTO_INTERVAL_MS>PARKING_INTERVAL_MS);assert.equal(isParkingStale(15000,0),true);assert.equal(isParkingStale(14999,0),false);assert.equal(isParkingStale(0,null),true);});
