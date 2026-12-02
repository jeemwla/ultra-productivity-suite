const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
const fan=require('../pc_sentinel/frontend/fan_motion.js');
const hw=require('../pc_sentinel/frontend/hardware_panels.js');
const panels=require('../pc_sentinel/frontend/sentinel_panels.js');
const page=fs.readFileSync(path.join(__dirname,'../pc_sentinel/frontend/index.html'),'utf8');

test('fan states cover spinning, stopped, control-only and no sensor',()=>{
 assert.equal(fan.fanState({rpm:1200}),'spinning');
 assert.equal(fan.fanState({rpm:0}),'stopped');
 assert.equal(fan.fanState({rpm:900,spinning:false}),'stopped');
 assert.equal(fan.fanState({rpm:null,duty_pct:40}),'control_only');
 assert.equal(fan.fanState({rpm:null}),'no_sensor');
 assert.equal(fan.fanState({rpm:NaN}),'no_sensor');
 assert.equal(fan.fanState(null),'no_sensor');
});

test('a spinning fan still turns with reduced motion, and only Off stills it',()=>{
 const f={rpm:1500};
 const full=fan.degPerSecond(f,'full'), reduced=fan.degPerSecond(f,'reduced');
 assert.ok(full>0&&reduced>0&&reduced<full);
 assert.ok(reduced<=fan.MAX_REDUCED);
 assert.equal(fan.degPerSecond(f,'off'),0);
 assert.equal(fan.degPerSecond({rpm:0},'full'),0);
 assert.equal(fan.degPerSecond({rpm:null},'full'),0);
 assert.ok(fan.degPerSecond({rpm:null,duty_pct:60},'full')>0,'a driven fan without RPM still turns');
 assert.equal(fan.degPerSecond({rpm:null,duty_pct:0},'full'),0);
});

test('fast fans never exceed a speed 60 Hz can draw, and faster fans never turn slower',()=>{
 let last=0;
 for(const rpm of [100,600,1200,2400,3000,6000,20000]){
  const d=fan.degPerSecond({rpm},'full');
  assert.ok(d<=fan.MAX_FULL,`${rpm} rpm`);
  assert.ok(d>=last,`${rpm} rpm`); last=d;
 }
});

test('labels say the state in words and advance wraps with a capped step',()=>{
 assert.deepEqual(fan.fanLabel({rpm:null}),{value:'–',unit:'No speed sensor'});
 assert.deepEqual(fan.fanLabel({rpm:null,duty_pct:42.4}),{value:'42%',unit:'Control only, no RPM'});
 assert.equal(fan.fanLabel({rpm:0}).unit,'RPM · stopped');
 assert.equal(fan.fanLabel({rpm:900},'off').unit,'RPM · spinning');
 const f={rpm:3000};
 assert.equal(fan.advance(0,f,'full',5),fan.advance(0,f,'full',0.1),'a long pause moves at most 0.1 s');
 assert.ok(fan.advance(359,f,'full',0.1)<360);
 assert.equal(fan.advance(10,f,'full',-1),10);
});

test('the page loads the fan and hardware scripts and keeps the sensor retry button',()=>{
 for(const s of ['/ui/fan_motion.js','/ui/hardware_panels.js']) assert.ok(page.includes(`src="${s}"`),s);
 assert.ok(page.includes('id="sensor-retry"'));
 assert.ok(page.includes('$("sensor-retry").onclick = retrySensors'));
 assert.ok(page.trimEnd().endsWith('</html>'),'nothing after </html>');
});

test('display facts and cards show only what Windows reports',()=>{
 assert.deepEqual(hw.displayFacts({connection:'DisplayPort',hdr_supported:true,hdr_on:false,bits_per_color:10,scale_pct:125,size_in:27.2}),
  ['DisplayPort','HDR available','10-bit color','125% scaling','27.2″']);
 assert.deepEqual(hw.displayFacts({}),[]);
 const html=hw.displaysHtml([{model:'Dell S2721DGF',primary:true,width:2560,height:1440,hz:144,rates:[60,144,165],hdr_on:true}]);
 assert.match(html,/Dell S2721DGF \(main\)/);
 assert.match(html,/144 Hz \(up to 165 Hz\)/);
 assert.match(html,/<span>HDR<\/span><span>On<\/span>/);
 assert.doesNotMatch(html,/Color depth/);
 assert.match(hw.displaysHtml([]),/No displays reported/);
 assert.doesNotMatch(hw.displaysHtml([{model:'<img src=x>'}]),/<img/);
});

test('memory shows slots, speed advice and modules',()=>{
 const html=hw.memoryHtml({total_bytes:32*1024**3,type:'DDR5',speed_mts:4800,slots_total:4,slots_used:2,below_rated:true,mixed_speeds:false,
  modules:[{slot:'DIMM A1',capacity_bytes:16*1024**3,maker:'Kingston',configured_mts:4800,rated_mts:6000}]});
 assert.match(html,/2 of 4 slots used/);
 assert.match(html,/XMP or EXPO/);
 assert.match(html,/4800 MT\/s \(rated 6000\)/);
 assert.match(hw.memoryHtml(null),/not reported/);
});

