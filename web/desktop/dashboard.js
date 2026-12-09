'use strict';
let comparisonTotals=null,comparisonRange='',comparisonFetched=0,liveRates=[],lastRateStamp=0;
const metricPaths={wallet:'M3 6h17v15H3z M3 6V3h14v3 M16 11h5v5h-5z M17.5 13.5h1',keyboard:'M3 5h18v14H3z M6 9h1m3 0h1m3 0h1m3 0h1M6 13h1m3 0h1m3 0h1m3 0h1M8 16h8',mouse:'M12 3a6 6 0 0 0-6 6v6a6 6 0 0 0 12 0V9a6 6 0 0 0-6-6z M12 3v7M6 10h12',wheel:'M12 3v18M8 7l4-4 4 4M8 17l4 4 4-4',time:'M21 12a9 9 0 1 0-18 0 9 9 0 0 0 18 0M12 7v5l3 2',network:'M7 3v18M3 7l4-4 4 4M17 21V3m-4 14 4 4 4-4',protocol:'M3 12h18M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18M12 3c-5 4-5 14 0 18M12 3c5 4 5 14 0 18'};
function metricIcon(kind){const svg=document.createElementNS('http://www.w3.org/2000/svg','svg'),path=document.createElementNS(svg.namespaceURI,'path');svg.setAttribute('viewBox','0 0 24 24');svg.setAttribute('aria-hidden','true');path.setAttribute('d',metricPaths[kind]);svg.append(path);return svg;}
function duration(ms){const m=Math.floor(ms/60000);return m>=60?Math.floor(m/60)+' h '+m%60+' m':m+' m';}
function watchCanvas(canvas,height,draw){const paint=()=>{if(!canvas.isConnected)return;const w=canvas.clientWidth;if(!w)return;const ratio=Math.min(devicePixelRatio||1,2);canvas.width=Math.round(w*ratio);canvas.height=Math.round(height*ratio);const ctx=canvas.getContext('2d');ctx.scale(ratio,ratio);draw(ctx,w,height,getComputedStyle(document.documentElement));};chartObservers.push(PulseRender.observe(canvas,paint));}
function sparkline(datasets){
 const canvas=el('canvas',{class:'sparkline','aria-label':tr("ui.71939ede4db0")});
 if(!datasets.some(d=>d.points.length))return el('div',{class:'spark-empty'},tr("ui.fc3d9dd2f3b8"));
 watchCanvas(canvas,56,(ctx,w,h,style)=>{const all=datasets.flatMap(d=>d.points),x0=Math.min(...all.map(p=>p[0])),x1=Math.max(...all.map(p=>p[0])),max=Math.max(1,...all.map(p=>p[1]));
  for(const d of datasets){const color=style.getPropertyValue(d.color).trim();ctx.strokeStyle=color;ctx.lineWidth=1.8;ctx.lineJoin='round';ctx.lineCap='round';ctx.setLineDash(d.dash||[]);let seg=[],last=null;const flush=()=>{if(!seg.length)return;if(seg.length===1){ctx.fillStyle=color;ctx.beginPath();ctx.arc(seg[0][0],seg[0][1],1.8,0,Math.PI*2);ctx.fill();seg=[];return;}if(!d.dash){ctx.save();ctx.setLineDash([]);ctx.beginPath();ctx.moveTo(seg[0][0],h-6);for(const [sx,sy]of seg)ctx.lineTo(sx,sy);ctx.lineTo(seg.at(-1)[0],h-6);ctx.closePath();ctx.globalAlpha=.11;ctx.fillStyle=color;ctx.fill();ctx.restore();}ctx.beginPath();ctx.moveTo(seg[0][0],seg[0][1]);for(let i=1;i<seg.length;i++)ctx.lineTo(seg[i][0],seg[i][1]);ctx.stroke();seg=[];};
   for(const p of d.points){const x=4+(p[0]-x0)*(w-8)/Math.max(d.step||1,x1-x0),y=h-6-p[1]/max*(h-14);if(last&&p[0]-last[0]>(d.step||1)*1.5)flush();seg.push([x,y]);last=p;}flush();
  }
 });return canvas;
}
function rememberRates(){const n=state.network||{},stamp=Number(state.heartbeat_ms||Date.now()),id=n.selected;
 if(liveRates.length&&liveRates[0].id!==id){liveRates=[];lastRateStamp=0;}
 if(!state.monitoring||state.network_error){lastRateStamp=0;return;}
 if(stamp<=lastRateStamp)return;lastRateStamp=stamp;
 liveRates.push({id,t:stamp/1000,up:Number(n.upload_bps||0),down:Number(n.download_bps||0)});if(liveRates.length>40)liveRates.shift();
}
function kpi(kind,title,value,side=null,foot=null){return el('article',{class:'kpi kpi-'+kind},el('div',{class:'kpi-head'},el('span',{},title)),el('div',{class:'kpi-body'},el('div',{class:'kpi-number'},value),side),foot?el('div',{class:'kpi-foot'},foot):null);}
function niceAxisScale(rawMax,divisions=4){
 const target=Math.max(1,Number(rawMax)||1)/divisions;
 const mag=Math.pow(10,Math.floor(Math.log10(target)));
 const norm=target/mag;
 const nice=[1,1.5,2,2.5,3,4,5,6,8,10].find(v=>v>=norm-1e-9)||10;
 const step=nice*mag;
 return {step,max:step*divisions};
}
function formatAxisCount(value){
 const v=Math.round(Number(value)||0);
 if(v===0)return '0';
 if(v>=1e6){const m=v/1e6;return (Number.isInteger(m)?m:Number(m.toFixed(1)))+'M';}
 if(v>=1e3){const k=v/1e3;return (Number.isInteger(k)?k:Number(k.toFixed(1)))+'k';}
 return String(v);
}
function inputActivityChart(){
 const points=PulseDashboard.inputs(rows,range.bucket,96,true),host=panel(tr("ui.c92d238b742f")),legend=el('div',{class:'chart-legend'},el('span',{},el('i',{class:'key-mark'}),tr("ui.864200bbb241")),el('span',{},el('i',{class:'mouse-mark'}),tr("ui.f93ba1b7e928")));
 host.classList.add('input-chart');host.prepend(el('div',{class:'chart-heading'},host.querySelector('h3'),legend));host.querySelector('.chart-heading').title=tr("ui.2982ffca721a");host.querySelector('.chart-heading').tabIndex=0;
 if(!points.length){host.append(el('div',{class:'chart-empty'},state.monitoring?tr("ui.497c85690c4c"):tr("ui.f2b38c7b9fae")));return host;}
 const canvas=el('canvas',{'aria-label':tr("ui.e6f3f6627688")});host.append(canvas);
 watchCanvas(canvas,180,(ctx,w,h,style)=>{const first=points[0].minute,last=points.at(-1).minute,step=points[0].step,left=42,right=w-14,top=14,bottom=h-34,span=Math.max(step,last-first+step),rawMax=Math.max(1,...points.flatMap(p=>[p.keyboard||0,p.mouse||0])),scale=niceAxisScale(rawMax,4),max=scale.max;
  ctx.font='11px Segoe UI';ctx.fillStyle=style.getPropertyValue('--muted');ctx.strokeStyle=style.getPropertyValue('--chart-grid-dash').trim()||style.getPropertyValue('--chart-grid');ctx.lineWidth=1;
  for(let i=0;i<=4;i++){const y=Math.round(top+(bottom-top)*i/4)+0.5;ctx.save();ctx.setLineDash(i===4?[]:[4,4]);ctx.beginPath();ctx.moveTo(left,y);ctx.lineTo(right,y);ctx.stroke();ctx.restore();ctx.textAlign='right';ctx.fillText(formatAxisCount(scale.step*(4-i)),left-6,y+4);}
  ctx.textAlign='left';
  const slot=(right-left)*step/span,bw=Math.max(2,Math.min(12,slot*.34));
  for(const p of points){const x=left+(p.minute-first+step*.5)*(right-left)/span;
   for(const [key,color,offset]of [['keyboard','--series-primary',-bw-1],['mouse','--data-mouse',1]])if(p[key]!=null){const bh=p[key]/max*(bottom-top);ctx.fillStyle=style.getPropertyValue(color);ctx.fillRect(x+offset,bottom-bh,bw,bh);}}
  const axisLabel=minute=>PulseDate.format(minute,range.bucket===1440?{month:'short',day:'numeric'}:{hour:'2-digit',minute:'2-digit',hourCycle:'h23'},range.time_zone);
  if(first===last){ctx.fillStyle=style.getPropertyValue('--muted');ctx.textAlign='center';ctx.fillText(axisLabel(first),(left+right)/2,h-9);return;}
  for(let i=0;i<4;i++){const minute=first+(last-first)*i/3,x=left+(minute-first)*(right-left)/span;ctx.fillStyle=style.getPropertyValue('--muted');ctx.textAlign=i===3?'right':'left';ctx.fillText(axisLabel(minute),i===3?right:x,h-9);}
 });return host;
}
function dashboardIpRing(share){
 const percent=share*100;
 const ring=el('div',{class:'ip-ring',role:'img','aria-label':tr("ui.1fb26aceb606")+percent.toFixed(1)+'%'},
  el('div',{},el('b',{},percent.toFixed(0)+'%'),el('small',{},tr("ui.869d94bf30fb"))));
 ring.style.setProperty('--ip-share',percent+'%');
 return ring;
}
function renderDashboard(c){
 rememberRates();const d=PulseDashboard,n=state.network||{},clicks=d.total(rows,'mouse',d.mouseKeys),up=d.total(rows,'mouse',['wheel_up_events']),down=d.total(rows,'mouse',['wheel_down_events']),wheel=up+down,coverage=d.total(rows,'coverage',['observed_ms']),ip=d.protocol(protocolSelection());
 const mouseValues=[d.total(rows,'mouse',['left']),d.total(rows,'mouse',['right']),d.total(rows,'mouse',['middle','mouse4','mouse5'])],ratios=d.distribution(mouseValues),wheelRatio=d.distribution([up,down]);
 const totals=comparisonTotals?d.periodTotals(rows):null;
 const changeLabel=(metric,fallback)=>{
  const change=d.change(totals?.[metric],comparisonTotals?.[metric]);
  if(change===null)return fallback;
  const percent=new Intl.NumberFormat(PulseI18n.locale,{style:'percent',signDisplay:'exceptZero',maximumFractionDigits:1}).format(change);
  const key=metric==='network'?'activity.change_network':'activity.change';
  return el('span',{class:'period-change',title:tr('activity.change_basis'),'data-direction':Math.sign(change)},tr(key,{percent}));
 };
 const mouseSide=el('div',{class:'distribution'},el('div',{class:'stack-track'},...(ratios?ratios.map((r,i)=>{const part=el('i',{class:['mouse-left','mouse-right','mouse-other'][i]});part.style.width=r*100+'%';return part;}):[])),...[tr("ui.5718442eaf28"),tr("ui.3ca47485aee8"),tr("ui.d2909f1647e7")].map((name,i)=>el('div',{class:'ratio-line'},el('span',{},el('i',{class:['mouse-left','mouse-right','mouse-other'][i]}),name),el('b',{},ratios?(ratios[i]*100).toFixed(0)+'%':'—'))));
 const wheelSide=el('div',{class:'wheel-ratios'},...['↑','↓'].map((arrow,i)=>{const track=el('div',{class:'ratio-track'},el('i'));if(wheelRatio)track.firstChild.style.width=wheelRatio[i]*100+'%';return el('div',{},el('span',{},arrow),track,el('b',{},wheelRatio?(wheelRatio[i]*100).toFixed(0)+'%':'—'));}));
 const keyboardSeries=d.series(rows,'keyboard'),keyboardSpark=sparkline([{points:PulseViz.aggregate(keyboardSeries,40,range.bucket,true),step:PulseViz.binWidth(keyboardSeries,40,range.bucket),color:'--series-primary'}]);
 const rateHistory=state.monitoring&&!state.network_error?liveRates:[];const rateSeries=rateHistory.map(r=>[r.t,r.up]),rateDown=rateHistory.map(r=>[r.t,r.down]),rateSpark=sparkline([{points:rateSeries,step:4.5,color:'--chart-upload'},{points:rateDown,step:4.5,color:'--chart-download',dash:[4,3]}]);
 const rateValue=el('div',{class:'network-values'},el('span',{},el('em',{},'↑'),state.network_error?tr("ui.6aa27f14bff1"):state.monitoring?bytes(n.upload_bps||0)+'/s':tr("ui.eb0c326b60ae")),el('span',{},el('em',{},'↓'),state.network_error?tr("ui.6aa27f14bff1"):state.monitoring?bytes(n.download_bps||0)+'/s':tr("ui.eb0c326b60ae")));
 const ipValues=el('div',{class:'ip-values'},el('span',{},el('i',{class:'ipv4-dot'}),'IPv4 ',el('b',{},ip.has?bytes(ip.bytes[0]):'—')),el('span',{},el('i',{class:'ipv6-dot'}),'IPv6 ',el('b',{},ip.has?bytes(ip.bytes[1]):'—')));
 const ring=ip.ratio?dashboardIpRing(ip.ratio[0]):null;
 c.append(el('div',{class:'kpi-grid'},
  kpi('keyboard',tr("ui.dd544c02ab73"),fmt(d.total(rows,'keyboard')),keyboardSpark,changeLabel('keyboard',tr("ui.702023aefc26"))),kpi('mouse',tr("ui.361881b8b343"),fmt(clicks),mouseSide,changeLabel('mouse',tr("ui.702023aefc26"))),kpi('wheel',tr("ui.5faa29113975"),fmt(wheel),wheelSide,changeLabel('wheel',tr("ui.8461f0798e3d"))),
  kpi('time',tr("ui.814c88c96658"),duration(coverage),null,changeLabel('coverage',tr("ui.5c4d2a0e0434"))),kpi('network',tr("ui.729a1642fc28"),rateValue,rateSpark,changeLabel('network',tr("ui.cba5020e0dad"))),kpi('protocol',tr("ui.33c6ae5483a0"),ipValues,ring,el('span',{class:'quality-badge'},ip.quality))),PulseCampus.dashboardCard());
 if(state.network_error)c.append(el('div',{class:'capture-error',role:'alert'},tr("ui.7b2a6e670e15")+state.network_error));
 c.append(el('div',{class:'dashboard-charts'},inputActivityChart(),protocolTrend(tr("ui.50aa5251963c"))));
 const selected=(n.interfaces||[]).find(x=>x.id===n.selected),summary=el('div',{class:'daily-summary'},...[
  [tr("ui.7c7577d4d4fc"),fmt(d.total(rows,'keyboard'))],[tr("ui.dc71485f8ee9"),fmt(clicks)],[tr("ui.b2e538a7903b"),fmt(wheel)],[tr("ui.55a8cea55f2a"),ip.has?bytes(ip.bytes[0]+ip.bytes[1]):'—'],[tr("ui.814c88c96658"),duration(coverage)]
 ].map(([label,value])=>el('div',{},el('span',{},label),el('strong',{},value))));
 const report=panel(tr('ui.f290bc90eecb'),summary),selection={...range},records=rows;
 const exportButton=el('button',{class:'secondary',type:'button',onclick:()=>openSummaryCard(records,selection)},tr('summary.export'));
 report.prepend(el('div',{class:'summary-entry'},report.querySelector('h3'),exportButton));
 c.append(el('div',{class:'dashboard-bottom'},report,panel(tr("ui.b8f945ea49ff"),el('div',{class:'connection-current'},el('i',{class:selected?.up?'connected':'disconnected'}),selected?.name||tr("ui.e9632ab2e04a"),el('span',{class:'muted'},selected?.up?tr("ui.5be0323e8adc"):tr("ui.3d52574ce150"))),el('div',{class:'connection-history'},...(networkEvents.length?networkEvents.slice(0,2).map(e=>el('div',{},el('time',{},new Date(e.observed_ms).toLocaleTimeString(PulseI18n.locale,{hour:'2-digit',minute:'2-digit'})),el('span',{},e.name||e.interface_id),el('b',{},connectionLabel(e.kind)))):[el('p',{class:'muted'},tr("ui.a62927c9a91f"))])))));
 const monthly=el('details',{class:'monthly-drawer'},el('summary',{},tr("ui.52663916db41")));renderMonthlyTraffic(monthly);
 c.append(renderAchievements(records,selection,state.config?.music_enabled===true),monthly);
}
