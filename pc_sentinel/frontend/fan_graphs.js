// Reusable fan response graphs. They calculate preview targets, never write to a controller.
(function(root){
  'use strict';
  const key='sentinel.fanGraphs.v1';
  const units={Temperature:'°C',Power:'W',Load:'%'};
  const scales={'°C':[30,45,60,75,90], W:[0,50,100,150,200], '%':[0,25,50,75,100]};
  function catalog(hw){
    const map=new Map(), summary=hw.summary||{};
    function add(id,name,unit,reading){
      const value=hw.live&&!hw.stale&&Number.isFinite(reading)?reading:null;
      map.set(id,{name,unit,value});
    }
    add('cpu','Processor temperature','°C',summary.cpu_temp);
    add('gpu','Graphics temperature','°C',summary.gpu_temp);
    add('max','Hotter of processor and graphics','°C',[summary.cpu_temp,summary.gpu_temp].every(Number.isFinite)?Math.max(summary.cpu_temp,summary.gpu_temp):null);
    for(const part of hw.groups||[])for(const sensor of part.sensors||[]){
      if(!Object.hasOwn(units,sensor.type)||!sensor.id)continue;
      const unit=units[sensor.type];
      add(sensor.id,`${part.name} · ${sensor.name}`,unit,sensor.value);
    }
    return map;
  }
  function valid(g){
    return g && typeof g.id==='string' && typeof g.name==='string' && typeof g.source==='string' &&
      Object.hasOwn(scales,g.unit) && Array.isArray(g.x) && Array.isArray(g.y) && g.x.length===g.y.length &&
      g.x.length>=2 && g.x.length<=32 && g.x.every((v,i)=>Number.isFinite(v)&&v>=0&&v<=10000&&(!i||v>g.x[i-1])) &&
      g.y.every((v,i)=>Number.isFinite(v)&&v>=0&&v<=100&&(!i||v>=g.y[i-1]));
  }
  function target(g,sensors){
    if(!valid(g))return null;
    const s=sensors.get(g.source);
    if(!s||s.unit!==g.unit||!Number.isFinite(s.value))return null;
    if(s.value<=g.x[0])return g.y[0];
    for(let i=1;i<g.x.length;i++)if(s.value<=g.x[i]){
      const t=(s.value-g.x[i-1])/(g.x[i]-g.x[i-1]);
      return Math.round(g.y[i-1]+(g.y[i]-g.y[i-1])*t);
    }
    return g.y.at(-1);
  }
  const clamp=(v,low,high)=>Math.max(low,Math.min(high,v));
  const round=v=>Math.round(v*10)/10;
  const domain=g=>Math.max(g.unit==='W'?200:100,g.x.at(-1));
  // Keep adjacent sensor readings distinct and don't silently move other handles.
  function movePoint(g,i,value,speed,limit){
    const lo=i?round(g.x[i-1]+0.1):0,hi=i+1<g.x.length?round(g.x[i+1]-0.1):limit;
    g.x[i]=clamp(round(value),lo,hi);
    g.y[i]=clamp(Math.round(speed),g.y[i-1]??0,g.y[i+1]??100);
  }
  function insertPoint(g,value,speed){
    const v=round(value);
    if(g.x.length>=32||g.x.some(n=>Math.abs(v-n)<0.09999))return -1;
    const i=g.x.filter(n=>n<v).length;
    g.x.splice(i,0,v);g.y.splice(i,0,clamp(Math.round(speed),g.y[i-1]??0,g.y[i]??100));
    return i;
  }
  if(typeof module!=='undefined')module.exports={valid,catalog,target,domain,movePoint,insertPoint};
  if(!root)return;
  const $=name=>document.getElementById('fg-'+name);
  let graphs=[],links=new Map(),current=null,sensors=new Map(),fans=[],lastSignature='';
  try{
    const data=JSON.parse(localStorage.getItem(key)||'{}');
    graphs=(data.graphs||[]).filter(valid);links=new Map(data.links||[]);
  }catch{graphs=[];links=new Map();}
  const find=id=>graphs.find(g=>g.id===id);
  const fanId=f=>f.id||f.key;
  const fanName=f=>store.get('fanNames',{})[f.key]||f.name;
  const label=g=>sensors.get(g.source)?.name||'Sensor unavailable';
  function save(){
    try{localStorage.setItem(key,JSON.stringify({graphs,links:[...links]}));$('status').textContent='Saved on this PC.';}
    catch{$('status').textContent='Storage unavailable. Changes are temporary.';}
  }
  function valueText(g){
    const val=target(g,sensors);
    if(val==null)return 'Paused · no live reading';
    return `${Number(sensors.get(g.source).value.toFixed(1))} ${g.unit} → ${val}%`;
  }
  function showFans(){
    const host=$('fans');host.replaceChildren();
    for(const f of fans){
      const id=fanId(f),row=document.createElement('label'),check=document.createElement('input');
      check.type='checkbox';check.checked=links.get(id)===current.id;
      const other=find(links.get(id));
      row.append(check,document.createTextNode(fanName(f)+(other&&!check.checked?` · ${other.name}`:'')));
      check.onchange=()=>{if(check.checked)links.set(id,current.id);else links.delete(id);save();showFans();refresh();};
      host.append(row);
    }
    if(!fans.length)host.textContent='Waiting for live fan readings.';
    $('all').disabled=!fans.length;
  }
  function sources(){
    const select=$('source');select.replaceChildren();
    for(const [title,unit] of [['Temperature','°C'],['Power draw','W'],['Usage','%']]){
      const group=document.createElement('optgroup');group.label=title;
      for(const [id,s] of sensors)if(s.unit===unit)group.append(new Option(`${s.name} (${unit})`,id));
      if(group.children.length)select.append(group);
    }
    if(!sensors.has(current.source))select.add(new Option('Sensor unavailable · choose a replacement',current.source));
    select.value=current.source;
  }
  let picked=-1,drag=null,history=[],limit=100;
  const svg=$('plot'),x=v=>44+400*clamp(v/limit,0,1),y=v=>160-v*1.4;
  const snapshot=()=>({x:current.x.slice(),y:current.y.slice(),picked});
  function commit(before){
    if(before.x.join()!==current.x.join()||before.y.join()!==current.y.join()){
      history.push(before);if(history.length>30)history.shift();save();
    }
    $('undo').disabled=!history.length;
  }
  function pointLabel(){
    const has=picked>=0 && picked<current.x.length;
    $('value').textContent=has?`Point ${picked+1} · ${current.x[picked]} ${current.unit} → ${current.y[picked]}%`:`${current.x.length} points · ${current.unit}`;
    $('minus').disabled=!has||current.x.length<=2;
    $('undo').disabled=!history.length;
  }
  function plot(){
    if(!drag)limit=domain(current);
    svg.innerHTML=`${[0,25,50,75,100].map(n=>`<path d="M44 ${y(n)}H444" stroke="var(--line-strong)"/><text x="37" y="${y(n)+3}" text-anchor="end">${n}%</text>`).join('')}
      ${[0,1,2,3,4].map(n=>`<path d="M${44+n*100} 20V160" stroke="var(--line)"/><text x="${44+n*100}" y="181" text-anchor="middle">${round(limit*n/4)} ${current.unit}</text>`).join('')}
      <path class="guide"/><polyline fill="none" stroke="var(--accent)" stroke-width="2.6" stroke-linejoin="round"/>
      <circle id="fg-dot" r="5" fill="var(--good)" stroke="var(--surface)" stroke-width="2" pointer-events="none"/>
      ${current.x.map((v,i)=>`<g data-index="${i}"><circle r="10" fill="transparent"/><circle class="handle" r="4.8"/></g>`).join('')}`;
    repaint();
  }
  function repaint(){
    const coords=current.x.map((v,i)=>[x(v),y(current.y[i])]);
    svg.querySelector('polyline').setAttribute('points',[[44,coords[0][1]],...coords,[444,coords.at(-1)[1]]].join(' '));
    svg.querySelectorAll('[data-index]').forEach((node,i)=>{
      node.setAttribute('transform',`translate(${coords[i]})`);node.classList.toggle('picked',i===picked);
    });
    const pos=coords[picked];
    svg.querySelector('.guide').setAttribute('d',pos?`M44 ${pos[1]}H${pos[0]}V160`:'');
    pointLabel();refresh();
  }
  function locationOf(e){
    const p=new DOMPoint(e.clientX,e.clientY).matrixTransform(svg.getScreenCTM().inverse());
    return {px:p.x,py:p.y,v:clamp((p.x-44)/400,0,1)*limit,s:clamp((160-p.y)/1.4,0,100)};
  }
  function nearest(p){
    let index=-1,best=10;
    current.x.forEach((v,i)=>{const distance=Math.hypot(x(v)-p.px,y(current.y[i])-p.py);if(distance<=best){best=distance;index=i;}});
    return index;
  }
  function remove(i){
    if(i<0||drag)return;
    if(current.x.length<=2){$('status').textContent='Keep at least two points.';return;}
    const before=snapshot();current.x.splice(i,1);current.y.splice(i,1);picked=-1;commit(before);editPoints();plot();
  }
  $('minus').onclick=()=>remove(picked);
  $('undo').onclick=()=>{
    if(!history.length||drag)return;
    const old=history.pop();current.x=old.x;current.y=old.y;picked=old.picked;save();editPoints();plot();
  };
  svg.oncontextmenu=e=>{e.preventDefault();if(!drag)remove(nearest(locationOf(e)));};
  svg.onpointerdown=e=>{
    if(!current||drag||e.button!==0||!e.isPrimary)return;
    const p=locationOf(e),before=snapshot();let i=nearest(p);
    if(i<0){
      if(p.px<44||p.px>444||p.py<20||p.py>160)return;
      i=insertPoint(current,p.v,p.s);
      if(i<0){$('status').textContent=current.x.length>=32?'32 points maximum. Remove one first.':'A point already uses that reading. Drag it instead.';return;}
    }
    e.preventDefault();svg.focus({preventScroll:true});picked=i;
    drag={pointer:e.pointerId,before,px:p.px,py:p.py,dx:x(current.x[i])-p.px,dy:y(current.y[i])-p.py};
    svg.setPointerCapture(e.pointerId);svg.classList.add('moving');plot();
  };
  svg.onpointermove=e=>{
    if(!drag||e.pointerId!==drag.pointer)return;
    const p=locationOf(e);
    if(!drag.moved&&Math.hypot(p.px-drag.px,p.py-drag.py)<1)return;
    drag.moved=true;
    movePoint(current,picked,(p.px+drag.dx-44)*limit/400,(160-p.py-drag.dy)/1.4,limit);
    repaint();
  };
  function finishDrag(cancel){
    if(!drag)return;
    const {pointer,before}=drag;drag=null;svg.classList.remove('moving');
    if(svg.hasPointerCapture(pointer))svg.releasePointerCapture(pointer);
    if(cancel){current.x=before.x;current.y=before.y;picked=before.picked;}
    else commit(before);
    editPoints();plot();
  }
  svg.onpointerup=e=>{if(e.pointerId===drag?.pointer)finishDrag(false);};
  svg.onpointercancel=svg.onlostpointercapture=e=>{if(e.pointerId===drag?.pointer)finishDrag(true);};
  svg.onkeydown=e=>{
    if(e.key==='Escape'){finishDrag(true);return;}
    if(drag)return;
    if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='z'){e.preventDefault();$('undo').click();return;}
    if(e.key==='Delete'||e.key==='Backspace'){e.preventDefault();remove(picked);return;}
    if(!['ArrowUp','ArrowDown','ArrowLeft','ArrowRight'].includes(e.key))return;
    e.preventDefault();if(picked<0){picked=0;repaint();return;}
    const before=snapshot(),step=e.shiftKey?1:.1;
    movePoint(current,picked,current.x[picked]+step*((e.key==='ArrowRight')-(e.key==='ArrowLeft')),current.y[picked]+((e.key==='ArrowUp')-(e.key==='ArrowDown')),limit);
    commit(before);editPoints();repaint();
  };
  function editPoints(){
    $('points').replaceChildren();
    current.x.forEach((v,i)=>{
      const row=document.createElement('div');row.className='fg-point';
      const input=document.createElement('input'),slider=document.createElement('input'),out=document.createElement('output');
      input.type='number';input.step='0.1';input.value=v;input.min=0;input.max=current.unit==='%'?100:10000;input.setAttribute('aria-label',`Point ${i+1}, ${current.unit}`);
      slider.type='range';slider.min=0;slider.max=100;slider.value=current.y[i];slider.setAttribute('aria-label',`Fan setting at point ${i+1}`);
      out.textContent=current.y[i]+'%';
      input.onchange=()=>{
        const values=current.x.slice();values[i]=input.valueAsNumber;
        if(!input.checkValidity()||!valid({...current,x:values})){input.value=current.x[i];$('status').textContent='Keep readings in increasing order.';return;}
        const before=snapshot();current.x=values;picked=i;commit(before);plot();
      };
      let prior;
      slider.oninput=()=>{
        prior??=snapshot();picked=i;
        const val=Number(slider.value);
        current.y=current.y.map((p,j)=>j<i?Math.min(p,val):j>i?Math.max(p,val):val);
        [...$('points').children].forEach((r,j)=>{r.lastChild.textContent=current.y[j]+'%';r.querySelector('[type=range]').value=current.y[j];});
        plot();
      };
      slider.onchange=()=>{if(prior)commit(prior);prior=null;};
      row.append(input,document.createTextNode(current.unit),slider,out);$('points').append(row);
    });
  }
  function refresh(){
    document.querySelectorAll('#fans .fan').forEach(row=>{
      const f=fans.find(item=>item.key===row.dataset.key), g=f&&find(links.get(fanId(f)));
      const slot=row.querySelector('.fg-link');if(!slot)return;
      slot.hidden=!g;
      if(g){slot.textContent=`Preview: ${g.name} · ${label(g)} · ${valueText(g)}`;slot.onclick=()=>{select(g);$('card').scrollIntoView({block:'center'});};}
    });
    if(!current)return;
    const dot=$('dot'),value=target(current,sensors);
    $('reading').textContent=valueText(current);
    if(dot){dot.setAttribute('visibility',value==null?'hidden':'visible');if(value!=null){dot.setAttribute('cx',x(sensors.get(current.source).value));dot.setAttribute('cy',y(value));}}
    const assigned=fans.filter(f=>links.get(fanId(f))===current.id);
    $('assigned').textContent=assigned.length?assigned.map(f=>`${fanName(f)}: ${Number.isFinite(f.rpm)?Math.round(f.rpm)+' RPM':'no speed reading'}`).join(' · '):'Choose fans below to preview this graph.';
  }
  function select(g){
    finishDrag(true);history=[];picked=-1;current=g||null;$('editor').hidden=!current;$('pick').hidden=!current;$('empty').hidden=!!current;
    $('pick').replaceChildren(...graphs.map(x=>new Option(x.name,x.id)));
    if(current){$('pick').value=g.id;$('name').value=g.name;sources();showFans();editPoints();plot();}
    else refresh();
  }
  $('new').onclick=()=>{
    let i=graphs.length+1;while(graphs.some(g=>g.name==='Graph '+i))i++;
    const g={id:crypto.randomUUID(),name:'Graph '+i,source:'cpu',unit:'°C',x:scales['°C'].slice(),y:[25,35,50,75,100]};
    graphs.push(g);select(g);save();$('name').select();
  };
  $('pick').onchange=()=>select(find($('pick').value));
  $('name').onchange=()=>{
    const name=$('name').value.trim();
    if(!name||graphs.some(g=>g!==current&&g.name.toLowerCase()===name.toLowerCase())){$('name').value=current.name;$('status').textContent='Use a unique graph name.';return;}
    current.name=name;$('pick').selectedOptions[0].textContent=name;save();refresh();
  };
  $('source').onchange=()=>{
    const id=$('source').value,s=sensors.get(id);if(!s)return;
    finishDrag(true);history=[];picked=-1;
    if(s.unit!==current.unit){
      const factor=(s.unit==='W'?200:100)/domain(current);
      current.x=current.x.map(v=>round(v*factor));
      if(!valid({...current,x:current.x}))current.x=current.x.map((_,i)=>round(i*(s.unit==='W'?200:100)/(current.x.length-1)));
    }
    current.unit=s.unit;current.source=id;save();editPoints();plot();
  };
  $('all').onclick=()=>{for(const f of fans)links.set(fanId(f),current.id);save();showFans();refresh();};
  $('remove').onclick=()=>{
    if(!root.confirm('Delete this graph and unlink its fans? Saved configurations will not change.'))return;
    for(const [id,g] of links)if(g===current.id)links.delete(id);
    graphs=graphs.filter(g=>g!==current);select(graphs[0]);save();
  };
  root.FanGraphs={render(hw){
    sensors=catalog(hw);fans=hw.cooling?.fans||[];
    const signature=JSON.stringify([[...sensors.keys()],fans.map(f=>[fanId(f),fanName(f)])]);
    if(signature!==lastSignature){lastSignature=signature;if(!current)select(graphs[0]);else{sources();showFans();}}
    refresh();
  }};
})(typeof window==='undefined'?null:window);
