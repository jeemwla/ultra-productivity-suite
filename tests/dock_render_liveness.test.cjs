const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
const html=fs.readFileSync(path.join(__dirname,'../ultra_dock/ui/index.html'),'utf8');
test('a taskbar button owns pointer release even if native placement moves',()=>{
 const source=html.slice(html.indexOf('function beginStripPointer(event){'),html.indexOf('$("strip").addEventListener("pointerdown"'));
 const captured=[],button={setPointerCapture:id=>captured.push(id)};
 const context=vm.createContext({});vm.runInContext('let stripPointerDown=false;\n'+source,context);
 context.beginStripPointer({pointerId:17,target:{closest:()=>button}});
 assert.deepEqual(captured,[17]);assert.equal(vm.runInContext('stripPointerDown',context),true);
});
test('a failed Dock render retries and never counts as a successful frame',async()=>{
 const source=html.slice(html.indexOf('async function poll(){'),html.indexOf('/* ---------------- Update dot'));
 const context=vm.createContext({JSON,document:{body:{classList:{toggle:()=>{}}}},renderCalls:0,reports:0,invoke:async()=>({organize:true,windows:[{hwnd:42,category:'Tools',active:false,title:'Example'}]}),
  render:()=>{context.renderCalls++;if(context.renderCalls===1)throw new Error('fixture render failure');},report:()=>context.reports++});
 vm.runInContext("let state={},sig='',stripPointerDown=false;\n"+source,context);
 await context.poll();assert.equal(context.renderCalls,1);assert.equal(context.reports,0);assert.equal(vm.runInContext('sig',context),'');
 await context.poll();assert.equal(context.renderCalls,2);assert.notEqual(vm.runInContext('sig',context),'');
 await context.poll();assert.equal(context.renderCalls,2);assert.equal(context.reports,1);
});
test('polling during a pointer gesture preserves the clicked button and its old render acknowledgement',async()=>{
 const source=html.slice(html.indexOf('async function poll(){'),html.indexOf('/* ---------------- Update dot'));
 const context=vm.createContext({JSON,document:{body:{classList:{toggle:()=>{}}}},renderCalls:0,reports:0,
  invoke:async()=>({organize:true,windows:[{hwnd:42,category:'Tools',active:true,title:'New title'}],layout:{generation:'new'}}),
  render:()=>context.renderCalls++,report:()=>context.reports++});
 vm.runInContext("let state={layout:{generation:'old'}},sig='',stripPointerDown=true;\n"+source,context);
 await context.poll();assert.equal(context.renderCalls,0,'a live pointer target must not be replaced');
 assert.equal(context.reports,0,'new generation has not rendered');
 assert.equal(vm.runInContext('state.layout.generation',context),'old');
 vm.runInContext('stripPointerDown=false',context);await context.poll();
 assert.equal(context.renderCalls,1);assert.equal(vm.runInContext('state.layout.generation',context),'new');
});
test('rapid folder close cannot be undone by a stale animation frame',()=>{
 const source=html.slice(html.indexOf('function setOpen(cat){'),html.indexOf('$("strip").addEventListener("click"'));
 const frames=[];
 const button={classList:{contains:name=>name==='grp',remove:()=>{}},attrs:{},setAttribute(k,v){this.attrs[k]=v;}};
 const tray={style:{width:'0px'},attrs:{},inert:true,classList:{remove:()=>{},add:()=>{}},setAttribute(k,v){this.attrs[k]=v;},querySelector:()=>({scrollWidth:80})};
 const group={dataset:{cat:'Tools'},isConnected:true,querySelector:s=>s==='.tray'?tray:button};
 const strip={scrollWidth:44,querySelectorAll:()=>[group]};
 const context=vm.createContext({$:()=>strip,invoke:()=>{},requestAnimationFrame:cb=>frames.push(cb),setTimeout:()=>{},report:()=>{},render:()=>{},applyFocus:()=>{},room:()=>Infinity});
 vm.runInContext("let open=null,pick=null;\n"+source,context);
 context.setOpen('Tools');assert.equal(tray.inert,false);assert.equal(button.attrs['aria-label'],'Collapse Tools');
 context.setOpen(null);assert.equal(tray.inert,true);assert.equal(button.attrs['aria-label'],'Expand Tools');
 frames.forEach(cb=>cb());assert.equal(tray.style.width,'0px');assert.equal(vm.runInContext('open',context),null);
});
test('a poll during a folder slide waits for the slide, then renders once',async()=>{
 const source=html.slice(html.indexOf('async function poll(){'),html.indexOf('/* ---------------- Update dot'));
 const timers=[];
 const context=vm.createContext({JSON,Date,renderCalls:0,reports:0,
  invoke:async()=>({organize:true,windows:[{hwnd:42,category:'Tools',active:true,title:'Changed'}]}),
  render:()=>context.renderCalls++,report:()=>context.reports++,clearTimeout:()=>{},setTimeout:(cb,ms)=>timers.push([cb,ms])});
 vm.runInContext("let state={},sig='',stripPointerDown=false;function setOpen(){}\nsetOpen.settleUntil=Date.now()+300;\n"+source,context);
 await context.poll();
 assert.equal(context.renderCalls,0,'no rebuild mid-slide');
 assert.equal(timers.length,1);assert.ok(timers[0][1]>0&&timers[0][1]<=300);
 timers[0][0]();assert.equal(context.renderCalls,1);
 vm.runInContext('setOpen.settleUntil=0',context);await context.poll();assert.equal(context.renderCalls,1,'same data: no second render');
});


