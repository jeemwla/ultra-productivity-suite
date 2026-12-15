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
