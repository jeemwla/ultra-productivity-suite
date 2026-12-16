const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs'),vm=require('node:vm'),path=require('node:path');
const read=file=>fs.readFileSync(path.join(__dirname,'..',file),'utf8');
const version=read('VERSION').trim();
const load=(file,from,to)=>{
  const text=read(file),a=text.indexOf(from),b=text.indexOf(to,a);
  assert.ok(a>=0 && b>a,file);return text.slice(a,b);
};
for(const edition of ['Public','Dev']){
  test(`Installed versions are local and visible without an update check (${edition})`,async()=>{
    const expected=`v${version} · ${edition}`;
    const fields={},$=key=>fields[key]??={};
    const ctx=vm.createContext({$,ED:{edition},document:{getElementById:$},fetch:async url=>{
      assert.equal(url,'/api/about');return {ok:true,json:async()=>({version,edition})};
    }});
    for(const file of ['code_red_alarm/frontend/index.html','insights/dashboard.html']){
      assert.match(read(file),/id="installed-version"/);assert.match(read(file),/src="\/__ui\/update.js"/);
    }
    vm.runInContext(load('core/static/update.js','async function installedBuild()', 'async function check()'),ctx);
    await ctx.installedBuild();assert.equal($('installed-version').textContent,expected);
    vm.runInContext(load('pc_sentinel/frontend/index.html',"let buildEdition =",'api("/api/about"'),ctx);
    ctx.showInstalled(version,edition);ctx.showInstalled(version);
    assert.equal($('installed-version').textContent,expected);assert.equal($('installed-version').hidden,false);
    vm.runInContext(load('ultra_dock/ui/hub.html','function showBuild(','async function tick()'),ctx);
    ctx.showBuild({version,edition});assert.equal($('ver').textContent,expected);
    assert.match(read('ultra_dock/ui/hub.html'),/<span id="ver">/);
    ctx.invoke=async()=>({version,edition});ctx.document.querySelectorAll=()=>[];
    vm.runInContext(load('ultra_dock/ui/dock.html','async function loadEdition()','function enterEditor()'),ctx);
    $('installed-version').textContent='';await ctx.loadEdition();assert.equal($('installed-version').textContent,expected);
  });
}
