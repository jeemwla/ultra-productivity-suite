const test=require('node:test'), assert=require('node:assert/strict');
const {sample,describe}=require('../pc_sentinel/frontend/fan_monitor.js');
const high={rpm:1800,duty_pct:100};
test('full speed uses settled readings only, never the session peak',()=>{
 const s={}; for(let i=0;i<12;i++)assert.equal(sample(s,{rpm:750,duty_pct:32},i),undefined);
 const measured=[300,1600,1805,1802,1799,1800,1797].map((rpm,i)=>sample(s,{rpm,duty_pct:100},12+i));
 assert.deepEqual(measured,[undefined,undefined,undefined,undefined,undefined,undefined,1800]);
});
test('duplicate, unstable and missing readings cannot establish full speed',()=>{
 const s={};for(let i=0;i<20;i++)assert.equal(sample(s,high,0),undefined);
 for(let i=1;i<20;i++)assert.equal(sample(s,{...high,rpm:i%2?1800:900},i),undefined);
 for(let i=20;i<30;i++)assert.equal(sample(s,{...high,duty_pct:null},i),undefined);
 assert.match(describe({rpm:2400,duty_pct:null},s),/Speed only/);
});
test('zero setting and missing signal are not stall warnings; sustained mismatch is',()=>{
 const s={};for(let i=0;i<14;i++)sample(s,{rpm:0,duty_pct:0},i);assert.equal(s.warning,false);
 for(let i=14;i<25;i++)sample(s,{rpm:0,duty_pct:50},i);assert.equal(s.warning,true);
 sample(s,high,25);assert.equal(s.warning,false);
});
