const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs'),vm=require('node:vm'),path=require('node:path');
const html=fs.readFileSync(path.join(__dirname,'../code_red_alarm/frontend/index.html'),'utf8');
const source=html.slice(html.indexOf('function ringLevel('),html.indexOf('for(const [select,hint]'));
test('alarm and timer controls show the actual escalation and peak hold',()=>{
  const fields={length:{},hint:{}};
  const ctx=vm.createContext({$:id=>fields[id]});vm.runInContext(source,ctx);
  for(const [seconds,after,hold] of [[60,'36 sec','24 sec'],[300,'3 min','2 min'],[600,'6 min','4 min']]){
    fields.length.value=seconds;ctx.describeRise('length','hint');
    assert.ok(fields.hint.textContent.includes(`after ${after}, for ${hold}`));
    for(let i=0;i<10;i++)assert.equal(ctx.ringLevel(seconds*i/15,seconds),i+1);
    assert.equal(ctx.ringLevel(seconds-1,seconds),10);
    assert.equal(ctx.ringLevel(seconds-1,seconds,true),1);
  }
});
