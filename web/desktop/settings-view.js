'use strict';
let settingsActive='general';
function resumeSettingsPanel(){if(page==='settings')document.querySelector('[data-settings-group]:not([hidden])')?.onSettingsShown?.();}
function renderAutostart(host,group){
 const task=el('option',{value:'task'},tr('startup.task'));
 const mode=el('select',{},el('option',{value:'off'},tr('startup.off')),el('option',{value:'run'},tr('startup.run')),task);
 const notice=el('p',{class:'startup-status muted',role:'status'});
 const feedback=el('p',{class:'startup-status muted',role:'status'});
 const save=el('button',{type:'button',class:'secondary'},tr('startup.apply'));
 let saving=false;
 const show=status=>{
  Object.assign(state,status);
  mode.value=status.autostart_task_registered?'task':status.autostart_run_registered?'run':'off';
  task.disabled=status.autostart_task_available===false&&!status.autostart_task_registered;
  notice.textContent=status.autostart_run_blocked?tr('startup.run_blocked'):
   status.autostart_task_registered&&!status.autostart_task_enabled?tr('startup.task_blocked'):
   status.autostart?tr('startup.behavior'):
   status.autostart_task_available===false?tr('startup.task_unavailable'):'';
 };
 save.onclick=async()=>{
  saving=true;save.disabled=true;mode.disabled=true;feedback.textContent='';
  try{
   const value=mode.value;
   show(await rpc('set_autostart',{enabled:value!=='off',...(value==='off'?{}:{method:value})}));
   feedback.textContent=tr('startup.saved');
  }catch(e){
   const denied=e.code==='STARTUP_ACCESS_DENIED'&&(mode.value==='task'||state.autostart_task_registered);
   feedback.textContent=tr(denied?'startup.elevation':'startup.failed');
   try{show(await rpc('get_autostart'));}catch{}
  }finally{saving=false;save.disabled=false;mode.disabled=false;}
 };
 group.onSettingsShown=async()=>{
  if(saving||!host.isConnected||group.hidden)return;
  try{const result=await rpc('get_autostart');if(host.isConnected&&!saving)show(result);}
  catch{}
 };
 show(state);
 host.prepend(el('div',{class:'startup-settings settings-grid'},el('label',{},el('strong',{},tr('startup.label')),mode),
  notice,el('div',{class:'actions settings-form-actions'},save,feedback)));
}
function settings(c){
 const groups={};for(const key of ['general','monitoring','campus','cloud','data','updates','about'])groups[key]=el('section',{class:'settings-section','data-settings-group':key},el('h3',{class:'settings-group-title'},tr('settings.'+key)));
 const cfg=state.config||{},general=el('div',{class:'settings-grid'}),monitor=el('div',{class:'settings-grid'}),theme=el('select',{},...[['system',tr('theme.system')],['light',tr('theme.pearl')],['dark',tr('theme.ocean')],['glass',tr('theme.glass')],['glass-light',tr('theme.glass_light')]].map(([v,t])=>el('option',{value:v},t)));theme.value=cfg.theme||'system';
 const themeHint=el('small',{class:'theme-backdrop-status',role:'status'});
 const renderThemeHint=status=>{const code=status||document.documentElement.dataset.backdrop||state.appearance?.backdrop_status||'off';const key=['win11_acrylic','win10_acrylic','disabled_by_system','unsupported'].includes(code)?'theme.backdrop.'+code:'';themeHint.textContent=(theme.value==='glass'||theme.value==='glass-light')&&key?tr(key):'';};
 globalThis.updateThemeStatusHint=renderThemeHint;
 renderThemeHint();
 theme.onchange=async()=>{const previous=state.config.theme;applyTheme(theme.value);renderThemeHint();try{await rpc('set_config',{theme:theme.value});state.config.theme=theme.value;feedback(tr('ui.1bd91a7d0c53'));}catch(e){theme.value=previous;applyTheme(previous);renderThemeHint();error(e);}};
 const days=el('input',{type:'number',min:1,max:365,value:cfg.retention_days}),flush=el('input',{type:'number',min:5,max:300,value:cfg.flush_seconds}),close=el('input',{type:'checkbox',checked:cfg.close_to_tray}),launch=el('input',{type:'checkbox',checked:cfg.capture_on_launch}),interfaces=el('select',{},el('option',{value:''},tr('ui.521946c0dadc')),...(state.network?.interfaces||[]).map(x=>el('option',{value:x.id},x.name+' · '+(x.physical?tr('ui.a454f17872a1'):tr('ui.9d82dd6c9d3d')))));interfaces.value=cfg.network_interface;
 for(const [label,input,hint]of [[tr('ui.788db1cfec2a'),theme,''],[tr('ui.8ba608b918ca'),days,tr('ui.5bb16b6cceb4')],[tr('ui.a489cf59a386'),flush,tr('ui.4e153ea893d5')],[tr('ui.5c6ea5630efd'),interfaces,tr('ui.1433494c6131')],[tr('ui.7499682dc5a7'),close,tr('ui.30fd563a59bf')],[tr('ui.8967fa24d345'),launch,tr('ui.0ab592475486')]])(input===theme||input===close||input===launch?general:monitor).append(input.type==='checkbox'?el('label',{class:'checkbox',title:hint},input,el('strong',{},label)):el('label',{title:hint},el('strong',{},label),input,input===theme?themeHint:input===days||input===flush?el('small',{},hint):null));
 const feedbackNodes=Array.from({length:3},()=>el('p',{class:'muted',role:'status'})),feedback=text=>feedbackNodes.forEach(n=>n.textContent=text),save=async group=>{try{if(group!=='general'&&(!days.checkValidity()||!flush.checkValidity()))throw Error(tr('settings.invalid'));await rpc('set_config',group==='general'?{theme:theme.value,close_to_tray:close.checked,capture_on_launch:launch.checked}:{retention_days:Number(days.value),flush_seconds:Number(flush.value),network_interface:interfaces.value});applyTheme(theme.value);feedback(tr('ui.1bd91a7d0c53'));state=await rpc('get_status');}catch(e){error(e);}};
 const generalActions=el('div',{class:'actions settings-form-actions'},el('button',{type:'button',class:'secondary',onclick:()=>save('general')},tr('ui.a3030bf8f16d')),feedbackNodes[0]);general.append(generalActions);monitor.append(el('div',{class:'actions settings-form-actions'},el('button',{onclick:()=>save('monitoring')},tr('ui.a3030bf8f16d')),feedbackNodes[1]));
 renderLanguageSettings(general,true);general.prepend(general.lastElementChild);general.append(generalActions);groups.general.append(panel(tr('ui.57907a69fc5a'),general));
 renderAutostart(general,groups.general);
 groups.general.append(renderInsightSettings());
 groups.monitoring.append(panel(tr('settings.monitoring'),monitor));const music=el('div');renderMusicSettings(music);groups.monitoring.append(music);const usage=el('div');renderUsageSettings(usage);groups.monitoring.append(disclosure('settings.usage',tr('usage.title'),null,usage));const campus=el('div');renderCampusSettings(campus);groups.campus.append(campus);groups.monitoring.append(rankingConfiguration());renderCloudSettings(groups.cloud);
 renderUpdateSettings(groups.updates,groups.data);
 groups.data.append(panel(tr('ui.b1326f0910b9'),help(tr('ui.details'),el('p',{},tr('ui.c30c4947f572'))),archiveFolderButton()));
 const confirmation=el('input',{placeholder:tr('ui.4b7021984601'),'aria-label':tr('ui.fe43bc43c294')});
 groups.data.append(panel(tr('ui.9bb882c6229a'),el('div',{class:'actions'},el('button',{class:'secondary',onclick:async()=>{try{await rpc('export_csv',{from:range.from,to:range.to});feedback(tr('ui.12b692db44f0'));}catch(e){error(e);}}},tr('ui.e40a628ffec7')),confirmation,el('button',{class:'danger',onclick:async()=>{try{if(state.monitoring||confirmation.value!=='DELETE')throw new Error(tr('ui.e412e6d2849e'));await rpc('clear_data',{confirmation:confirmation.value});comparisonTotals=null;comparisonRange='';comparisonFetched=0;resetActivityHistory();liveRates=[];achievementMusic=null;confirmation.value='';feedback(tr('ui.9790c6e72a16'));}catch(e){error(e);}}},tr('ui.fa650a299a49'))),el('p',{class:'muted'},tr('ui.d8d6d2716a5a'))));
 groups.data.append(feedbackNodes[2]);
 groups.about.append(panel('PulseTrace '+state.version,el('p',{},tr('ui.210a90c12cb2')),el('p',{class:'muted'},tr('settings.license')),el('div',{class:'actions'},el('button',{class:'secondary',onclick:()=>chrome.webview.postMessage({type:'hide',request_id:++sequence,params:{}})},tr('ui.4ddb1a2e0183')),el('button',{class:'danger',onclick:()=>chrome.webview.postMessage({type:'exit',request_id:++sequence,params:{}})},tr('ui.b0d269c8707c')))));

 const layout=el('div',{class:'settings-layout'}),nav=el('div',{class:'settings-tabs',role:'tablist','aria-label':tr('ui.df3d58c7d84b')}),body=el('div',{class:'settings-body'}),tabs={};
 const select=key=>{settingsActive=key;for(const [name,group]of Object.entries(groups)){group.hidden=name!==key;tabs[name].setAttribute('aria-selected',String(name===key));tabs[name].tabIndex=name===key?0:-1;}queueMicrotask(()=>groups[key].onSettingsShown?.());};
 for(const [key,group]of Object.entries(groups)){
  const button=el('button',{class:'secondary',role:'tab',id:'settings-tab-'+key,'data-settings-tab':key,'aria-controls':'settings-panel-'+key,onclick:()=>select(key)},tr('settings.'+key));
  group.setAttribute('role','tabpanel');group.id='settings-panel-'+key;group.setAttribute('aria-labelledby',button.id);tabs[key]=button;nav.append(button);body.append(group);
 }
 nav.addEventListener('keydown',event=>{const keys=Object.keys(groups),index=keys.indexOf(settingsActive);let next;if(['ArrowDown','ArrowRight'].includes(event.key))next=keys[(index+1)%keys.length];if(['ArrowUp','ArrowLeft'].includes(event.key))next=keys[(index+keys.length-1)%keys.length];if(event.key==='Home')next=keys[0];if(event.key==='End')next=keys.at(-1);if(next){event.preventDefault();select(next);tabs[next].focus();}});
 const restore=el('button',{class:'secondary',onclick:()=>{select('cloud');const details=groups.cloud.querySelector('[data-disclosure="settings.cloud.restore"]');if(details)details.open=true;}},tr('cloud.restore'));
 groups.data.append(el('div',{class:'actions'},restore));layout.append(nav,body);c.append(layout);select(groups[settingsActive]?settingsActive:'general');
}
