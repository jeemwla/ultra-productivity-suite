/* Read-only simulation driven by the Cooling page's existing snapshots. */
(function(root){
  'use strict';
  const temps = [30,45,60,75,90];
  const presets = {
    Quiet: [15,20,35,60,100],
    Balanced: [25,35,50,75,100],
    Performance: [40,55,75,95,100]
  };
  const sources = {cpu:'CPU', gpu:'GPU', max:'Whichever is hotter'};
  const within = (n,min,max) => Number.isFinite(n) && n >= min && n <= max;
  function settings(saved,fan){
    const points = saved?.points;
    if (typeof saved?.source === 'string' && Object.hasOwn(sources,saved.source) &&
        Number.isInteger(saved.band) && within(saved.band,0,10) &&
        Array.isArray(points) && points.length === temps.length &&
        points.every((p,i) => Number.isInteger(p) && within(p,i ? points[i-1] : 0,100))) {
      return {points:points.slice(), source:saved.source, band:saved.band};
    }
    return {points:presets.Balanced.slice(), source:fan.curve === 'gpu' ? 'gpu' : 'cpu', band:3};
  }
  function rangeLabel(rows,field,max,unit){
    const values=rows.map(f=>f[field]).filter(n=>within(n,0,max)).map(n=>Math.round(n));
    if (!values.length) return 'Unavailable';
    const low=Math.min(...values), high=Math.max(...values);
    return (low===high ? String(low) : `${low}–${high}`)+unit;
  }
  function duty(points,temp){
    if (temp <= temps[0]) return points[0];
    for (let i=1; i<temps.length; i++) {
      if (temp <= temps[i]) {
        const fraction = (temp-temps[i-1])/(temps[i]-temps[i-1]);
        return points[i-1] + fraction*(points[i]-points[i-1]);
      }
    }
    return points[points.length-1];
  }
  function simulate(config,summary,previous){
    const cpu = summary?.cpu_temp, gpu = summary?.gpu_temp;
    const valid = t => within(t,0,150);
    if ((config.source !== 'gpu' && !valid(cpu)) || (config.source !== 'cpu' && !valid(gpu))) return null;
    const temp = config.source === 'cpu' ? cpu : config.source === 'gpu' ? gpu : Math.max(cpu,gpu);
    // Follow rises immediately; on cooling, trail by at most the chosen band.
    const effective = Math.max(temp,Math.min(previous ?? temp,temp+config.band));
    return {temp,effective,target:Math.round(duty(config.points,effective))};
  }
  const x = t => 45 + (Math.max(30,Math.min(90,t))-30)*7;
  const y = pct => 170 - 1.55*pct;
  function chart(points){
    const coords = points.map((p,i)=>`${x(temps[i])},${y(p)}`).join(' ');
    return `<svg viewBox="0 0 492 204" aria-hidden="true" style="width:100%;display:block;font:13px var(--font);fill:var(--ink-2)">
      ${[0,25,50,75,100].map(p=>`<path d="M45 ${y(p)}H465" stroke="var(--line)"/><text x="37" y="${y(p)+4}" text-anchor="end">${p}%</text>`).join('')}
      <polygon points="45,170 ${coords} 465,170" fill="var(--series)" opacity=".1"/>
      <polyline points="${coords}" fill="none" stroke="var(--series)" stroke-width="3" stroke-linejoin="round"/>
      ${temps.map((t,i)=>`<circle cx="${x(t)}" cy="${y(points[i])}" r="4" fill="var(--surface)" stroke="var(--series)" stroke-width="2"/><text x="${x(t)}" y="192" text-anchor="middle">${t}°C</text>`).join('')}
      <g class="fc-marker" visibility="hidden" stroke="var(--series-2)"><path d="M0 0V170" stroke-dasharray="4 4"/><circle r="6" fill="var(--series-2)" stroke="var(--surface)" stroke-width="2"/></g>
    </svg>`;
  }
  function mount(host){
    host.innerHTML = `<style>
      #fan-curves .fc{margin-top:14px;font-size:13px;font-variant-numeric:tabular-nums}
      .fc .fc-body{display:grid;gap:14px}
      .fc .fc-options,.fc .fc-stats,.fc .fc-presets{display:flex;flex-wrap:wrap;gap:8px 12px}
      .fc .fc-options label,.fc .fc-stats div{flex:1 1 135px;min-width:0}
      .fc select,.fc input{display:block;width:100%;accent-color:var(--accent);margin-top:4px}
      .fc .fc-stats{padding:12px;background:var(--surface-2);border-radius:12px}
      .fc .fc-stats strong{display:block;font-size:20px;color:var(--ink)}
      .fc .fc-stats .fc-target{color:var(--series)}
      .fc .fc-stats,.fc .fc-hint,.fc label{color:var(--ink-2)}
      .fc .fc-design{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,325px),1fr));align-items:center;gap:16px}
      .fc .fc-presets{gap:5px;margin-bottom:10px}
      .fc .fc-scope{flex:1 1 170px;color:var(--ink-2)}.fc .fc-link{flex:0 0 auto}.fc [hidden]{display:none!important}
      .fc button{flex:auto;background:var(--surface);border:1px solid var(--line-strong);border-radius:9px;padding:6px;cursor:pointer}
      .fc button[aria-pressed=true]{background:var(--accent-soft);border-color:var(--accent);font-weight:600}
      .fc .fc-row{display:grid;grid-template-columns:44px 1fr 42px;gap:8px;align-items:center;min-height:30px}
      .fc .fc-row input{margin:0;min-width:0;cursor:pointer}
      .fc output{text-align:right;color:var(--ink);font-weight:600}
    </style><section class="card fc"><div class="ch"><h2>Fan curves</h2><span class="fc-hint">Preview only · Your fans will not change speed</span></div>
    <div class="cb"><div class="fc-empty">Waiting for live fan data. Saved curves stay on this device.</div>
    <div class="fc-body" hidden>
      <div class="fc-options">
        <label>Fan<select class="fc-fan"></select></label>
        <label>Follow the temperature of<select class="fc-source">${Object.entries(sources).map(([k,v])=>`<option value="${k}">${v}</option>`).join('')}</select></label>
        <label>Wait for a drop of<select class="fc-band">${Array.from({length:11},(_,i)=>`<option value="${i}">${i ? i+' °C' : 'Off'}</option>`).join('')}</select></label>
      </div>
      <div class="fc-hint">A small drop in temperature can make fans speed up and slow down repeatedly. Choose how far the temperature should fall before slowing down.</div>
      <div class="fc-options"><span class="fc-scope"></span><button type="button" class="fc-link" hidden>Follow all fans</button></div>
      <div class="fc-stats"><div>Temperature now<strong class="fc-temp"></strong></div><div>Preview setting<strong class="fc-target"></strong></div><div>Current fan setting<strong class="fc-duty"></strong></div><div>Actual speed<strong class="fc-rpm"></strong></div></div>
      <div class="fc-design"><div><div class="fc-plot"></div><div class="fc-live"></div></div>
        <div><div class="fc-presets">${Object.keys(presets).map(name=>`<button type="button">${name}</button>`).join('')}</div>
          ${temps.map(t=>`<label class="fc-row">${t} °C<input type="range" min="0" max="100" aria-label="Preview setting at ${t} °C"><output></output></label>`).join('')}
          <div class="fc-hint">Choose how hard the fans would run at each temperature. Higher settings usually mean more cooling and more noise.</div>
        </div>
      </div>
      <div class="fc-hint">The percentage is the setting sent to the fan, not its speed. RPM means revolutions per minute. A range shows the lowest and highest readings. <span class="fc-save" role="status"></span></div>
    </div></div></section>`;
    const el = name => host.querySelector('.fc-'+name);
    const picker = el('fan'), source = el('source'), band = el('band');
    const sliders = host.querySelectorAll('input'), outputs = host.querySelectorAll('output');
    const buttons = host.querySelectorAll('.fc-presets button');
    const profiles = new Map();
    let fans, summary, key, config, previous, menu;
    const ALL = ':group';
    const storageKey = id => 'sentinel.fanCurve.v1:'+id;
    function readProfile(id){
      if (profiles.has(id)) return profiles.get(id);
      let saved=null, status='';
      try { saved=JSON.parse(root.localStorage.getItem(storageKey(id))); }
      catch {status='Storage unavailable.';}
      const profile={config:saved||id===ALL ? settings(saved,fans.get(id)||{}) : null,status};
      profiles.set(id,profile);return profile;
    }
    function refresh(){
      const shared=key===ALL;
      const rows=shared?[...fans.values()]:[fans.get(key)];
      const isolated=[...fans.keys()].filter(id=>readProfile(id).config).length;
      const linked=!shared&&!readProfile(key).config;
      el('scope').textContent=shared ? `${fans.size-isolated} of ${fans.size} fans share these settings. ${isolated?'Other fans keep their own settings.':''}` : linked?'Following All fans. Editing creates an individual curve.':'This fan has its own settings.';
      el('link').hidden=shared ? isolated===0 : linked;
      el('link').textContent=shared?'Link all fans':'Follow all fans';
      const live = simulate(config,summary,previous);
      previous = live?.effective;
      el('temp').textContent = live ? live.temp.toFixed(1)+' °C' : '—';
      el('target').textContent = live ? live.target+'%' : '—';
      el('duty').textContent = rangeLabel(rows,'duty_pct',100,'%');
      el('rpm').textContent = rangeLabel(rows,'rpm',Number.MAX_SAFE_INTEGER,' RPM');
      const marker = el('marker');
      marker.setAttribute('visibility',live ? 'visible' : 'hidden');
      if (live) {
        marker.setAttribute('transform',`translate(${x(live.effective)} 0)`);
        marker.querySelector('circle').setAttribute('cy',y(live.target));
        el('live').textContent = `Preview: ${live.effective.toFixed(1)} °C → ${live.target}%`;
      } else {
        el('live').textContent = config.source === 'max' ? 'Paused: Both processor and graphics temperatures are needed.' : `Paused: ${sources[config.source]} temperature unavailable.`;
      }
    }
    function draw(){
      source.value = config.source;
      band.value = config.band;
      buttons.forEach(b=>b.setAttribute('aria-pressed',presets[b.textContent].every((p,i)=>p===config.points[i])));
      sliders.forEach((s,i)=>{
        s.value = config.points[i];
        s.setAttribute('aria-valuetext',s.value+'%');
        outputs[i].value = s.value+'%';
      });
      el('plot').innerHTML = chart(config.points);
      refresh();
    }
    function select(){
      key = picker.value;
      previous = undefined;
      const profile=readProfile(key);
      config=structuredClone(profile.config || readProfile(ALL).config);
      el('save').textContent=profile.status;
      draw();
    }
    function edit(){
      const profile=readProfile(key);
      profile.config=structuredClone(config);
      try {
        root.localStorage.setItem(storageKey(key),JSON.stringify(config));
        profile.status='Preview saved on this PC.';
      } catch {profile.status='Storage unavailable. Changes last only for this session.';}
      el('save').textContent=profile.status;
      draw();
    }
    el('link').onclick=()=>{
      const ids=key===ALL?[...fans.keys()].filter(id=>readProfile(id).config):[key];
      if(!ids.length||!root.confirm('Use the All fans settings instead? This replaces your separate previews.'))return;
      for(const id of ids){
        const profile=readProfile(id);profile.config=null;profile.status='';
        try{root.localStorage.removeItem(storageKey(id));}catch{profile.status='Linked for this session only.';}
      }
      select();
    };
    picker.onchange = select;
    source.onchange = ()=>{ config.source = source.value; previous = undefined; edit(); };
    band.onchange = ()=>{ config.band = Number(band.value); previous = undefined; edit(); };
    buttons.forEach(b=>b.onclick = ()=>{ config.points = presets[b.textContent].slice(); edit(); });
    sliders.forEach((s,i)=>s.oninput = ()=>{
      const value = Number(s.value);
      config.points = config.points.map((p,j)=>j<i ? Math.min(p,value) : j>i ? Math.max(p,value) : value);
      edit();
    });
    return hardware => {
      const rows = hardware?.cooling?.fans;
      fans = new Map();
      if (hardware?.live && hardware.cooling?.has_fan_data !== false && Array.isArray(rows)) {
        for (const fan of rows) {
          const id = fan?.key || fan?.id;
          if (typeof id === 'string' && id.trim()) fans.set(id,fan);
        }
      }
      el('empty').hidden = !!fans.size;
      el('body').hidden = !fans.size;
      if (!fans.size) { previous = undefined; return; }
      summary = hardware.summary;
      const options = Array.from(fans,([id,f])=>[id,f.name || f.sensor_name || id]);
      const signature = JSON.stringify(options);
      if (menu !== signature) {
        menu = signature;
        picker.replaceChildren(new Option('All fans',ALL),...options.map(([id,name])=>new Option(name,id)));
        if (fans.has(key)) picker.value = key;
      }
      if (key !== picker.value) select();
      else refresh();
    };
  }
  let host,update;
  function render(hardware){
    const node = root.document.getElementById('fan-curves');
    if (!node) return;
    if (node !== host || !node.firstElementChild) { host = node; update = mount(node); }
    update(hardware);
  }
  if (typeof module !== 'undefined' && module.exports) module.exports = {settings,duty,simulate,presets,rangeLabel};
  if (root) root.FanCurves = {render};
})(typeof window === 'undefined' ? null : window);
