const test = require('node:test');
const assert = require('node:assert/strict');
const {target,catalog,valid} = require('../pc_sentinel/frontend/fan_graphs.js');
const g={id:'one',name:'CPU watts',source:'power',unit:'W',x:[0,50,100],y:[20,50,100]};
const hw={live:true,summary:{cpu_temp:42,gpu_temp:63},groups:[{name:'Processor',sensors:[{id:'power',type:'Power',name:'Package',value:75}]}]};
test('graphs use watts and interpolate a target independently of CPU temperature',()=>{
 const sensors=catalog(hw);assert.equal(target(g,sensors),75);assert.equal(sensors.get('max').value,63);
 assert.equal(target(g,catalog({...hw,stale:true})),null);assert.equal(target({...g,unit:'%'},sensors),null);
 assert.equal(target(g,new Map()),null);
});
test('reject invalid or descending points',()=>{
 assert.equal(valid({...g,x:[0,0,100]}),false);assert.equal(valid({...g,y:[20,10,80]}),false);
 assert.equal(valid({...g,y:[0,50,101]}),false);
});
const {movePoint,insertPoint,domain}=require('../pc_sentinel/frontend/fan_graphs.js');
test('pointer editing inserts decimal points in order and cannot cross neighboring readings',()=>{
 const graph=structuredClone(g);
 assert.equal(insertPoint(graph,61.14,62),2);
 assert.equal(insertPoint(graph,61.1,60),-1);
 assert.deepEqual(graph.x,[0,50,61.1,100]);
 movePoint(graph,2,71.5,75,domain(graph));
 assert.deepEqual(graph.x,[0,50,71.5,100]);
 assert.deepEqual(graph.y,[20,50,75,100]);
 movePoint(graph,2,300,0,domain(graph));
 assert.equal(graph.x[2],99.9);assert.equal(graph.y[2],50);assert.ok(valid(graph));
});
test('full editor supports 32 points and preserves earlier saved curves',()=>{
 const graph=structuredClone(g);
 for(let i=1;i<=29;i++)assert.ok(insertPoint(graph,i,30)>=0);
 assert.equal(graph.x.length,32);assert.ok(valid(graph));assert.equal(insertPoint(graph,35,40),-1);
 assert.equal(domain(graph),200);
});
