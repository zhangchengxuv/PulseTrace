const fs=require('fs'),vm=require('vm'),assert=require('assert/strict');
class Node{
 constructor(tag,attrs={},children=[]){this.tag=tag;Object.assign(this,attrs);this.dataset={field:attrs['data-field']};this.style={};this.children=children.flat().filter(v=>v!=null);this.classList={add(){}};this.value=attrs.value??'';}
 append(...items){this.children.push(...items);}
 replaceChildren(...items){this.children=items;}
 checkValidity(){return true;}
 get textContent(){return this.children.map(v=>typeof v==='object'?v.textContent:v).join('');}
 set textContent(v){this.children=[v];}
 all(){return [this,...this.children.filter(v=>v instanceof Node).flatMap(v=>v.all())];}
}
let calls=[],rejectConfig=false,rejectPicker=false,rejectMapping=false;
const fixture={origin:'https://campus.example',portal_url:'https://campus.example/usage',rule:null};
const context=vm.createContext({structuredClone,console,state:{config:{campus_enabled:true,campus_portal_url:fixture.portal_url}},PulseI18n:{locale:'en-US'},page:'settings',tr:k=>k,bytes:String,
 el:(tag,attrs,...children)=>new Node(tag,attrs,children),help:(label,...children)=>new Node('details',{class:'help-details'},[new Node('summary',{},[label]),...children]),document:{querySelector:selector=>host.all().find(n=>n.class===selector.slice(1)),querySelectorAll:selector=>host.all().filter(n=>n.class===selector.slice(1))},
 rpc:async(type,params)=>{calls.push({type,params});if(type==='set_config'&&rejectConfig)throw Error('controlled save failure');if(type==='set_config')Object.assign(context.state.config,params);if(type==='campus_pick_field'&&rejectPicker)throw Error('controlled picker failure');if(type==='save_campus_mapping'&&rejectMapping)throw Error('controlled mapping failure');if(type==='save_campus_mapping')fixture.rule={fields:structuredClone(params.fields)};if(type==='get_campus_status')return structuredClone(fixture);if(type==='get_status')return structuredClone(context.state);return {};}});
