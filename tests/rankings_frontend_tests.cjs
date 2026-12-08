'use strict';
const fs=require('fs'),vm=require('vm'),assert=require('node:assert/strict');
const context=vm.createContext({});vm.runInContext(fs.readFileSync(__dirname+'/../web/desktop/rankings.js','utf8'),context);
const select=(rows,opts={})=>context.rankingSelection({rows},{sort:'total',search:'',limit:10,visible:100,...opts});
// Explicit fixtures only; the product contains no synthetic statistics.
const fixture=[{key:'a',name:'App A',upload:30,download:70,total:100},{key:'b',name:'App B',upload:80,download:10,total:90},{key:'unknown',name:'',upload:10,download:0,total:10}];
let n=0;function check(x){assert.ok(x);n++;}
check(select(fixture).rows[0].key==='a');check(select(fixture,{sort:'upload'}).rows[0].key==='b');check(select(fixture,{sort:'download'}).rows[0].key==='a');check(select(fixture,{search:'APP b'}).rows.length===1);check(select(fixture,{search:'APP b'}).denominator===200);check(select(fixture,{limit:1}).rows.length===1);check(select(fixture,{limit:0,visible:2}).rows.length===2);check(select(fixture,{sort:'name'}).rows[0].key==='a');check(select([]).denominator===0);check(select(fixture,{limit:0,visible:1,offset:1}).rows[0].key==='b');check(fixture[0].key==='a');
const product=fs.readFileSync(__dirname+'/../web/desktop/product.js','utf8');check(product.includes('await refreshTrafficRankings()'));check(product.includes('rankingView.root?.contains(document.activeElement)'));check(fs.readFileSync(__dirname+'/../web/desktop/protocol-view.js','utf8').includes('renderTrafficRankings(c)'));const source=fs.readFileSync(__dirname+'/../web/desktop/rankings.js','utf8');check(!source.includes('innerHTML'));check(!source.includes('Math.random'));check(source.includes("confirm(rankLabel('clear_confirm'))"));check(source.includes("type:'password'"));
console.log(n+' ranking filter, privacy and refresh checks passed');

(async()=>{
 const requests=[],status={textContent:''};let draws=0;
 const ctx=vm.createContext({page:'network',viewGeneration:0,range:{from:1,to:2},state:{config:{}},document:{hidden:false},nativeVisible:true,tr:key=>key,
  rpc:(type,params)=>new Promise((resolve,reject)=>requests.push({type,params,resolve,reject}))});
 vm.runInContext(source,ctx);ctx.drawRankingRows=()=>{draws++;};const view=vm.runInContext('rankingView',ctx);view.root={querySelector:()=>status};
 const old=ctx.refreshTrafficRankings();ctx.range={from:10,to:20};ctx.viewGeneration++;
 const fresh=ctx.refreshTrafficRankings();requests[1].resolve({token:'new'});await fresh;requests[0].resolve({token:'old'});await old;
 assert.equal(view.result.token,'new');assert.equal(draws,1,'old ranges never overwrite current software traffic');
 const away=ctx.refreshTrafficRankings();ctx.page='keyboard';requests[2].reject(Error('old page failure'));await away;assert.equal(status.textContent,'','old page errors stay hidden');
 ctx.page='network';const changed=ctx.refreshTrafficRankings();view.source='mihomo';requests[3].resolve({token:'wrong source'});await changed;assert.equal(view.result.token,'new','source switches reject delayed observations');
 ctx.document.hidden=true;await ctx.refreshTrafficRankings();assert.equal(requests.length,4,'hidden pages stop traffic queries');
 ctx.document.hidden=false;const failed=ctx.refreshTrafficRankings();requests[4].reject(Error('current failure'));await failed;assert.equal(status.textContent,'ranking.query_error');
 console.log('Application traffic range, navigation, source, visibility and error races passed');
})().catch(error=>{console.error(error);process.exitCode=1;});
