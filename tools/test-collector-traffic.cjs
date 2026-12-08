/* Opt-in service validation. Run from an ordinary token after the isolated
 * installer has registered its own collector. Only loopback fixture traffic is
 * generated; raw probe output remains in the caller's ignored build directory. */
'use strict';
const assert=require('node:assert/strict'),fs=require('node:fs'),path=require('node:path'),net=require('node:net'),cp=require('node:child_process');
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
function collect(child){return new Promise((resolve,reject)=>{let out='',err='';child.stdout.on('data',x=>out+=x);child.stderr.on('data',x=>err+=x);child.once('error',reject);child.once('close',code=>resolve({code,out,err}));});}
async function main(){
 const [probe,output]=process.argv.slice(2);assert(probe&&output,'probe and private evidence directory required');
 fs.mkdirSync(output,{recursive:true});const sockets=new Set(),servers=[];
 try{
  for(const host of ['127.0.0.1','::1']){
   const server=net.createServer(socket=>{sockets.add(socket);socket.on('error',()=>{});socket.once('close',()=>sockets.delete(socket));let received=0,replied=false;socket.on('data',data=>{received+=data.length;if(!replied&&received>=131072){replied=true;socket.write(Buffer.alloc(262144,93));}});});
   await new Promise((resolve,reject)=>{server.once('error',reject);server.listen({host,port:0,ipv6Only:host==='::1'},resolve);});servers.push(server);
  }
  const ports=servers.map(s=>s.address().port);
  const native=collect(cp.spawn(probe,['--etw','--seconds','16'],{windowsHide:true}));
  await sleep(2000);
  const script=`const net=require('node:net');let done=0;for(const [host,port]of [['127.0.0.1',Number(process.argv[1])],['::1',Number(process.argv[2])]]){const socket=net.connect(port,host,()=>socket.write(Buffer.alloc(131072,47)));let count=0;socket.on('error',()=>process.exit(2));socket.on('data',data=>{count+=data.length;if(count===262144){socket.setTimeout(0);setTimeout(()=>{socket.end();if(++done===2)process.exit(0);},16000);}});socket.setTimeout(10000,()=>process.exit(3));}`;
  const nodeClients=[0,1].map(()=>collect(cp.spawn(process.execPath,['-e',script,...ports.map(String)],{windowsHide:true})));
  const ps=`$ErrorActionPreference='Stop';$ProgressPreference='SilentlyContinue'; foreach($item in @(@('127.0.0.1',${ports[0]}),@('::1',${ports[1]}))){$c=[Net.Sockets.TcpClient]::new(([Net.IPAddress]::Parse([string]$item[0])).AddressFamily);$c.Connect([string]$item[0],[int]$item[1]);$s=$c.GetStream();$s.ReadTimeout=10000;$b=New-Object byte[] 131072;$s.Write($b,0,$b.Length);$read=0;while($read -lt 262144){$n=$s.Read($b,0,[Math]::Min($b.Length,262144-$read));if($n -le 0){throw 'fixture ended early'};$read+=$n};$c.Dispose()};Start-Sleep -Seconds 17`;
  const powerShell=collect(cp.spawn(path.join(process.env.SystemRoot,'System32/WindowsPowerShell/v1.0/powershell.exe'),['-NoProfile','-NonInteractive','-OutputFormat','Text','-EncodedCommand',Buffer.from(ps,'utf16le').toString('base64')],{windowsHide:true}));
  const fixtures=await Promise.all([...nodeClients,powerShell]);
  const result=await native;fs.writeFileSync(path.join(output,'process-probe.json'),result.out);fs.writeFileSync(path.join(output,'process-probe.stderr.txt'),result.err);
  for(const fixture of fixtures)assert.equal(fixture.code,0,fixture.err);
  assert.equal(result.code,0,'ordinary-user ETW capture failed');
  const data=JSON.parse(result.out);assert.equal(data.collector,'service');assert.equal(data.scope,'current_user_session');assert.equal(data.start_status,0);assert.equal(data.enable_status,0);
  const rows=data.rows;for(const app of ['node.exe','powershell.exe'])for(const family of [4,6]){
   const matches=rows.filter(row=>String(row.path).toLowerCase().endsWith('\\'+app)&&row.family===family);
   assert(matches.reduce((n,row)=>n+Number(row.upload),0)>0,app+' '+family+' upload');
   assert(matches.reduce((n,row)=>n+Number(row.download),0)>0,app+' '+family+' download');
  }
  const report={success:true,collector:'service',scope:'current_user_session',twoExecutables:true,twoNodeClients:true,ipv4:true,ipv6:true,referenceValidated:false,generatedTraffic:'loopback-only'};
  fs.writeFileSync(path.join(output,'traffic-result.json'),JSON.stringify(report,null,2));console.log(JSON.stringify(report));
 }finally{for(const socket of sockets)socket.destroy();for(const server of servers)await new Promise(r=>server.close(r));}
}
main().catch(error=>{console.error(error.message);process.exitCode=1;});
