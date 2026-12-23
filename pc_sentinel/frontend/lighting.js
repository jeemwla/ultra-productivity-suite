// The selected device owns one editor. Only an explicit action can start hardware output.
(() => {
  const $ = key => document.getElementById('rgb-'+key);
  const palette = {Red:'#ff3535', Orange:'#ff873d', Gold:'#ffcf52', Green:'#40e078', Teal:'#00c4be', Blue:'#458aff', Violet:'#995eff', Pink:'#ff63b3', White:'#ffffff'};
  const paths = {
    fans: '<circle cx="12" cy="12" r="10"/><circle cx="12" cy="12" r="2"/>'+Array.from({length:5},(_,i)=>`<path transform="rotate(${72*i} 12 12)" d="M11 10Q6 6 12 4Q16 4 13 10" fill="currentColor" opacity=".72"/>`).join(''),
    memory: '<rect x="2" y="7" width="20" height="9" rx="1"/><path d="M6 10v3m4-3v3m4-3v3m4-3v3M4 16v2h16v-2"/>',
    keyboard: '<rect x="2" y="6" width="20" height="12" rx="2"/><path d="M5 10h1m2 0h1m2 0h1m2 0h1m2 0h1M7 14h10"/>',
    other: '<rect x="3" y="3" width="18" height="18" rx="5"/><circle cx="12" cy="12" r="5"/>'
  };
  function icon(kind,large=false){
    const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
    svg.setAttribute('viewBox','0 0 24 24');svg.setAttribute('aria-hidden','true');
    svg.setAttribute('fill','none');svg.setAttribute('stroke','currentColor');svg.setAttribute('stroke-width',large?'.65':'1.4');
    svg.innerHTML=paths[kind];return svg;
  }
  let groups=[], active, busy=false, off=false, selected='#00c4be',syncRings=false;
  const buttons=[];
  function lock(flag){
    busy=$('controls').disabled=$('refresh').disabled=flag;
    for(const id of ['solid','route','apply','white'])$(id).disabled=flag;
  }
  const writable=()=>groups.filter(g=>!g.preview&&g.kind!=='memory'&&g.items[0].device.controllable!==false);
  function routeNote(){
    $('summary').textContent=$('route').value==='signal'
      ?'Opens SignalRGB on this computer. Includes linked memory and replaces the active effect.'
      :'One static update to '+writable().map(g=>g.name).join(', ')+'. Detected-only lights are skipped.';
  }
  async function applySolid(color){
    if(busy||$('quick').hidden||!/^#[0-9a-f]{6}$/i.test(color))return;
    const signal=$('route').value==='signal';
    const devices=writable();
    if(!signal&&(!devices.length||!confirm(`Apply ${color.toUpperCase()} to ${devices.map(g=>g.name).join(', ')}? Close other RGB apps first.`)))return;
    lock(true);$('solid').value=color;$('summary').textContent='Applying…';
    try{
      await window.fanStudio.stop();
      if(signal){
        // Hand off once to the registered app, never write to its controllers in parallel.
        const link=document.createElement('a');
        link.href=`signalrgb://effect/apply/Solid%20Color?color=${encodeURIComponent(color)}&breathe=false&speed=0&-silentlaunch-`;
        link.click();
        $('summary').textContent=`Requested ${color.toUpperCase()} via SignalRGB. Allow the app to open if prompted.`;
        return;
      }
      const failed=[];
      for(const group of devices){
        const device=group.items[0].device.id;
        try{
          const result=await api('/api/lighting',{method:'POST',body:JSON.stringify({device,zone:-1,color})});
          if(!result?.ok){failed.push(group.name);continue;}
          for(const row of group.items)row.zone.color=color;
          if(group.kind==='fans')window.fanStudio.setSolid(color);
          if(group===active)showSelection();
        }catch{failed.push(group.name);}
      }
      $('summary').textContent=`Sent ${color.toUpperCase()} to ${devices.length-failed.length} of ${devices.length} groups.`+
        (failed.length?` Failed: ${failed.join(', ')}. If SignalRGB is running, select it above.`:'');
    }finally{lock(false);}
  }
  $('route').onchange=()=>{
    // Older services do not report running RGB apps. Keep the user's choice on those builds.
    try{localStorage.setItem('sentinel.solidRoute',$('route').value);}catch{}
    routeNote();
  };
  $('white').onclick=()=>applySolid('#ffffff');
  $('apply').onclick=()=>applySolid($('solid').value);
  function targets(){return active.items.filter((_,i)=>$('zone').value==='all'||String(i)===$('zone').value);}
  function groupDevices(devices){
    const map=new Map();
    for(const device of devices) for(const zone of device.zones){
      const fan=(device.type===0 && /argb|d_led|addr_led|addressable|digital led/i.test(zone.name)) ||
        (/^fan(?:s|\b|\d)/i.test(zone.name) && ![1,5].includes(device.type));
      const kind=fan?'fans':device.type===1?'memory':device.type===5?'keyboard':'other';
      const id=fan?'fans:'+device.id:kind==='memory'?'memory':device.id;
      const name=fan?'Fans':kind==='memory'?'Memory':device.label||(kind==='keyboard'?'Keyboard':device.name);
      if(!map.has(id)) map.set(id,{id,name,kind,items:[]});
      map.get(id).items.push({device,zone});
    }
    return [...map.values()].sort((a,b)=>Number(b.kind==='fans')-Number(a.kind==='fans'));
  }
  const wheel=$('wheel');
  let drag=null;
  function cursorPosition(hex){
    const [r,g,b]=hex.slice(1).match(/../g).map(v=>parseInt(v,16));
    const peak=Math.max(r,g,b),delta=peak-Math.min(r,g,b);
    const angle=!delta?0:Math.PI/3*(peak===r?(g-b)/delta:peak===g?2+(b-r)/delta:4+(r-g)/delta);
    const radius=peak?delta/peak:0;
    return [radius*Math.sin(angle),-radius*Math.cos(angle)];
  }
  function previewPoint(x,y){
    const saturation=Math.min(1,Math.hypot(x,y));
    const hue=(Math.atan2(x,-y)*3/Math.PI+6)%6;
    selected='#'+[5,3,1].map(n=>{
      const k=(hue+n)%6;
      return Math.round(255*(1-saturation*Math.max(0,Math.min(k,4-k,1)))).toString(16).padStart(2,'0');
    }).join('');
    off=false;renderPreview();$('sample').textContent='Preview';
    $('result').textContent=drag?'Release to apply.':'Press Enter to apply.';
  }
  function pointer(e){
    const rect=wheel.getBoundingClientRect();
    previewPoint(2*(e.clientX-rect.left)/rect.width-1,2*(e.clientY-rect.top)/rect.height-1);
  }
  wheel.onpointerdown=e=>{
    if(busy||drag||e.button!==0)return;
    drag={id:e.pointerId,selected,off};wheel.setPointerCapture(e.pointerId);pointer(e);
  };
  wheel.onpointermove=e=>{if(drag?.id===e.pointerId)pointer(e);};
  wheel.onpointerup=e=>{if(drag?.id!==e.pointerId)return;pointer(e);drag=null;send();};
  wheel.onpointercancel=wheel.onlostpointercapture=e=>{
    if(drag?.id!==e.pointerId)return;
    selected=drag.selected;off=drag.off;drag=null;renderPreview();$('result').textContent='Selection canceled.';
  };
  wheel.onkeydown=e=>{
    if(busy||drag||!['ArrowUp','ArrowDown','ArrowLeft','ArrowRight'].includes(e.key))return;
    e.preventDefault();const [x,y]=cursorPosition(selected),step=e.shiftKey ? .10 : .025;
    previewPoint(x+step*((e.key==='ArrowRight')-(e.key==='ArrowLeft')),y+step*((e.key==='ArrowDown')-(e.key==='ArrowUp')));
  };
  wheel.onclick=e=>{if(!e.detail&&!drag&&!busy){off=false;send();}};
  function renderPreview(){
    const [x,y]=cursorPosition(selected);
    $('cursor').style.left=(50+50*x)+'%';$('cursor').style.top=(50+50*y)+'%';
    const level=Number($('level').value);
    const hex='#'+selected.slice(1).match(/../g).map(c=>Math.round(parseInt(c,16)*level/100).toString(16).padStart(2,'0')).join('');
    $('hero').style.setProperty('--light',off?'var(--ink-3)':hex);
    $('sample').textContent=off?'Off':Object.keys(palette).find(n=>palette[n]===selected)||'Custom color';
    $('percent').textContent=level+'%';$('color').value=selected;
    $('off').textContent=off?'Turn on':'Turn off';
    for(const b of buttons)b.setAttribute('aria-pressed',String(!off&&b.dataset.hex===selected));
    return off?'#000000':hex;
  }
  function showSelection(){
    const rows=targets(), first=rows[0];
    const one = active.items.length>1 && rows.length===1;
    $('name').textContent=active.name;
    $('size').hidden=rows.length!==1||first.zone.min===first.zone.max;
    $('count').min=Math.max(1,first.zone.min);$('count').max=first.zone.max;$('count').value=first.zone.count||'';
    $('model').textContent=[...new Set(rows.map(x=>x.device.name))].join(', ');
    if(active.kind==='fans'){
      const {device,zone}=first;
      const valid=device.type===0 && /^native:[0-9a-f]{24}$/.test(device.id) && device.controllable!==false &&
        rows.every(({zone:z})=>Number.isInteger(z.id)&&z.id>=0&&z.id<3&&z.name==='ARGB_V2_'+(z.id+1)&&
          Number.isInteger(z.count)&&z.count>=1&&z.count<=256) &&
        (rows.length===1||(rows.length===3&&new Set(rows.map(x=>x.zone.id)).size===3));
      const counts=rows.map(x=>x.zone.count),mixed=new Set(counts).size>1;
      const target={name:rows.length===1?zone.name+' · '+zone.count+' LEDs':'Linked · '+rows.length+' headers',
        device:valid&&(!mixed||syncRings)?device.id:null,zone:rows.length===1?zone.id:-1,
        count:valid?Math.max(...counts):48};
      if(mixed&&!syncRings)target.note='Update the lighting service to link different LED counts, or choose one connection.';
      $('off').hidden=!valid;$('expert').hidden=!valid||$('size').hidden;
      $('result').textContent='';off=false;$('off').textContent='Turn off';
      window.fanStudio.select(target,color=>send(false,color));return;
    }
    const common=first.zone.color && rows.every(x=>x.zone.color===first.zone.color && x.device.mode==='Direct');
    off=common&&first.zone.color==='#000000';
    if(common&&!off){
      const channels=first.zone.color.slice(1).match(/../g).map(v=>parseInt(v,16)),peak=Math.max(...channels);
      $('level').value=Math.max(1,Math.round(100*peak/255));
      selected='#'+channels.map(v=>Math.round(255*v/peak).toString(16).padStart(2,'0')).join('');
    }
    renderPreview();
    if(!common){$('sample').textContent='Choose a color';$('hero').style.setProperty('--light','var(--ink-3)');}
    $('caption').textContent=active.kind==='keyboard'?'The keyboard must already be in Direct mode.':active.kind==='other'?'Controls only the RGB strip plugged into LED_C, not the fan lights.':active.kind==='fans'?(one?'Only this connection will change.':'One color across all fan connections, including any strips sharing them.'):'Choose a color to apply it immediately.';
    $('result').textContent=common?'Last color sent by this app.':'Ready. No changes made.';
  }
  function choose(group){
    window.fanStudio.stop();
    active=group;$('name').textContent=group.name;$('expert').open=false;
    $('picture').replaceChildren(icon(group.kind,true));
    [...$('targets').children].forEach((b,i)=>b.setAttribute('aria-pressed',String(groups[i]===group)));
    const fan=group.kind==='fans';
    $('zone').hidden=group.items.length<2;
    document.getElementById('fan-studio').hidden=!fan;
    $('result').textContent='';$('expert').hidden=true;
    if(group.preview){
      $('device-note').textContent='Try a lighting pattern without connecting a controller.';
      for(const id of ['actions','off','unavailable'])$(id).hidden=true;
      window.fanStudio.select({name:'Simulated fans',count:48,note:'No supported fan controller found. Preview only.'});return;
    }
    const device=group.items[0].device;
    if(group.kind==='memory'){
      $('actions').hidden=true;$('off').hidden=true;$('expert').hidden=true;
      $('zone').hidden=true;document.getElementById('fan-studio').hidden=true;
      $('device-note').textContent='Detected RGB memory · Read-only in stable PC Sentinel. Supported kits can be controlled in native 4 Alpha.';
      $('unavailable').hidden=false;$('unavailable').replaceChildren();
      const list=document.createElement('ul');
      group.items.forEach(({device:item},i)=>{
        const row=document.createElement('li');
        row.textContent=`Memory ${i+1} · ${item.model||item.name}`;list.append(row);
      });
      $('unavailable').append(list);return;
    }
    const supported=device.controllable!==false;
    $('actions').hidden=!supported||fan;$('off').hidden=!supported;
    $('expert').hidden=!supported||fan;
    $('device-note').textContent=[device.name,device.model,!fan&&device.type===0?'LED_C · 12 V RGB header':''].filter(Boolean).join(' · ');
    $('unavailable').hidden=supported;
    if(!supported){$('zone').hidden=true;document.getElementById('fan-studio').hidden=true;$('unavailable').textContent=device.reason||'Lighting control unavailable for this model.';return;}
    const options=group.items.map(({zone},i)=>new Option(zone.name,i));
    if(options.length>1) options.unshift(new Option('All connections','all'));
    $('zone').replaceChildren(...options);showSelection();
  }
  async function load(){
    if(busy)return;lock(true);$('controls').hidden=$('quick').hidden=true;$('status').textContent='Looking for lights…';
    try{
      await window.fanStudio.stop();
      const data=await api('/api/lighting').catch(()=>({error:'Controller unavailable. Try Refresh.'}));
      syncRings=data.sync_rings===true;groups=groupDevices(data.devices||[]);
      const connected=groups.filter(g=>g.items[0].device.controllable!==false).length;
      const detected=groups.length-connected;
      if(!groups.some(g=>g.kind==='fans'))groups.unshift({id:'preview',kind:'fans',name:'Fans',items:[],preview:true});
      $('targets').replaceChildren(...groups.map(g=>{
        const button=document.createElement('button'),device=g.items[0]?.device;
        const title=document.createElement('span'),detail=document.createElement('small');
        button.type='button';title.textContent=g.name;detail.textContent=g.preview?'Preview only':g.kind==='fans'?g.items.length+' ARGB connections':g.kind==='memory'?g.items.length+' RGB sticks':device.name;
        if(device?.controllable===false)detail.textContent+=' · Detected only';
        title.append(detail);button.append(icon(g.kind),title);button.onclick=()=>choose(g);return button;
      }));
      choose(groups.find(g=>g.id===active?.id)||groups[0]);$('controls').hidden=false;
      const others=Array.isArray(data.other_tools)?data.other_tools.filter(x=>typeof x==='string'):[];
      let signal=others.includes('SignalRGB');
      if(!Array.isArray(data.other_tools)){
        try{signal=localStorage.getItem('sentinel.solidRoute')==='signal';}catch{}
      }
      const direct=writable().length>0;
      $('quick').hidden=!!data.preview||(!direct&&!signal);
      $('route').options[0].disabled=!direct;
      $('route').value=signal||!direct?'signal':'direct';
      routeNote();
      const hold=others.length?` · ${others.join(' and ')} running. Close other RGB apps before using direct controls.`:'';
      $('status').textContent=(data.error||`${connected} controllable${detected?' · '+detected+' detected only':''}`)+hold;
    }catch{ $('status').textContent='Unable to find lights. Select Refresh to try again.';$('help').open=true; }
    finally{lock(false);}
  }
  async function send(resize=false,override=null){
    if(busy||!active||active.preview||active.items[0].device.controllable===false)return;
    const rows=targets(),color=override||renderPreview();
    if(resize && (rows.length!==1 || !$('count').value || !$('count').reportValidity()))return;
    const enabled=rows.filter(x=>resize||x.zone.count>0);
    if(!enabled.length){$('result').textContent='No lights configured. Open Advanced settings to set the length.';return;}
    lock(true);$('result').textContent='Applying…';
    try{
      await window.fanStudio?.stop();
      const {device,zone}=enabled[0];
      const body={device:device.id,zone:enabled.length===device.zones.length?-1:zone.id,color};
      if(resize)body.count=$('count').valueAsNumber;
      const result=await api('/api/lighting',{method:'POST',body:JSON.stringify(body)});
      if(!result.ok){$('result').textContent=result.error||'Could not change your lights. Try Refresh.';return;}
      for(const row of enabled)row.zone.color=color;
      if(resize){zone.count=body.count;showSelection();}
      $('result').textContent=`Color sent to ${rows.length===1?zone.name:active.name}.`;
    }catch{ $('result').textContent='Could not change the lights. Refresh to try again.'; }
    finally{lock(false);}
  }
  for(const [name,hex] of Object.entries(palette)){
    const b=document.createElement('button');b.dataset.hex=hex;b.title=name;b.setAttribute('aria-label',name);b.style.setProperty('--swatch',hex);
    b.onclick=()=>{selected=hex;off=false;send();};buttons.push(b);$('swatches').append(b);
  }
  const custom=document.createElement('label');custom.id='rgb-custom';custom.title='Custom color';
  custom.innerHTML='<input id="rgb-color" type="color" aria-label="Custom color">';$('swatches').append(custom);
  $('color').onchange=()=>{selected=$('color').value;off=false;send();};
  $('level').oninput=()=>{off=false;renderPreview();};$('level').onchange=()=>send();
  $('off').onclick=()=>{if(active.kind==='fans')return send(false,'#000000');off=!off;send();};$('zone').onchange=showSelection;
  $('resize').onclick=()=>send(true,active.kind==='fans'?window.fanStudio.solid():null);$('refresh').onclick=window.loadLighting=load;
})();
