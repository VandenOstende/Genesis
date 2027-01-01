const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict'),{spawn}=require('node:child_process');
const root=path.resolve(__dirname,'..'),{parseTrace}=require('./traffic-demand-trace.js'),{verifyComparison}=require('./traffic-demand-compare.js');
const configs=[['baseline','127.0.0.20',1265],['low','127.0.0.21',1266],['high','127.0.0.22',1267]];
const jobs=configs.map(([mode,host,port])=>new Promise((resolve,reject)=>{
 let output=''; const log=fs.createWriteStream(path.join(root,`demand-${mode}-e2e-v2.log`));
 const child=spawn(process.execPath,[path.join(__dirname,'traffic-demand-e2e.js'),mode],{cwd:root,windowsHide:true,env:{...process.env,CITYBOUND_DEMAND_TEST_HOST:host,CITYBOUND_DEMAND_TEST_PORT:String(port)}});
 for(const source of [child.stdout,child.stderr])source.on('data',d=>{output+=d;log.write(d);process.stdout.write(mode+': '+d);});
 child.once('error',reject);child.once('exit',code=>{log.end();resolve([mode,code,output]);});
}));
Promise.all(jobs).then(r=>{console.log('DEMAND SCENARIOS',JSON.stringify(r.map(([m,c])=>[m,c])));if(r.some(([,code])=>code!==0)){process.exitCode=1;return;}const reports=r.map(([mode,code,output])=>{const folder=output.match(/DEMAND SCENARIO PASS \w+ (.+)\r?\n/)?.[1].trim();assert.ok(folder);const trace=fs.readFileSync(path.join(folder,'server.log'),'utf8'), old=JSON.parse(fs.readFileSync(path.join(folder,'demand-report.json'),'utf8'));return {...old,...parseTrace(trace,old.startTick,old.endTick),clean:trace.includes('City closed cleanly.')};});verifyComparison(...reports);fs.writeFileSync(path.join(root,'target','traffic-demand-comparison.json'),JSON.stringify(reports,null,2));console.log('NATIVE OCCUPANCY AND TRAFFIC SCALING PASS');}).catch(e=>{console.error(e);process.exitCode=1;});




