'use strict';
// Controller is independent of the DOM so open/hide races and duplicate requests are testable.
globalThis.PulseOpenUpdates=class {
 constructor(request,notify,wait=ms=>new Promise(r=>setTimeout(r,ms))){this.request=request;this.notify=notify;this.wait=wait;this.running=null;this.generation=0;}
 stop(){this.generation++;}
 open(){if(this.running&&this.runningGeneration===this.generation)return this.running;const generation=this.generation;this.runningGeneration=generation;
  this.running=(async()=>{try{
   let s=await this.request('get_update_status');if(generation!==this.generation)return;
   if(s.busy&&s.phase==='downloading')return;
   if(!s.busy)s=await this.request('check_updates');
   while(s.busy||s.phase==='checking'){await this.wait(750);if(generation!==this.generation)return;s=await this.request('get_update_status');}
   if(generation===this.generation&&s.phase==='available'&&s.latest)this.notify(s);
  }catch(e){this.lastError=String(e.message||e);}finally{if(this.runningGeneration===generation)this.running=null;}})();return this.running;
 }
};
function renderInlineMarkdown(text){
 const nodes=[],re=/\*\*([^*\n]+)\*\*|`([^`\n]+)`|\[([^\]\n]+)\]\([^)\s]+\)/g;
 let last=0,m;
 while((m=re.exec(text))){
  if(m.index>last)nodes.push(text.slice(last,m.index));
  if(m[1]!=null)nodes.push(el('strong',{},m[1]));
  else if(m[2]!=null)nodes.push(el('code',{},m[2]));
  else if(m[3]!=null)nodes.push(m[3]);
  last=m.index+m[0].length;
 }
 if(last<text.length)nodes.push(text.slice(last));
 return nodes.length?nodes:[text];
}
function localizeHeading(text){
 const parts=text.split(/\s*[\/／]\s*/);
 if(parts.length===2&&/[\u4e00-\u9fff]/.test(parts[0])&&!/[\u4e00-\u9fff]/.test(parts[1])){
  return (PulseI18n?.locale||'zh-CN').startsWith('zh')?parts[0]:parts[1];
 }
 return text;
}
function filterLocaleLines(items){
 const zh=items.filter(s=>/[\u4e00-\u9fff]/.test(s)),en=items.filter(s=>!/[\u4e00-\u9fff]/.test(s));
 if(!zh.length||!en.length)return items;
 return (PulseI18n?.locale||'zh-CN').startsWith('zh')?zh:en;
}
function renderReleaseNotes(raw,compact=true){
 const host=el('div',{class:'release-notes'}),text=String(raw||'').replace(/\r\n?/g,'\n').trim();
 if(!text){host.textContent=tr('update.no_notes');return host;}
 const skipHeading=/^(验证|限制|安装与升级|校验|validation|limits|install|upgrade|checksum|sha-?256)/i;
 const sections=[];
 let current={heading:'',blocks:[]},list=[];
 const flushList=()=>{if(list.length){current.blocks.push({type:'list',items:list});list=[];}};
 for(const rawLine of text.split('\n')){
  const line=rawLine.trim();
  if(!line){flushList();continue;}
  const h=line.match(/^(#{1,3})\s+(.+)$/);
  if(h){
   flushList();
   if(h[1].length===1&&compact)continue;
   if(current.heading||current.blocks.length)sections.push(current);
   current={heading:h[2].trim(),blocks:[]};
   continue;
  }
  const li=line.match(/^[-*•]\s+(.+)$/);
  if(li){list.push(li[1].trim());continue;}
  flushList();
  current.blocks.push({type:'p',text:line});
 }
 flushList();
 if(current.heading||current.blocks.length)sections.push(current);
 const kept=compact?sections.filter(sec=>!sec.heading||!skipHeading.test(sec.heading)):sections;
 const active=kept.length?kept:sections;
 let rendered=0;
 for(const sec of active){
  if(sec.heading&&!(compact&&active.length===1&&/^(更新|changes|what'?s new)/i.test(sec.heading))){
   host.append(el('h4',{},localizeHeading(sec.heading)));rendered++;
  }
  const merged=[];
  for(const block of sec.blocks){
   if(block.type==='list'&&merged.at(-1)?.type==='list')merged.at(-1).items.push(...block.items);
   else merged.push(block.type==='list'?{type:'list',items:[...block.items]}:block);
  }
  for(const block of merged){
   if(block.type==='list'){
    const items=filterLocaleLines(block.items);
    const ul=el('ul',{});
    for(const item of items)ul.append(el('li',{},...renderInlineMarkdown(item)));
    host.append(ul);rendered++;
   }else{
    host.append(el('p',{},...renderInlineMarkdown(block.text)));rendered++;
   }
  }
 }
 if(!rendered)host.textContent=text;
 return host;
}
let updateNotice=null,updateNoticePoll=0;
function showUpdateNotice(s,validation=false){
 if(document.hidden||!nativeVisible||(state.self_test&&!validation)||updateNotice?.open)return;
 const dialog=el('dialog',{class:'update-notice','aria-label':tr('update.available')}),status=el('p',{role:'status'}),progress=el('progress',{max:1,value:0,hidden:''}),folder=el('button',{class:'secondary',hidden:'',onclick:()=>rpc('open_update_folder').catch(error)},tr('ui.5815ee0ded84'));
 const close=()=>{clearTimeout(updateNoticePoll);updateNoticePoll=0;dialog.close();dialog.remove();if(updateNotice===dialog)updateNotice=null;};
 const later=el('button',{class:'secondary',onclick:close},tr('update.later'));
 const download=el('button',{onclick:async()=>{download.disabled=true;try{await rpc('download_update');poll();}catch(e){status.textContent=tr('error.network');download.disabled=false;}}},tr('update.now'));
 async function poll(){clearTimeout(updateNoticePoll);if(!dialog.open||document.hidden||!nativeVisible)return;try{const value=await rpc('get_update_status');if(!dialog.open)return;progress.hidden=value.phase!=='downloading';progress.value=value.size?value.received/value.size:0;
  status.textContent=value.phase==='downloading'?bytes(value.received||0)+' / '+bytes(value.size||0):value.phase==='manual_install'?tr('ui.198d9866b1cd'):value.phase==='ready'?tr('ui.c1c79b63f418'):value.phase==='error'?tr('error.network'):'';
  folder.hidden=!value.downloaded;if(!value.busy){download.disabled=value.phase!=='available';return;}
 }catch(e){status.textContent=tr('error.network');return;}updateNoticePoll=setTimeout(poll,1000);}
 dialog.append(el('h3',{},tr('update.available')),el('p',{},tr('update.versions',{current:s.current||state.version,latest:s.latest})),el('p',{class:'muted'},tr('update.source',{source:s.source||'—',size:bytes(s.size||0)})),renderReleaseNotes(s.notes,true),status,progress,el('div',{class:'actions'},download,later,folder));
 dialog.addEventListener('cancel',e=>{e.preventDefault();close();});document.body.append(dialog);updateNotice=dialog;dialog.showModal();later.focus();
}
function stopOpenUpdates(){openUpdates?.stop();clearTimeout(updateNoticePoll);updateNoticePoll=0;if(updateNotice?.open){updateNotice.close();updateNotice.remove();updateNotice=null;}}
let openUpdates=null,updateOpenPending=true;
function checkOpenUpdates(){if(state.self_test||!state.version||document.hidden||!nativeVisible)return;if(!openUpdates)openUpdates=new PulseOpenUpdates(rpc,showUpdateNotice);openUpdates.open();}
window.addEventListener('pagehide',stopOpenUpdates);

async function validateUpdateNotice(){
 if(!state.self_test)return;
 showUpdateNotice({current:state.version,latest:'9.0.0-self-test',source:'controlled fixture',size:1024,notes:'<script>must remain text</script>'},true);
 const d=updateNotice;if(!d?.open||d.querySelector('script')||d.querySelector('.release-notes').textContent!=='<script>must remain text</script>')throw new Error('Update notice content/escaping invalid');
 await new Promise(resolve=>requestAnimationFrame(resolve));const r=d.getBoundingClientRect();if(r.width>innerWidth||r.height>innerHeight)throw new Error('Update notice exceeds viewport');
 d.dispatchEvent(new Event('cancel',{cancelable:true}));if(updateNotice||d.isConnected)throw new Error('Update notice close leaked DOM');
}
