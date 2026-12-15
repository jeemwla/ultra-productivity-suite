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
      g.x.length>=2 && g.x.length<=12 && g.x.every((v,i)=>Number.isFinite(v)&&v>=0&&v<=10000&&(!i||v>g.x[i-1])) &&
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
  if(typeof module!=='undefined')module.exports={valid,catalog,target};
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
  const x=v=>44+400*(Math.max(current.x[0],Math.min(current.x.at(-1),v))-current.x[0])/(current.x.at(-1)-current.x[0]);
  const y=v=>160-v*1.4;
  function plot(){
    const points=current.x.map((v,i)=>`${x(v)},${y(current.y[i])}`).join(' ');
    const svg=$('plot');
    svg.innerHTML=`${[0,25,50,75,100].map(n=>`<path d="M44 ${y(n)}H444" stroke="var(--line-strong)"/><text x="37" y="${y(n)+4}" text-anchor="end">${n}%</text>`).join('')}
      <polyline points="${points}" fill="none" stroke="var(--accent)" stroke-width="3"/>
      ${current.x.map((v,i)=>`<circle cx="${x(v)}" cy="${y(current.y[i])}" r="4" fill="var(--accent)"/>`).join('')}
      <text x="44" y="184">${current.x[0]} ${current.unit}</text><text x="444" y="184" text-anchor="end">${current.x.at(-1)} ${current.unit}</text>
      <circle id="fg-dot" r="6" fill="var(--good)" stroke="var(--surface)" stroke-width="2"/>`;
    refresh();
  }
  function editPoints(){
    $('points').replaceChildren();
    current.x.forEach((v,i)=>{
      const row=document.createElement('div');row.className='fg-point';
      const input=document.createElement('input'),slider=document.createElement('input'),out=document.createElement('output');
      input.type='number';input.value=v;input.min=0;input.max=current.unit==='%'?100:10000;input.setAttribute('aria-label',`Point ${i+1}, ${current.unit}`);
      slider.type='range';slider.min=0;slider.max=100;slider.value=current.y[i];slider.setAttribute('aria-label',`Fan setting at point ${i+1}`);
      out.textContent=current.y[i]+'%';
      input.onchange=()=>{
        const values=current.x.slice();values[i]=input.valueAsNumber;
        if(!input.checkValidity()||!valid({...current,x:values})){input.value=current.x[i];$('status').textContent='Keep readings in increasing order.';return;}
        current.x=values;save();plot();
      };
      slider.oninput=()=>{
        const val=Number(slider.value);
        current.y=current.y.map((p,j)=>j<i?Math.min(p,val):j>i?Math.max(p,val):val);
        [...$('points').children].forEach((r,j)=>{r.lastChild.textContent=current.y[j]+'%';r.querySelector('[type=range]').value=current.y[j];});
        plot();
      };
      slider.onchange=save;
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
    current=g||null;$('editor').hidden=!current;$('pick').hidden=!current;$('empty').hidden=!!current;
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
    if(s.unit!==current.unit)current.x=scales[s.unit].slice();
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