vm.runInContext(fs.readFileSync('web/desktop/campus-view.js','utf8'),context);
vm.runInContext(`campusData=${JSON.stringify(fixture)};campusCandidates={balance:[{value:10,raw:'¥10',selector:'#balance',kind:'currency',unit:'CNY',confidence:.95}]};`,context);
const host=new Node('div');context.host=host;vm.runInContext('renderCampusSettings(host)',context);
const label=key=>host.all().find(n=>n.tag==='label'&&n.children[0]?.textContent===key);
const button=key=>host.all().find(n=>n.tag==='button'&&n.textContent===key);
const tick=()=>new Promise(resolve=>setImmediate(resolve));
(async()=>{
 assert.deepEqual(host.all().filter(n=>n.class==='campus-candidate-row').map(n=>n.children[0].textContent),['campus.field.balance','campus.field.used_bytes'],'only primary page fields shown by default');
 assert.deepEqual(host.children.filter(n=>n.tag==='section').map(n=>n.children[0].textContent),['campus.web_data','campus.manual_config','campus.auto_calculate']);
 assert.equal(host.all().find(n=>n.tag==='details'&&n.children[0].textContent==='campus.advanced').open,undefined,'advanced recognition starts collapsed');
 const extension=host.all().find(n=>n['aria-label']==='campus.extend_field');
 const freeThreshold=label('campus.alert_free_gb').all().find(n=>n.tag==='input');
 const freeAlert=host.all().find(n=>n.tag==='label'&&n.textContent==='campus.alert_enable_free').all().find(n=>n.type==='checkbox');
 assert.equal(freeAlert.checked,false);assert.equal(freeThreshold.value,5);
 freeAlert.checked=true;freeThreshold.value='3.5';await button('campus.alert_save').onclick();
 assert.equal(calls.find(c=>c.type==='set_config').params.campus_alerts.free_gb,3.5);calls=[];
 extension.value='used_free_bytes';extension.onchange();
 const quota=label('campus.field.free_quota_bytes').all().find(n=>n.tag==='input');quota.value='10';quota.onchange();await tick();await tick();
 let saved=calls.find(c=>c.type==='save_campus_mapping').params.fields;
 assert.equal(saved.free_quota_bytes.value,10);assert.equal(saved.balance,undefined,'billing edits never confirm unreviewed page candidates');
 calls=[];await button('campus.confirm_results').onclick();
 saved=calls.find(c=>c.type==='save_campus_mapping').params.fields;assert.equal(saved.balance.selector,'#balance','explicit confirmation saves prefilled page fields');
 assert.ok(calls.some(c=>c.type==='campus_rescan'),'confirmation reads the saved rule immediately');
 calls=[];rejectConfig=true;await button('campus.open').onclick();
 assert.equal(calls.some(c=>c.type==='open_campus_portal'),false,'failed configuration must abort portal opening');
 assert.ok(host.all().some(n=>n.textContent==='controlled save failure'),'save failure remains visible');
 const row=host.all().find(n=>n.class==='campus-candidate-row'&&n.children[0]?.textContent==='campus.field.used_free_bytes');
 const pick=row.all().find(n=>n.tag==='button'),status=row.all().find(n=>n.class==='campus-pick-feedback');
 calls=[];await pick.onclick();assert.equal(calls.some(c=>c.type==='campus_pick_field'),false,'picker must not race a failed portal configuration save');
 rejectConfig=false;await label('campus.url').all().find(n=>n.tag==='input').onchange();
 calls=[];await pick.onclick();assert.equal(calls[0].type,'campus_pick_field');assert.equal(calls[0].params.field,'used_free_bytes');
 assert.equal(status.textContent,'campus.pick_opening','opening feedback is next to the clicked button');
 vm.runInContext(`PulseCampus.ingest({type:'campus_picker_ready',field:'used_free_bytes'});`,context);
 assert.equal(status.textContent,'campus.pick_hint','only a native ready event announces selection readiness');
 rejectPicker=true;await pick.onclick();assert.equal(status.textContent,'controlled picker failure','picker failures remain visible beside the button');assert.equal(pick.disabled,false);
 rejectPicker=false;for(const field of ['free_quota_bytes','free_remaining_bytes','spendable_balance','paid_used_bytes','remaining_bytes','quota_bytes','fee','billing_cycle']){extension.value=field;extension.onchange();}const clicked=[];
 for(const candidateRow of host.all().filter(n=>n.class==='campus-candidate-row')){
  calls=[];await candidateRow.all().find(n=>n.tag==='button').onclick();
  assert.equal(calls[0]?.type,'campus_pick_field');clicked.push(calls[0].params.field);
 }
 assert.deepEqual(clicked,['balance','free_quota_bytes','free_remaining_bytes','used_free_bytes','spendable_balance','paid_used_bytes','used_bytes','remaining_bytes','quota_bytes','fee','billing_cycle'],'every field button routes its own field');
 vm.runInContext(`state.config={campus_enabled:true,campus_portal_url:'https://campus.example/usage',campus_unit_price:.6,campus_price_unit:'GiB',campus_price_basis:'legacy_bytes',campus_traffic_radix:1024};campusFieldState={};`,context);
 host.replaceChildren();vm.runInContext('renderCampusSettings(host)',context);
 const radix=label('campus.radix').all().find(n=>n.tag==='select'),price=label('campus.price').all().find(n=>n.tag==='input');
 assert.equal(price.value,.6);calls=[];radix.value='1000';await radix.onchange();
 let config=calls.find(c=>c.type==='set_config').params;assert.equal(config.campus_traffic_radix,1000);assert.equal(config.campus_unit_price,undefined,'radix changes preserve the old price amount and economic unit');
 assert.ok(Math.abs(price.value-.6*1e9/1024**3)<1e-12,'display equivalent yuan per school GB without modifying old price');
 calls=[];price.value='.8';await price.onchange();config=calls.find(c=>c.type==='set_config').params;
 assert.equal(config.campus_unit_price,.8);assert.equal(config.campus_price_unit,'GB');assert.equal(config.campus_price_basis,'school');
 const checkbox=key=>host.all().find(n=>n.tag==='label'&&n.textContent.includes(key)).all().find(n=>n.type==='checkbox');
 calls=[];const linear=checkbox('campus.linear_tariff');linear.checked=true;await linear.onchange();assert.equal(calls.find(c=>c.type==='set_config').params.campus_linear_tariff,true);
 const freeFirst=checkbox('campus.free_first');calls=[];freeFirst.checked=true;freeFirst.onchange();await tick();assert.equal(freeFirst.checked,false);assert.equal(calls.some(c=>c.type==='save_campus_mapping'),false,'billing scope cannot be confirmed without a cycle');
 const billingMonth=new Date().getFullYear()+'-'+String(new Date().getMonth()+1).padStart(2,'0');
 vm.runInContext(`campusData.latest={observed_ms:Date.now(),cycle_text:${JSON.stringify(billingMonth)}};campusFieldState.billing_cycle={mode:'manual',kind:'text',value:${JSON.stringify(billingMonth)}};`,context);
 calls=[];freeFirst.checked=true;freeFirst.onchange();await tick();await tick();
 saved=calls.find(c=>c.type==='save_campus_mapping').params.fields;assert.equal(saved.used_free_bytes.accounting_confirmed,true);assert.equal(saved.used_free_bytes.cycle,billingMonth);assert.equal(saved.used_free_bytes.confirmed_month,billingMonth);
 const manualUsed=label('campus.field.used_free_bytes').all().find(n=>n.tag==='input');calls=[];manualUsed.value='7';await manualUsed.onchange();
 saved=calls.find(c=>c.type==='save_campus_mapping').params.fields;assert.equal(saved.used_free_bytes.value,7);assert.equal(saved.used_free_bytes.reset_on_cycle,true);assert.equal(saved.paid_used_bytes,undefined,'manual free usage disables generated paid usage');
 const period=label('campus.period').all().find(n=>n.tag==='select'),start=label('campus.period_start').all().find(n=>n.tag==='input');calls=[];period.value='monthly';start.value='2026-10-15';await period.onchange();
 saved=calls.find(c=>c.type==='save_campus_mapping').params.fields;assert.equal(saved.billing_cycle.period,'monthly');assert.equal(saved.billing_cycle.start_date,'2026-10-15');
 assert.equal(vm.runInContext('campusResolve().resolved.used_free_bytes',context),null,'changing period expires manually entered free usage');
 const node=host.all().find(n=>n.class==='campus-computed-target');
 vm.runInContext('PulseCampus.renderLive()',context);const stable=node.children[0];vm.runInContext('PulseCampus.renderLive()',context);assert.equal(node.children[0],stable,'unchanged live calculations retain DOM nodes');
 // Reproduce a failed native mapping save: valid draft, incomplete saved rule.
 fixture.latest={observed_ms:Date.now(),cycle_text:'',measurement:{raw_readings:{used_bytes:{value:30720,unit:'MB'}}},details:{web_values:{balance:18}}};
 fixture.rule={fields:{balance:{mode:'auto'},used_bytes:{mode:'selector'},spendable_balance:{mode:'formula',kind:'currency',formula:'balance'}}};
 context.fixture=structuredClone(fixture);
 vm.runInContext(`campusData=structuredClone(fixture);campusFieldState=structuredClone(fixture.rule.fields);state.config.campus_traffic_radix=1024;state.config.campus_price_basis='school';state.config.campus_unit_price=.6;
 const today=new Date();campusFieldState.billing_cycle={mode:'manual',kind:'text',unit:'text',period:'monthly',start_date:today.getFullYear()+'-'+String(today.getMonth()+1).padStart(2,'0')+'-01'};
 const cycle=campusCycle();campusFieldState.billing_cycle.value=cycle;
 campusFieldState.free_quota_bytes={mode:'manual',kind:'bytes',value:120,unit:'GB',traffic_radix:1024};
 campusFieldState.used_free_bytes={mode:'formula',kind:'bytes',formula:'min(used_bytes, free_quota_bytes)',accounting_confirmed:true,cycle};
 campusFieldState.paid_used_bytes={mode:'formula',kind:'bytes',formula:'max(0, used_bytes - free_quota_bytes)',accounting_confirmed:true,cycle};`,context);
 host.replaceChildren();vm.runInContext('renderCampusSettings(host)',context);
 vm.runInContext('PulseCampus.renderLive()',context);
 assert.equal(vm.runInContext('campusResolve().freeRemaining/1024**3',context),90,'draft itself is calculable');
 assert.equal(vm.runInContext('campusOverviewModel().status',context),'billing','missing billing rules are not a page structure failure');
 assert.equal(host.all().find(n=>n.class==='campus-computed-target').textContent.includes('90.00 GB'),false,'unsaved draft must not masquerade as a saved calculation');
 rejectMapping=true;await button('campus.confirm_results').onclick();
 assert.ok(host.all().some(n=>n.textContent==='controlled mapping failure'));
 assert.equal(vm.runInContext('campusResolve(true).freeRemaining',context),null);
 rejectMapping=false;await button('campus.confirm_results').onclick();
 assert.equal(vm.runInContext('campusResolve(true).freeRemaining/1024**3',context),90);
 assert.equal(vm.runInContext('campusOverviewModel().values.total/1024**3',context),120);
 assert.ok(host.all().find(n=>n.class==='campus-computed-target').textContent.includes('90.00 GB'));
 assert.ok(host.all().find(n=>n.class==='campus-progress'),'saved rules restore settings progress too');
 vm.runInContext('campusFieldState={};campusStateOrigin="";',context);await vm.runInContext('PulseCampus.refresh()',context);
 host.replaceChildren();vm.runInContext('renderCampusSettings(host)',context);
 assert.equal(vm.runInContext('campusResolve(true).progress',context),.25,'reopening uses the persisted period and confirmations');
 console.log('Campus settings: confirmation, billing isolation, radix persistence, legacy price editing, tariff scope and failed-save handling passed');
})().catch(e=>{console.error(e);process.exitCode=1;});
