/* SPDX-License-Identifier: AGPL-3.0-only */
(function (root, factory) {
    const api = factory();
    if (typeof module === 'object' && module.exports) module.exports = api;
    else root.CityboundSettingsSchema = api;
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
    'use strict';
    function getSpecs(platform = '') {
        const modifier = /Mac|iPod|iPhone|iPad/.test(platform) ? 'command' : 'ctrl';
        const number = (value, description, min = -10, max = 10, step = 0.1) => ({default:value, description, min, max, step});
        const key = (value, description) => ({default:{key:value}, description});
        const choice = (value, description, choices) => ({default:value, description, choices});
        return {
            rendering: {
                retinaFactor:number(2,'3D render scale (1 = native resolution)',0.5,4,0.1),
                fpsLimit:choice('unlimited','Frame rate limit',{'30':'30 FPS','60':'60 FPS','120':'120 FPS','unlimited':'Unlimited (display refresh)'}),
                vegetationDetail:choice('full','Vegetation density',{'full':'100%','half':'50%','quarter':'25%','off':'Off'}),
                facadeDetails:{default:true,description:'Building facade details'},
                parkedCars:{default:true,description:'Show parked vehicles'},
                fpsOverlay:{default:false,description:'Performance overlay (actual FPS + render size)'}
            },
            camera: {
                scrollingPans:{default:false,description:'Meaning of scrolling',falseDescription:'Zooming',trueDescription:'Panning (For Multitouch Trackpad)'},
                pinchToZoom:{default:true,description:'Pinch-to-zoom',falseDescription:'Off',trueDescription:'On'},
                zoomSensitivity:number(0.3,'Zoom sensitivity'),
                mousePanKey:key('shift','Optional pan modifier (middle-drag always works)'),
                panXSensitivity:number(1,'Pan sensitivity X'),
                panYSensitivity:number(1,'Pan sensitivity Y'),
                keyboardPanKeyForward:key('up','Pan up'),
                keyboardPanKeyBackward:key('down','Pan down'),
                keyboardPanKeyLeft:key('left','Pan left'),
                keyboardPanKeyRight:key('right','Pan right'),
                keyboardPanSpeed:number(0.6,'Pan keys speed'),
                rotateKey:key('alt','Optional rotate modifier (right-drag always works)'),
                rotateXSensitivity:number(1,'Rotate sensitivity X'),
                rotateYSensitivity:number(1,'Rotate sensitivity Y'),
                verticalFov:number(0.3,'Fisheye',0.1,0.9,0.02)
            },
            debug:{toggleDebugWindowKey:key('.','Toggle Debug Window')},
            planning:{
                finishGestureDistance:number(3,'Finish Gesture Double-Click Distance',0.5,10,0.1),
                moveVsClickPointDistance:number(3,'Distance That Determines Move vs. Click',0.5,10,0.1)
            }
        };
    }
    const tokens = new Set([
        ...'abcdefghijklmnopqrstuvwxyz0123456789'.split(''),
        'backspace','tab','enter','shift','ctrl','command','alt','capslock','esc','space','pageup','pagedown','end','home','left','up','right','down','ins','del','meta',
        ...'~!@#$%^&*()_-=[]\\{}|;\':",./<>?`'.split(''),'plus',
        ...Array.from({length:12},(_,i)=>'f'+(i+1))
    ]);
    function validKey(value) {
        if(typeof value !== 'string'||value.length>100) return false;
        if(value==='') return true;
        const parts=value.split('+');
        return parts.length<=5 && parts.every(p=>tokens.has(p)) && new Set(parts).size===parts.length;
    }
    function normalize(value,spec,fallback=spec.default) {
        if(spec.choices) return typeof value==='string'&&Object.prototype.hasOwnProperty.call(spec.choices,value)?value:fallback;
        if(typeof spec.default==='number') return typeof value==='number'&&Number.isFinite(value)&&value>=spec.min&&value<=spec.max?value:fallback;
        if(typeof spec.default==='boolean') return typeof value==='boolean'?value:fallback;
        if(spec.default && typeof spec.default.key==='string') return value && validKey(value.key) ? {key:value.key} : {key:fallback.key};
        if(typeof spec.default==='string') return typeof value==='string'?value:fallback;
        return fallback;
    }
    const own=(object,key)=>object&&typeof object==='object'&&Object.prototype.hasOwnProperty.call(object,key)?object[key]:undefined;
    function settings(input, specs, fallback) {
        const result = {};
        for(const [aspect,group] of Object.entries(specs)) {
            result[aspect]={};
            for(const [name,spec] of Object.entries(group)) {
                const old=normalize(own(own(fallback,aspect),name),spec);
                result[aspect][name]=normalize(own(own(input,aspect),name),spec,old);
            }
        }
        return result;
    }
    function keysDiffer(a,b,specs) {
        return Object.keys(specs).some(aspect=>Object.keys(specs[aspect]).some(name=>specs[aspect][name].default?.key!==undefined&&a?.[aspect]?.[name]?.key!==b?.[aspect]?.[name]?.key));
    }
    function liveSettings(next,current,specs) {
        const result=settings(next,specs,current);
        for(const [aspect,group] of Object.entries(specs)) for(const [name,spec] of Object.entries(group))
            if(spec.default?.key!==undefined) result[aspect][name]=normalize(current?.[aspect]?.[name],spec);
        return result;
    }
    const graphicsPresets={
        performance:{retinaFactor:0.7,fpsLimit:'30',vegetationDetail:'quarter',facadeDetails:false,parkedCars:false},
        balanced:{retinaFactor:1,fpsLimit:'60',vegetationDetail:'half',facadeDetails:true,parkedCars:true},
        high:{retinaFactor:1.5,fpsLimit:'60',vegetationDetail:'full',facadeDetails:true,parkedCars:true},
        ultra:{retinaFactor:2,fpsLimit:'unlimited',vegetationDetail:'full',facadeDetails:true,parkedCars:true}
    };
    function graphicsPreset(rendering){
        return Object.keys(graphicsPresets).find(name=>Object.entries(graphicsPresets[name]).every(([k,v])=>rendering?.[k]===v))||'custom';
    }
    function applyGraphicsPreset(values,name,specs){
        return settings({rendering:{...values.rendering,...graphicsPresets[name]}},specs,values);
    }
    return {getSpecs,validKey,normalize,settings,keysDiffer,liveSettings,graphicsPresets,graphicsPreset,applyGraphicsPreset};
});
