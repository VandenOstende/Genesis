/* SPDX-License-Identifier: AGPL-3.0-only */
// Does not start the simulation or contact the network. Test actual built
// wasm bridge geometry and serialization, separate from the live-server E2E.
const test=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const dir=path.join(__dirname,'..','cb_browser_ui','target','wasm32-unknown-unknown','release');
const bridge=path.join(dir,'cb_browser_ui.js');
const wasm=path.join(dir,'cb_browser_ui.wasm');
test('real built WASM handles incomplete geometry and exact outline meshes', {skip:!fs.existsSync(bridge)||!fs.existsSync(wasm)}, async()=>{
    const fetchBefore=global.fetch;
    try {
        global.fetch=async url=>{
            assert.equal(url,'cb_browser_ui.wasm','Only read the matching local binary');
            const bytes=fs.readFileSync(wasm);
            return {ok:true,arrayBuffer:async()=>bytes.buffer.slice(bytes.byteOffset,bytes.byteOffset+bytes.byteLength)};
        };
        const a=await require(bridge);
        let road={Road:a.new_road_intent(1,1)},zone={Zone:a.new_zone_intent('Residential')};
        assert.equal(a.bulldozer_area(road),null);
        assert.equal(a.bulldozer_area(zone),null);
        assert.equal(a.bulldozer_area('Bulldozed'),null);
        road=a.with_control_point_added(road,[-50,0],true);
        assert.equal(a.bulldozer_area(road),null);
        road=a.with_control_point_added(road,[50,0],true);
        const roadArea=a.bulldozer_area(road);
        assert(a.point_in_area([0,0],roadArea));
        assert(!a.point_in_area([0,40],roadArea));
        for(const p of [[0,20],[30,20]])zone=a.with_control_point_added(zone,p,true);
        assert.equal(a.bulldozer_area(zone),null);
        for(const p of [[30,50],[0,50]])zone=a.with_control_point_added(zone,p,true);
        const zoneArea=a.bulldozer_area(zone);
        assert(a.point_in_area([15,35],zoneArea));
        assert(!a.point_in_area([15,0],zoneArea));
        const building={Building:{lot:{area:zoneArea,original_area:zoneArea,original_lot_id:42,
            zone_configs:[zone.Zone.config],road_boundaries:[]},building_style:'FamilyHouse'}};
        const buildingArea=a.bulldozer_area(building);
        assert(a.point_in_area([15,35],buildingArea));
        for(const area of [roadArea,zoneArea,buildingArea]){
            const mesh=a.bulldozer_outline(area);
            assert(mesh.vertices instanceof Float32Array);
            assert(mesh.indices instanceof Uint16Array);
            assert(mesh.vertices.length>0&&mesh.indices.length>0);
        }
    } finally {global.fetch=fetchBefore;}
});
