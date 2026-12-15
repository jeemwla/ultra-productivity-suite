const {test} = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require.resolve('../pc_sentinel/frontend/fan_curves.js');
const {settings,duty,simulate,presets} = require(path);

test('presets interpolate and hold endpoints',()=>{
  for (const p of Object.values(presets)) {
    assert.equal(duty(p,10),p[0]);
    assert.equal(duty(p,60),p[2]);
    assert.equal(duty(p,67.5),(p[2]+p[3])/2);
    assert.equal(duty(p,110),100);
  }
  assert.ok(duty(presets.Quiet,60)<duty(presets.Balanced,60));
  assert.ok(duty(presets.Performance,60)>duty(presets.Balanced,60));
});

test('invalid persisted profiles fall back to defaults',()=>{
  const fan = {curve:'gpu'}, defaults = settings(null,fan);
  const good = {source:'max',band:0,points:[0,10,20,20,50]};
  assert.deepEqual(settings(good,fan),good);
  for (const bad of [{source:'__proto__'},{source:{toString:null}},{band:-1},{points:[0,1,2,3,101]},{points:[30,20,50,60,70]},{points:[]}]) {
    assert.deepEqual(settings({...good,...bad},fan),defaults);
  }
});

test('hysteresis holds small drops, trails larger drops and responds immediately to rises',()=>{
  const c = settings(null,{});
  const next = (cpu_temp,last)=>simulate(c,{cpu_temp},last).effective;
  assert.equal(next(59,60),60);
  assert.equal(next(56,60),59);
  assert.equal(next(70,59),70);
  c.band = 0;
  assert.equal(next(40,70),40);
});

test('missing or invalid readings pause simulation without switching sources',()=>{
  const c = settings(null,{curve:'gpu'});
  assert.equal(simulate(c,{gpu_temp:0}).temp,0);
  for (const gpu_temp of [undefined,NaN,Infinity,null,'44',-1,200]) assert.equal(simulate(c,{cpu_temp:50,gpu_temp}),null);
  c.source = 'max';
  assert.equal(simulate(c,{cpu_temp:50}),null);
  assert.equal(simulate(c,{gpu_temp:40}),null);
  assert.equal(simulate(c,{cpu_temp:50,gpu_temp:70}).temp,70);
  assert.equal(simulate(c,{cpu_temp:70,gpu_temp:50}).temp,70);
});

// Minimal DOM for exercising the public render hook and native event handlers.
function panel(storage){
  const nodes = {};
  const element = ()=>({setAttribute(k,v){this[k]=v;},querySelector(){return this;},
    replaceChildren(first){this.value = first.value;}});
  const lists = {input:Array.from({length:5},element),output:Array.from({length:5},element),
    button:Object.keys(presets).map(textContent=>({...element(),textContent}))};
  const host = {firstElementChild:true,querySelector:s=>nodes[s.slice(4)] ??= element(),querySelectorAll:s=>lists[s==='.fc-presets button'?'button':s]};
  const window = {confirm:()=>true,document:{getElementById:()=>host},localStorage:storage};
  vm.runInNewContext(fs.readFileSync(path,'utf8'),{window,structuredClone,Option:class {constructor(name,value){this.value=value;}}});
  return {render:window.FanCurves.render,nodes,...lists};
}
const hardware = {live:true,summary:{cpu_temp:60,gpu_temp:45},cooling:{fans:[
  {key:'a',name:'Fan',rpm:0,duty_pct:null,output_pct:99},
  {key:'b',name:'GPU Fan',curve:'gpu',rpm:1200,duty_pct:0}
]}};

test('render uses measured duty, keeps edits per stable fan key and restores after reload',()=>{
  const data = new Map(), storage = {getItem:k=>data.get(k)??null,setItem:(k,v)=>data.set(k,v),removeItem:k=>data.delete(k)};
  const {render,nodes,input,button} = panel(storage);
  render(hardware);
  assert.equal(nodes.fan.value,':group');
  assert.equal(nodes.duty.textContent,'0%');
  assert.equal(nodes.rpm.textContent,'0–1200 RPM');
  assert.equal(nodes.target.textContent,'50%');
  button[0].onclick();
  input[2].value = '80'; input[2].oninput();
  assert.equal(input[3].value,80);
  render(hardware);
  assert.equal(nodes.target.textContent,'80%');
  nodes.fan.value = 'b'; nodes.fan.onchange();
  assert.equal(nodes.source.value,'cpu');
  assert.equal(nodes.duty.textContent,'0%');
  assert.equal(nodes.target.textContent,'80%');
  button[2].onclick();
  assert.equal(data.size,2);
  assert.equal(nodes.target.textContent,'75%');
  nodes.link.onclick();
  assert.equal(nodes.target.textContent,'80%');
  assert.equal(data.size,1);
  const reload = panel(storage);
  reload.render(hardware);
  assert.equal(reload.nodes.target.textContent,'80%');
  reload.render({...hardware,live:false});
  assert.equal(reload.nodes.body.hidden,true);
  reload.render({...hardware,summary:{}});
  assert.equal(reload.nodes.marker.visibility,'hidden');
  assert.equal(reload.nodes.target.textContent,'—');
});

test('unavailable storage does not prevent preview or retain stale temperatures',()=>{
  const {render,nodes,button} = panel(null);
  render(); render(hardware);
  button[0].onclick();
  assert.match(nodes.save.textContent,/session/);
  nodes.source.value = 'gpu'; nodes.source.onchange();
  assert.equal(nodes.target.textContent,'20%');
  render(null); render({...hardware,summary:{gpu_temp:30}});
  assert.equal(nodes.target.textContent,'15%');
});
