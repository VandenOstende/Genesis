/* SPDX-License-Identifier: AGPL-3.0-only */
import React,{useEffect,useRef,useState} from 'react';
import {ToToolPortal,ToWindowPortal} from '../genesis';
import {Toolbar} from '../toolbar';
import {rendererMetrics,parkingSnapshotForRequest,canRequestParking,isParkingStale,PARKING_TIMEOUT_MS,PARKING_AUTO_INTERVAL_MS} from './trafficMetrics';
import {busSummary} from '../planning_browser/busLines';

// A nonzero request space separate from the renderer's native automatic
// request_id=0. Only this read-only export is used; no debug route creation.
let requestSerial=0x54000000;
const number=v=>v===null||v===undefined?'—':Number(v).toLocaleString('en-US');
function Metric({label,value,detail}){return <div className="cb-traffic-metric"><strong>{number(value)}</strong><span>{label}</span>{detail&&<small>{detail}</small>}</div>;}

function TrafficReadout({state,onClose}){
    const latest=useRef(state);latest.current=state;
    const [feed,setFeed]=useState(()=>rendererMetrics(state.transport.rendering));
    const [parking,setParking]=useState(null);
    const [status,setStatus]=useState({pending:false,allowed:true,stale:true,failed:false,receivedAt:null});
    const controls=useRef(null);
    useEffect(()=>{
        let alive=true,pending=null,lastRequest=-Infinity,receivedAt=null,failed=false;
        const refresh=()=>{
            const now=Date.now();if(!alive||!canRequestParking(now,lastRequest,pending))return;
            const api=window.cbRustBrowser?.debug_request_parking_snapshot;
            lastRequest=now;
            if(typeof api!=='function'){failed=true;return;}
            requestSerial=(requestSerial+1)>>>0;if(requestSerial===0)requestSerial=0x54000000;
            pending={id:requestSerial,at:now};failed=false;
            try{api(pending.id);}catch(_){pending=null;failed=true;}
        };
        const tick=()=>{
            if(!alive)return;
            const now=Date.now();setFeed(rendererMetrics(latest.current.transport.rendering));
            if(pending){
                const response=latest.current.transport.diagnostics.parking;
                if(response?.requestId===pending.id){const snapshot=parkingSnapshotForRequest(response,pending.id);pending=null;
                    if(snapshot){setParking(snapshot);receivedAt=now;failed=false;}else failed=true;
                }else if(now-pending.at>=PARKING_TIMEOUT_MS){pending=null;failed=true;}
            }
            // Single flight; normal gameplay and closed panel make NO extra
            // diagnostic calls. Auto refresh is bounded to one per 5 seconds.
            if(now-lastRequest>=PARKING_AUTO_INTERVAL_MS&&canRequestParking(now,lastRequest,pending))refresh();
            const next={pending:!!pending,allowed:canRequestParking(now,lastRequest,pending),stale:isParkingStale(now,receivedAt),failed,receivedAt};
            setStatus(old=>Object.keys(next).every(k=>old[k]===next[k])?old:next);
        };
        controls.current=()=>{refresh();tick();};tick();
        const interval=setInterval(tick,500);
        return()=>{alive=false;controls.current=null;clearInterval(interval);};
    },[]);
    const buses=busSummary(state.transport.rendering.transit);
    const parkingLabel=status.failed?(status.receivedAt===null?'Parking data unavailable':'Refresh unavailable · last snapshot retained'):status.receivedAt===null?(status.pending?'Requesting native snapshot…':'Waiting for native snapshot'):
        status.stale?'Last snapshot · stale':`Native snapshot · ${new Date(status.receivedAt).toLocaleTimeString('en-GB',{hour:'2-digit',minute:'2-digit',second:'2-digit'})}`;
    return <aside id="traffic-overview" className="window cb-traffic-panel" aria-label="Traffic overview">
        <header className="cb-traffic-header"><div><small>SIMULATION · GLOBAL FEED</small><h2>Traffic overview</h2></div><button type="button" className="close-window" aria-label="Close traffic overview" onClick={onClose}>×</button></header>
        <p className="cb-traffic-note">Current reported citywide activity, not limited to the camera view.</p>
        <section aria-label="Road and active travel"><div className="cb-traffic-grid">
            <Metric label="On-road vehicles" value={feed.motor} detail="Render instances"/>
            <Metric label="Walking" value={feed.walking} detail="Active members"/>
            <Metric label="Cycling" value={feed.cycling} detail="Active members"/>
        </div><p className="cb-traffic-fine">Vehicle render instances may briefly overlap during transfers. This does not measure speed or total trips.</p></section>
        <section aria-label="Buses" className="cb-traffic-section" data-testid="traffic-buses"><h3>Buses</h3>
            {buses.lines===0?<p className="cb-traffic-fine">No bus lines yet. Draw one with Buses in the toolbar.</p>:<div className="cb-traffic-grid"><Metric label="On the road" value={buses.buses} detail={`of ${buses.wanted}, day and night`}/><Metric label="On board" value={buses.riding}/><Metric label="Waiting" value={buses.waiting}/></div>}
            {buses.stopped.map(l=><p className="cb-traffic-fine cb-traffic-stale" key={l.line}>{l.text}</p>)}
        </section>
        <section aria-label="Parking occupancy" className="cb-traffic-section"><div className="cb-traffic-section-heading"><h3>Parking</h3><button type="button" className="cb-traffic-refresh" onClick={()=>controls.current?.()} disabled={!status.allowed||status.pending} title="Read native parking snapshot (at most once every 5 seconds)">Refresh</button></div>
            <div className="cb-traffic-grid"><Metric label="Occupied" value={parking?.occupied}/><Metric label="Reserved" value={parking?.reserved}/><Metric label="Free" value={parking?.free}/></div>
            <div className="cb-traffic-parking-details"><span><b>{number(parking?.sites)}</b> sites</span><span><b>{number(parking?.accessible)}</b> access records</span></div>
            <p className={'cb-traffic-fine'+(status.stale?' cb-traffic-stale':'')}>{parkingLabel}{status.pending&&status.receivedAt!==null?' · refreshing':''}. Auto refresh every 10s while open.</p>
            <p className="cb-traffic-fine">Registered bays, including retained occupancy; free does not guarantee reachable access.</p>
        </section>
        <section aria-label="Signal movements" className="cb-traffic-section"><h3>Traffic signals</h3><div className="cb-traffic-signals"><span><i className="cb-light-green"/> <b>{number(feed.green)}</b> green movements</span><span><i className="cb-light-red"/> <b>{number(feed.red)}</b> red movements</span></div><p className="cb-traffic-fine"><b>{number(feed.approaches)}</b> reported incoming approaches. Movement states are not whole intersections.</p></section>
    </aside>;
}
export function TrafficDashboard({state}){
    const [open,setOpen]=useState(false);
    return <><ToToolPortal><Toolbar id="traffic-toolbar" options={{traffic:{description:'Traffic'}}} value={open?'traffic':false} onChange={()=>setOpen(v=>!v)}/></ToToolPortal>
        {open&&<ToWindowPortal><TrafficReadout state={state} onClose={()=>setOpen(false)}/></ToWindowPortal>}</>;
}

