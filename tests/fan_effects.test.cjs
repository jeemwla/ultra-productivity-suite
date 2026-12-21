const {test}=require('node:test');
const assert=require('node:assert/strict');
const {frame,modes,timeline}=require('../pc_sentinel/frontend/fan_effects.js');
const base={first:'#00d7cf',last:'#995eff',rate:8,width:5,light:45,reverse:false,origin:0};
test('every effect returns bounded per-pixel values for all supported header sizes',()=>{
  assert.equal(modes.length,18);
  for(const mode of modes)for(const n of [1,19,20,48,256])for(const reverse of [true,false]){
    const pix=frame(n,7.34,{...base,mode,reverse});assert.equal(pix.length,n);
    assert.match(pix.join(''),/^(?:[0-9a-f]{6})+$/);
    assert.ok(pix.every(c=>c.match(/../g).every(v=>parseInt(v,16)<=115)));
  }
});
test('ripple expands around the selected point and honors stop brightness',()=>{
  const s={...base,mode:'Ripple'};
  const a=frame(48,0,s);assert.notDeepEqual(a,frame(48,1,s));
  assert.equal(frame(48,0,{...s,origin:.5})[24],a[0]);
  assert.deepEqual(frame(48,0,{...s,light:0}),Array(48).fill('000000'));
});
test('one clock keeps phase through speed, reverse, pause and effect edits',()=>{
  const clock=timeline(),s={...base,mode:'Ripple'};
  for(let i=0;i<=600;i++)clock.sample(i*1000/60,48,s);
  assert.ok(Math.abs(clock.phase-2)<1e-8);
  const before=clock.sample(10000,48,s);
  const next={...s,mode:'Ocean',reverse:true,rate:17};
  assert.deepEqual(clock.sample(10000,48,next),before);
  const at=clock.phase;clock.pause();clock.sample(100000,48,next);
  assert.equal(clock.phase,at);
  for(let i=1;i<=40;i++)clock.sample(100000+i*16,48,next);
  assert.ok(clock.phase<at);
});