test('network hides virtual adapters until asked, and units read plainly',()=>{
 const list=[{name:'Ethernet',kind:'Ethernet',connected:true,receive_bps:2.5e9},{name:'vEthernet',kind:'Ethernet',virtual:true,connected:true}];
 const hidden=hw.networkHtml(list,false);
 assert.match(hidden,/2\.5 Gbps/);
 assert.match(hidden,/1 virtual adapter \(/);
 assert.doesNotMatch(hidden,/vEthernet/);
 assert.match(hw.networkHtml(list,true),/vEthernet/);
 assert.equal(hw.gib(16*1024**3),'16 GB');
 assert.equal(hw.gib(0),null);
 assert.equal(hw.linkSpeed(1e8),'100 Mbps');
 assert.equal(hw.uptime(90061),'1 d 1 h');
 assert.equal(hw.uptime(-1),null);
});

const est={cpu:{name:'AMD Ryzen 7 9800X3D',watts:162,known:true},gpus:[{name:'NVIDIA GeForce RTX 5090',watts:575,known:true}],rest_watts:75,need_watts:812,recommended_watts:1000};

test('PSU verdict: a strong warning with the numbers when the unit is too small',()=>{
 const html=panels.psuVerdictHtml({...est,state:'too_small',severity:'danger',title:'Too small: 162 W short',text:'A 650 W unit is 162 W below…',rated_watts:650,margin_watts:-162,margin_pct:-20,notes:[]});
 assert.match(html,/class="psu-v too_small"/);
 assert.match(html,/✕/);
 assert.match(html,/Too small: 162 W short/);
 assert.match(html,/812 W/);
 assert.match(html,/1,000 W/);
 assert.match(html,/Shortfall<\/span><span class="num">−162 W \(-20%\)/);
});

test('PSU verdict: a check mark and the headroom when the margin is comfortable',()=>{
 const html=panels.psuVerdictHtml({...est,state:'good',severity:'ok',title:'Comfortable: 388 W (48%) of headroom',text:'…',rated_watts:1200,margin_watts:388,margin_pct:48,notes:[]});
 assert.match(html,/class="psu-v good"/);
 assert.match(html,/✓/);
 assert.match(html,/Headroom over the need<\/span><span class="num">\+388 W \(\+48%\)/);
 assert.match(html,/role="img"/);
});

test('PSU verdict: nothing for laptops, a prompt when no rating is entered',()=>{
 assert.equal(panels.psuVerdictHtml({state:'not_applicable'}),'');
 assert.equal(panels.psuVerdictHtml(null),'');
 const html=panels.psuVerdictHtml({...est,state:'no_rating',title:'Enter your PSU\'s rated wattage',text:'This PC needs about 812 W'});
 assert.match(html,/psu-v idle/);
 assert.doesNotMatch(html,/psu-bar/);
});

const dash=fs.readFileSync(path.join(__dirname,'../insights/dashboard.html'),'utf8');
const between=(a,b)=>dash.slice(dash.indexOf(a),dash.indexOf(b));
const dh=()=>{ const ctx=vm.createContext({document:{documentElement:{dataset:{}}},window:{},URLSearchParams});
 vm.runInContext('const RANGES=["day","week","month","year"];'+between('function rangeFrom(','/* end pure helpers */'),ctx); return ctx; };

test('feedback inbox asks for the chosen source and filters',()=>{
 const h=dh();
 assert.equal(h.inboxUrl({source:'',app:'',kind:'',q:'',limit:50}),'/api/feedback?limit=50');
 assert.equal(h.inboxUrl({source:'production',app:'sentinel',kind:'bug',q:'  fan & noise ',limit:100}),
  '/api/feedback?source=production&app=sentinel&kind=bug&q=fan+%26+noise&limit=100');
 assert.equal(h.srcParam(''),'');
 assert.equal(h.srcParam('local'),'&source=local');
});

test('feedback inbox header names the app, kind, edition, version and Windows',()=>{
 const h=dh();
 assert.deepEqual([...h.inboxMeta({app_name:'PC Sentinel',kind_name:'Bug',edition:'Public',edition_inferred:true,version:'2.2.33',os:'Windows 11'})],
  ['PC Sentinel','Bug','Public (assumed)','v2.2.33','Windows 11']);
 assert.deepEqual([...h.inboxMeta({app:'uninstall',app_name:'Uninstall survey',kind_name:'Uninstall reason',edition:'Dev',edition_inferred:false,reason:'too-heavy'})],
  ['Uninstall survey','Uninstall reason','Dev','too heavy']);
});
