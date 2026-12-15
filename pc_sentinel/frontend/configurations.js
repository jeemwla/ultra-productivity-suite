// Save named profiles in the edition's data directory, not in the installer or a browser download.
(() => {
  const el = key => document.getElementById('cfg-'+key);
  const base='/api/configurations';
  const keyList=['sentinel.fanNames','sentinel.fanGraphs.v1','fan.monitor.hidden','fan.monitor.idle','fan.monitor.learn','fan.monitor.refs'];
  const allowed=k=>keyList.includes(k)||k.startsWith('sentinel.fanCurve.v1:');
  const post=(path,body)=>api(path,{method:'POST',body:JSON.stringify(body)});
  const status=text=>{el('status').textContent=text;};
  const undoKey='sentinel.restoreBackup.v1';
  let busy=false,selected=null,editing=null;
  function snapLocal(){
    return Object.fromEntries(Object.keys(localStorage).filter(allowed).map(k=>[k,localStorage.getItem(k)]));
  }
  function setLocal(data){
    for(const k of Object.keys(localStorage).filter(allowed))if(!Object.hasOwn(data,k))localStorage.removeItem(k);
    for(const [k,v] of Object.entries(data))if(allowed(k))localStorage.setItem(k,v);
  }
  // Retain the original envelope so existing profiles still open. Read and write only fan keys.
  function capture(){return {schema:1,local:snapLocal(),prefs:{},lights:[]};}
  async function task(fn){
    if(busy)return;
    busy=true;el('body').disabled=true;status('');
    try{await fn();}catch(e){status(e.message||'Could not complete that action.');}
    finally{busy=false;el('body').disabled=false;}
  }
  function page(which,title){
    el('title').textContent=title;
    for(const key of ['edit','list','review'])el(key).hidden=key!==which;
    status('');
  }
  function edit(row){
    editing=row;page('edit',row?'Rename configuration':'Save cooling configuration');
    el('name').value=row?.name||'';
    el('save-now').textContent=row?'Rename':'Save';
    if(!el('dialog').open)el('dialog').showModal();el('name').focus();
  }
  function review(profile,undo=false){
    selected=profile;page('review',profile.name);
    el('restore').textContent=undo?'Undo last load':'Load cooling configuration';
  }
  async function list(){
    page('list','Load cooling configuration');
    if(!el('dialog').open)el('dialog').showModal();
    const box=el('items');box.replaceChildren();status('Loading…');
    const rows=await api(base);status(rows.length?'':'No configurations yet. Use Save to create one.');
    el('undo').hidden=!localStorage.getItem(undoKey);
    for(const row of rows){
      const item=document.createElement('div'),open=document.createElement('button'),rename=document.createElement('button');
      item.className='cfg-row';open.textContent=row.name;
      const date=document.createElement('small');date.textContent=new Date(row.saved*1000).toLocaleString();open.append(date);
      open.onclick=()=>task(async()=>review(await api(`${base}/${row.id}`)));
      rename.className='btn';rename.textContent='Rename';rename.onclick=()=>edit(row);
      item.append(open,rename);box.append(item);
    }
  }
  async function restore(){
    if(document.getElementById('fm-test').disabled)throw new Error('Finish calibration first.');
    if(preferencesDirty||preferencesSaving)throw new Error('Save pending changes in Settings before loading.');
    const previous=capture();
    localStorage.setItem(undoKey,JSON.stringify({name:'Previous cooling configuration',data:previous}));
    try{setLocal(selected.data.local);}catch(err){setLocal(previous.local);throw err;}
    const msg='Cooling configuration loaded. Open Load to undo.';
    sessionStorage.setItem('cfgNotice',msg);location.reload();
  }
  el('save').onclick=()=>edit(null);
  el('load').onclick=el('back').onclick=()=>task(list);
  el('close').onclick=()=>{if(!busy)el('dialog').close();};
  el('dialog').onkeydown=e=>e.stopPropagation();
  el('dialog').oncancel=e=>{if(busy)e.preventDefault();};
  el('save-now').onclick=()=>task(async()=>{
    const name=el('name').value.trim();if(!name)throw new Error('Give this configuration a name.');
    if(editing){await post(`${base}/${editing.id}/rename`,{name});await list();return;}
    await post(base,{name,data:capture()});
    el('dialog').close();toast('Configuration saved on this PC.');
  });
  el('name').onkeydown=e=>{if(e.key==='Enter'){e.preventDefault();el('save-now').click();}};
  el('undo').onclick=()=>task(()=>review(JSON.parse(localStorage.getItem(undoKey)),true));
  el('restore').onclick=()=>task(restore);
  try{const msg=sessionStorage.getItem('cfgNotice');if(msg){sessionStorage.removeItem('cfgNotice');toast(msg);}}catch{}
})();