test('a menu cannot resize or lift the persistent taskbar strip',()=>{
 const source=html.slice(html.indexOf('function report(){'),html.indexOf('function setOpen(cat){'));
 const calls=[], popup={hidden:false,getBoundingClientRect:()=>({width:520,height:152})};
 const context=vm.createContext({$:id=>id==='dock-menu'?popup:{scrollWidth:90},invoke:(name,args)=>calls.push({name,args}),Math,room:()=>800});
 vm.runInContext('let lastDiagnosticEpoch=0,open="__menu",pick=null,baseW=90,state={layout:{width:90}},shownHwnds=[42];\n'+source,context);
 context.report();
 assert.equal(calls[0].args.width,98);
 assert.equal(calls[0].args.height,48,'menus live in an independent native popup');
 assert.deepEqual([...calls[0].args.rendered],[42]);
 popup.hidden=true; context.report();
 assert.equal(calls[1].args.height,48);
 assert.equal(calls[1].args.width,98);
});
test('paired strips report the partition generation and diagnostics only once per request',()=>{
 const source=html.slice(html.indexOf('function report(){'),html.indexOf('function setOpen(cat){'));
 const calls=[], icon={dataset:{exe:'example.exe'},naturalWidth:128,naturalHeight:128,
  getBoundingClientRect:()=>({width:24,height:24}),closest:()=>null};
 const strip={scrollWidth:192,querySelectorAll:()=>[icon]};
 const context=vm.createContext({$:()=>strip,invoke:(name,args)=>calls.push(args),Math,room:()=>192,window:{devicePixelRatio:2}});
 vm.runInContext('let lastDiagnosticEpoch=0,open=null,pick=null,baseW=0,shownHwnds=[42],state={diagnostic_epoch:1,layout:{centered:true,generation:"11731673731704996325",width:192}};\n'+source,context);
 context.report();context.report();
 assert.equal(calls[0].width,192);assert.equal(calls[0].generation,"11731673731704996325");
 assert.equal(calls[0].diagnostics.icons[0].width,24);
 assert.equal(calls[0].diagnostics.dpr,2);
 assert.equal(calls[1].diagnostics,undefined);
});

test('a render while the strip is covered or hidden is still acknowledged once',()=>{
 const start=html.indexOf('function scheduleReport(){');
 const end=html.indexOf('function report(){',start);
 assert.ok(start>=0 && end>start,'scheduleReport must be followed by report');
 const source=html.slice(start,end);
 const run=(hidden,frameRuns)=>{
  const timers=[],frames=[],context=vm.createContext({document:{hidden},reports:0,
   requestAnimationFrame:cb=>frames.push(cb),setTimeout:cb=>timers.push(cb)});
  vm.runInContext('function report(){reports++;}\n'+source,context);
  context.scheduleReport();
  if(frameRuns)frames.forEach(cb=>cb());
  timers.forEach(cb=>cb());
  return {reports:context.reports,frames:frames.length};
 };
 assert.equal(run(false,false).reports,1,'no animation frame while covered: the timer still acknowledges the render');
 assert.equal(run(false,true).reports,1,'frame and timer together report only once');
 const hidden=run(true,false);
 assert.equal(hidden.reports,1);assert.equal(hidden.frames,0,'a hidden page does not wait for a frame');
});
test('render acknowledges through scheduleReport, not a bare animation frame',()=>{
 const source=html.slice(html.indexOf('function render(){'),html.indexOf('function scheduleReport(){'));
 assert.match(source,/scheduleReport\(\);/);assert.doesNotMatch(source,/requestAnimationFrame\(report\)/);
});

function folderPage(){
 const source=html.slice(html.indexOf('function setOpen(cat){'),html.indexOf('$("strip").addEventListener("click"'));
 const frames=[],timers=[],calls=[];
 const button={classList:{contains:name=>name==='grp',remove:()=>{}},attrs:{},setAttribute(k,v){this.attrs[k]=v;}};
 const classes=new Set();
 const tray={style:{width:'0px'},attrs:{},inert:true,classList:{remove:c=>classes.delete(c),add:c=>classes.add(c)},setAttribute(k,v){this.attrs[k]=v;},querySelector:()=>({scrollWidth:80})};
 const group={dataset:{cat:'Tools'},isConnected:true,querySelector:s=>s==='.tray'?tray:button};
 const strip={scrollWidth:44,querySelectorAll:()=>[group]};
 const context=vm.createContext({Math,$:()=>strip,invoke:(name,args)=>calls.push([name,args]),requestAnimationFrame:cb=>frames.push(cb),
  setTimeout:(cb,ms)=>timers.push([cb,ms]),report:()=>calls.push(['report']),render:()=>{},applyFocus:()=>{},room:()=>Infinity});
 vm.runInContext("let open=null,pick=null;\n"+source,context);
 return {context,frames,timers,calls,tray,classes};
}
test('a folder opens at full size even when the strip gets no animation frames',()=>{
 const p=folderPage();
 p.context.setOpen('Tools');
 assert.equal(p.calls[0][0],'set_strip_width');assert.equal(p.calls[0][1].width,128,'the window grows for the open folder');
 p.timers.forEach(([cb])=>cb());
 assert.equal(p.tray.style.width,'80px');assert.ok(p.classes.has('open'),'no empty bar: the tray opens without a frame');
 p.frames.forEach(cb=>cb());assert.equal(p.tray.style.width,'80px');
});
test('closing a folder before the fallback fires keeps it closed and restores nothing',()=>{
 const p=folderPage();
 p.context.setOpen('Tools');p.context.setOpen(null);
 p.timers.forEach(([cb])=>cb());p.frames.forEach(cb=>cb());
 assert.equal(p.tray.style.width,'0px');assert.ok(!p.classes.has('open'));
 assert.deepEqual(p.calls.map(c=>c[0]).filter(n=>n!=='set_strip_width'&&n!=='report'),[],'closing a folder only resizes the strip; it never turns grouping off');
});
