/* SPDX-License-Identifier: AGPL-3.0-only */
// One private server-side transaction per completed construction action.
// Never infer ownership from the list of existing projects.
const masterEntries=master=>Object.entries(master||{}).map(([id,v])=>[id,v?.[0]?.intent]).filter(([,intent])=>intent&&intent!=='Bulldozed');
export class DirectTransaction {
    constructor(api, makeId, select, changed) {
        Object.assign(this,{api,makeId,select,changed,id:null,phase:'idle',expected:0,target:null,projects:{},status:''});
    }
    message(status) { if (this.status!==status) { this.status=status; this.changed(status); } }
    open() {
        if(this.phase!=='idle'||this.saving) return;
        this.id=this.makeId(); this.expected=0; this.target=null; this.checked=false;
        this.phase='opening'; this.message('Preparing construction tool...');
        this.api.start_new_project(this.id);
    }
    observe(projects,master=this.master||{}) {
        this.master=master;
        this.projects=projects;
        const project=this.id && projects[this.id];
        if(this.phase==='discarding') {
            // If cancellation happened before the start message was reflected
            // in state, wait for that acknowledgement before sending discard.
            // Never use a fresh UUID or an existing draft as a substitute.
            if(project && !this.discardSent) {
                this.discardSent=true;
                this.api.discard_project(this.id);
            } else if(!project && this.discardSent) {
                this.phase='idle'; this.id=null; this.expected=0; this.target=null;
                this.message('Drawing cancelled. No construction applied.');
                this.checkPrepared();
            }
        } else if(this.phase==='opening' && project) {
            this.phase='ready'; this.select(this.id); this.message('Ready to build.');
        } else if(this.phase==='finishing' && project && project.undoable_history.length>=this.expected) {
            const gesture=project.undoable_history.slice().reverse().map(step=>step.gestures[this.target]).find(Boolean);
            if(!gesture || (!this.checked && !this.valid(gesture.intent))) {
                const reason=this.reason; this.phase='ready'; this.abandon(); this.message(reason?'Invalid: '+reason:'Invalid geometry. Drawing not constructed.');
                return;
            }
            // Stop asking for this project's preview before native removes it.
            this.finishStep=project.undoable_history[project.undoable_history.length-1].step_id;
            this.phase='building'; this.select(null); this.message('Applying construction...');
            this.api.implement_project(this.id);
        } else if(this.phase==='building' && !project) {
            const applied=master[this.target]?.[1]===this.finishStep;
            this.id=null; this.phase='idle'; this.expected=0; this.target=null;
            this.message(applied?'Construction applied.':'Construction not accepted by simulation.');
            this.checkPrepared();
        }
    }
    valid(intent,id=this.target) {
        if(intent==='Bulldozed') return true;
        this.reason=null;
        if(intent?.Roundabout) {
            try {const site=this.api.roundabout_visual(id,intent,masterEntries(this.master));this.reason=site?.reason||null;return site?.valid===true;} catch(_){return false;}
        }
        if(intent?.BusLine) {this.reason=this.busLineProblem(intent.BusLine.stops);return !this.reason;}
        if(intent?.Building) {
            try {this.reason=this.api.plot_refused(id,intent,masterEntries(this.master))||null;return !this.reason;} catch(_){return false;}
        }
        const points=intent?.Road?.path?.corners || intent?.ActivePath?.path?.corners || intent?.Zone?.boundary?.corners || intent?.Parking?.corners?.map(position=>({position}));
        const minimum=intent?.Road||intent?.ActivePath?2:3;
        if(!points || points.length<minimum || !points.every(p=>p.position?.every(Number.isFinite))) return false;
        const unique=new Set(points.map(p=>p.position.join(',')));
        if(unique.size<minimum) return false;
        if(intent?.Road&&intent.Road.vertical&&intent.Road.vertical!=='Ground'){
            try {const context=Object.entries(this.master||{}).map(([k,v])=>[k,v?.[0]?.intent]).filter(([,i])=>i?.Road);const result=typeof this.api.vertical_road_validation==='function'&&id&&this.api.vertical_road_validation(intent,context,id);this.gradeError=result?.reason||null;if(result?.valid!==true)return false;} catch(_){return false;}
        }
        if(intent?.Road&&typeof this.api.road_shape_validation==='function'){
            try { if(!this.api.road_shape_validation(intent,points.map(p=>p.position)))return false; } catch(_){return false;}
        }
        if(intent?.Road&&id&&typeof this.api.roundabout_broken_by==='function'&&Object.values(this.master||{}).some(v=>v?.[0]?.intent?.Roundabout)) {
            try {const broken=this.api.roundabout_broken_by(id,intent,masterEntries(this.master));if(broken){this.reason='This road would break a roundabout: '+broken.charAt(0).toLowerCase()+broken.slice(1)+'.';return false;}} catch(_){return false;}
        }
        if((intent?.Road||intent?.ActivePath)&&id&&typeof this.api.plot_blocking==='function'&&Object.values(this.master||{}).some(v=>v?.[0]?.intent?.Building?.building_style?.Plotted!==undefined)) {
            try {const hit=this.api.plot_blocking(id,intent,masterEntries(this.master));if(hit){this.reason='This '+(intent.Road?'road':'path')+' would run through the '+hit.toLowerCase()+'.';this.gradeError=this.reason;return false;}} catch(_){return false;}
        }
        if(intent?.Parking) {
            try {const context=Object.values(this.master||{}).map(v=>v?.[0]?.intent).filter(Boolean);return this.api.parking_visual(intent,context)?.valid===true;} catch(_){return false;}
        }
        if(intent?.Zone) {
            const xy=points.map(p=>p.position);
            const area=Math.abs(xy.reduce((sum,a,i)=>{const b=xy[(i+1)%xy.length];return sum+a[0]*b[1]-b[0]*a[1]},0))/2;
            if(area<1) return false;
        }
        try { return !this.api.bulldozer_area || !!this.api.bulldozer_area(intent); } catch(_) { return false; }
    }
    // Also used while drawing: why these stops cannot form a line yet.
    busLineProblem(stops) {
        const snap=this.api.snap_bus_stop;
        if(!stops||stops.length<2)return 'A bus line needs at least two stops.';
        if(stops.length>24)return 'A bus line can have at most 24 stops.';
        const places=stops.map(s=>s.every(Number.isFinite)&&snap?snap(s):null);
        if(places.some((p,i)=>!p||Math.hypot(p[0][0]-stops[i][0],p[0][1]-stops[i][1])>1.5))return 'A stop is no longer beside a road.';
        // Stops on both sides of one road may face each other.
        if(places.some((p,i)=>{const n=places[(i+1)%places.length];return p[1][0]*n[1][0]+p[1][1]*n[1][1]>0&&Math.hypot(p[0][0]-n[0][0],p[0][1]-n[0][1])<30;}))return 'Stops that follow each other on the same side must be at least 30 m apart.';
        return null;
    }
    ready(projectId) {
        return !this.saving && this.phase==='ready' && this.id===projectId &&
            this.projects[this.id]?.undoable_history.length>=this.expected;
    }
    start(projectId,id,intent) {
        if(!this.ready(projectId)||this.target)return false;
        this.api.start_new_gesture(projectId,id,intent);
        this.expected++; this.target=id; return true;
    }
    set(projectId,id,intent,commit,finish=false) {
        if(!this.ready(projectId)||(this.target&&this.target!==id))return false;
        if(commit && finish && !this.valid(intent,id)){this.message(this.reason?'Invalid: '+this.reason:'Invalid geometry. Change the shape and try again.');return false;}
        this.api.set_intent(projectId,id,intent,commit);
        if(commit){this.expected++;this.target=id;}
        if(finish)this.finish(projectId,id);
        return true;
    }
    // Several gestures that the simulation already checked together.
    apply(projectId,changes) {
        if(!this.ready(projectId)||this.target||!changes.length)return false;
        for(const [id,intent] of changes) {
            if(this.master?.[id])this.api.set_intent(projectId,id,intent,true);
            else this.api.start_new_gesture(projectId,id,intent);
        }
        this.expected+=changes.length; this.target=changes[changes.length-1][0]; this.checked=true;
        this.phase='finishing'; this.message('Finishing construction...');
        this.observe(this.projects); return true;
    }
    finish(projectId,id) {
        if(this.saving || this.phase!=='ready' || this.id!==projectId || !id || this.target!==id || this.expected<1)return false;
        const project=this.projects[this.id];
        if(project?.undoable_history.length>=this.expected) {
            const gesture=project.undoable_history.slice().reverse().map(step=>step.gestures[id]).find(Boolean);
            if(!gesture || !this.valid(gesture.intent)){if(gesture?.intent?.Road?.vertical&&gesture.intent.Road.vertical!=='Ground'){this.message(this.gradeError?'Invalid structure: '+this.gradeError:'Invalid structure. Draw at least 250 m, with gentle bends and free ramps.');}else if(this.reason)this.message('Invalid: '+this.reason);else this.message('Draw at least two road/path points or three non-collinear area points. Parking must fit bays and touch road frontage without overlap.');return false;}
        }
        this.phase='finishing'; this.message('Finishing construction...');
        // A final click can arrive just after the preceding point update. Wait
        // for its acknowledgement, never implement only the earlier geometry.
        this.observe(this.projects); return true;
    }
    prepareSave() {
        this.saving=true;
        return new Promise((resolve,reject)=>{
            this.saveWaiter=resolve;
            if(this.phase==='idle')this.checkPrepared();
            else if(this.phase!=='building'&&this.phase!=='finishing'&&this.phase!=='discarding'&&!this.abandon()){
                this.saveWaiter=null; reject(Error('Cannot discard unfinished construction.'));
            }
        });
    }
    checkPrepared() {
        if(this.saving&&this.phase==='idle'&&this.saveWaiter){
            const done=this.saveWaiter;this.saveWaiter=null;done();
        }
    }
    resumeAfterSave() {this.saving=false;this.saveWaiter=null;}
    abandon() {
        if(this.phase==='finishing'||this.phase==='building')return false;
        if(this.phase==='discarding'||!this.id)return true;
        if(typeof this.api.discard_project!=='function') {
            this.message('Cancellation unavailable: browser and server versions do not match.');
            return false;
        }
        this.phase='discarding'; this.discardSent=false; this.select(null);
        this.message('Discarding unfinished drawing...');
        this.observe(this.projects);
        return true;
    }
}
