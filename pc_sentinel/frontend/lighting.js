// Each color gesture is a single operation. No frame loop, polling or hardware writes on load.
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
  let groups=[], active, busy=false, off=false, selected='#00c4be';
  const buttons=[];
  function lock(flag){busy=$('controls').disabled=$('refresh').disabled=flag;}
  function targets(){return active.items.filter((_,i)=>$('zone').value==='all'||String(i)===$('zone').value);}
  function groupDevices(devices){
    const map=new Map();
    for(const device of devices) for(const zone of device.zones){
      const fan=(device.type===0 && /argb|d_led|addr_led|addressable|digital led/i.test(zone.name)) ||
        (/^fan(?:s|\b|\d)/i.test(zone.name) && ![1,5].includes(device.type));
      const kind=fan?'fans':device.type===1?'memory':device.type===5?'keyboard':'other';
      const id=fan||kind==='memory'?kind:device.id;
      const name=fan?'All fans':kind==='memory'?'Memory':kind==='keyboard'?'Keyboard':device.type===0?'Motherboard':device.name;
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
    $('name').textContent=one ? first.zone.name : active.name;
    $('together').hidden=!one;
    $('size').hidden=rows.length!==1||first.zone.min===first.zone.max;
    $('count').min=Math.max(1,first.zone.min);$('count').max=first.zone.max;$('count').value=first.zone.count||'';
    $('model').textContent=[...new Set(rows.map(x=>x.device.name))].join(', ');
    const common=first.zone.color && rows.every(x=>x.zone.color===first.zone.color && x.device.mode==='Direct');
    off=common&&first.zone.color==='#000000';
    if(common&&!off){
      const channels=first.zone.color.slice(1).match(/../g).map(v=>parseInt(v,16)),peak=Math.max(...channels);
      $('level').value=Math.max(1,Math.round(100*peak/255));
      selected='#'+channels.map(v=>Math.round(255*v/peak).toString(16).padStart(2,'0')).join('');
    }
    renderPreview();
    if(!common){$('sample').textContent='Choose a color';$('hero').style.setProperty('--light','var(--ink-3)');}
    $('caption').textContent=active.kind==='fans'?(one?'Only this connection will change.':'One color across all fan connections, including any strips sharing them.'):'Choose a color to apply it immediately.';
    $('result').textContent=common?'Current color reported by OpenRGB.':'Ready. No changes made.';
  }
  function choose(group){
    active=group;$('name').textContent=group.name;$('expert').open=false;
    $('picture').replaceChildren(icon(group.kind,true));
    [...$('targets').children].forEach((b,i)=>b.setAttribute('aria-pressed',String(groups[i]===group)));
    const options=group.items.map(({zone,device},i)=>new Option(`${device.name} · ${zone.name} (${i+1})`,i));
    if(options.length>1) options.unshift(new Option('All together','all'));
    $('zone').replaceChildren(...options);showSelection();
  }
  async function load(){
    if(busy)return;lock(true);$('controls').hidden=true;$('status').textContent='Looking for lights…';
    try{
      const data=await api('/api/lighting');groups=groupDevices(data.devices||[]);
      if(!groups.length)throw new Error();
      $('targets').replaceChildren(...groups.map(g=>{
        const button=document.createElement('button');button.type='button';button.append(icon(g.kind),document.createTextNode(g.name));button.onclick=()=>choose(g);return button;
      }));
      choose(groups.find(g=>g.id===active?.id)||groups[0]);$('controls').hidden=false;
      $('status').textContent='Connected to OpenRGB';
    }catch{ $('status').textContent='No lights found. Start the OpenRGB SDK server, then select Refresh.';$('help').open=true; }
    finally{lock(false);}
  }
  async function send(resize=false){
    if(busy||!active)return;
    const rows=targets(),color=renderPreview();
    if(resize && (rows.length!==1 || !$('count').value || !$('count').reportValidity()))return;
    const enabled=rows.filter(x=>resize||x.zone.count>0);
    if(!enabled.length){$('result').textContent='No lights configured. Open Advanced settings to set the length.';return;}
    lock(true);$('result').textContent='Applying…';let sent=0;
    try{
      for(const {device,zone} of enabled){
        const body={device:device.id,zone:zone.id,color};if(resize)body.count=$('count').valueAsNumber;
        const r=await api('/api/lighting',{method:'POST',body:JSON.stringify(body)});
        if(!r.ok)throw new Error();sent++;
      }
      const data=await api('/api/lighting');
      const verified=enabled.every(({device,zone})=>{
        const fresh=data.devices.find(d=>d.id===device.id),z=fresh?.zones.find(v=>v.id===zone.id);
        if(!z)return false;Object.assign(zone,z);device.mode=fresh.mode;
        return fresh.mode==='Direct'&&z.color===color;
      });
      $('result').textContent=verified?'Color confirmed by OpenRGB.':'Sent, but the controller did not confirm. Check your lights.';
      if(enabled.length<rows.length)$('result').textContent+=' Some connections have no lights configured.';
    }catch{ $('result').textContent=(sent?'Only some changes were confirmed. ':'Could not confirm the change. ')+'Refresh to check your lights.'; }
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
  $('off').onclick=()=>{off=!off;send();};$('zone').onchange=showSelection;
  $('together').onclick=()=>choose(active);
  $('resize').onclick=()=>send(true);$('refresh').onclick=window.loadLighting=load;
})();
