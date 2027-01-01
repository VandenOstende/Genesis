/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const assert=require('node:assert/strict');
function verifyComparison(baseline,low,high){
 // The test observes equal real simulation windows, not wall-clock throughput.
 assert.deepEqual(baseline.network,low.network);assert.deepEqual(low.network,high.network);
 assert.equal(baseline.startTick,low.startTick);assert.equal(low.startTick,high.startTick);assert.equal(baseline.endTick,low.endTick);assert.equal(low.endTick,high.endTick);
 assert.ok([baseline,low,high].every(d=>d.clean&&d.group.unclassified.requested===0));
 assert.equal(baseline.population.residents,0);assert.equal(baseline.population.business,0);
 assert.ok(high.population.residents>low.population.residents&&low.population.residents>0,'Need real occupied local resident contrast');
 assert.ok(high.population.business>low.population.business&&low.population.business>0,'Need real occupied local business contrast');
 for(const c of ['residents','business']){
  assert.equal(baseline.group[c].roadEntriesInWindow,0);
  assert.ok(high.group[c].roadEntriesInWindow>low.group[c].roadEntriesInWindow&&low.group[c].roadEntriesInWindow>0,`${c} real road entries must scale`);
  assert.ok(high.group[c].arrivedInWindow>low.group[c].arrivedInWindow&&low.group[c].arrivedInWindow>0,`${c} genuine completed car trips must scale`);
 }
 return true;
}
module.exports={verifyComparison};
