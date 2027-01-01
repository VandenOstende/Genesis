/* SPDX-License-Identifier: AGPL-3.0-only */
'use strict';
const {test}=require('node:test'),assert=require('node:assert/strict'),{parseTrace}=require('./traffic-demand-trace.js');
test('distinguishes real occupied members, businesses and external portals; counts only actual accepted cars and observed arrivals',()=>{
 const trace=[
 'DEMAND|household|f1|3|h1','DEMAND|occupy|f1|h1|FamilyHouse','DEMAND|household|f2|3|h2','DEMAND|occupy|f2|h2|FamilyHouse','DEMAND|vacate|f2',
 'DEMAND|household|b1|1|s1','DEMAND|occupy|b1|s1|GroceryShop','DEMAND|household|n1|1|p1','DEMAND|occupy|n1|p1|NeighboringTownConnection','DEMAND|household|nf|3|p1','DEMAND|occupy|nf|p1|NeighboringTownConnection',
 'DEMAND|request|11000|t1|f1|economy::Family|0|Money|h1|s1','DEMAND|car|11003|t1|l1','DEMAND|finish|t1|Success(Instant(11500))',
 'DEMAND|request|12000|t2|f1|economy::Family|1|Wakefulness|h1|f1','DEMAND|finish|t2|Success(Instant(12000))',
 'DEMAND|request|13000|t3|b1|economy::GroceryShop|0|Produce|s1|p1','DEMAND|car|13001|t3|l1','DEMAND|finish|t3|Success(Instant(22000))',
 'DEMAND|request|14000|t4|n1|economy::NeighboringTownTrade|0|Grain|p1|s1','DEMAND|finish|t4|NoRoute','DEMAND|request|14500|tnf|nf|economy::Family|0|Money|p1|s1','DEMAND|car|14501|tnf|l1','DEMAND|finish|tnf|Success(Instant(14700))',
 'DEMAND|request|10000|t5|f1|economy::Family|2|Groceries|h1|s1','DEMAND|car|10001|t5|l1','DEMAND|finish|t5|Success(Instant(10200))',
 'DEMAND|request|21500|t6|f1|economy::Family|2|Groceries|h1|s1','DEMAND|car|21501|t6|l1'
 ].join('\n');
 const d=parseTrace(trace,10800,21600);assert.deepEqual(d.population,{residents:3,residentialHouseholds:1,business:1,external:2,externalMembers:4});
 assert.equal(d.group.residents.requested,3);assert.equal(d.group.residents.enteredRoad,2);assert.equal(d.group.residents.arrivedByRoad,1);assert.equal(d.group.residents.arrivedInWindow,1);assert.equal(d.group.residents.arrivedWithoutCar,1);assert.equal(d.group.residents.unfinished,1);assert.equal(d.group.business.enteredRoad,1);assert.equal(d.group.business.arrivedInWindow,0);assert.equal(d.group.external.failed,1);assert.equal(d.group.external.arrivedByRoad,1);assert.equal(d.group.external.requested,2);assert.equal(d.group.residents.goals.Money.arrivedByRoad,1);
});
