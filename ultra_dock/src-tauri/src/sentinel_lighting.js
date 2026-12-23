// Loaded by the Windows Sentinel window, never by the standalone dashboard.
(() => {
  'use strict';
  const endpoint = 'http://sentinellight.localhost/color';
  const $ = id => document.getElementById(id);
  const valid = c => /^#[\da-f]{6}$/i.test(c);
  const hex = values => '#' + values.map(v => Math.round(v).toString(16).padStart(2,'0')).join('');
  const channels = color => color.slice(1).match(/../g).map(v => parseInt(v,16));
  const outputColor = () => hex(channels(color).map(v => v*level/100));
  const presets = {Red:'#ff3939', Orange:'#ff8a24', Gold:'#ffd43b', Green:'#38d996', Teal:'#00c4be', Blue:'#328bff', Violet:'#7565ff', Pink:'#ff65bd', White:'#ffffff'};
  let color = '#ffffff', level = 100, pending = null, sending = null, generation = 0;
  let lastOn = {color,level};

  function status(message, error = false) {
    $('sl-status').textContent = message;
    $('sl-status').style.color = error ? 'var(--bad)' : '';
  }
  // A slow handoff must never accumulate a backlog of stale mouse positions.
  async function transmit(value) {
    ++generation;
    pending = value;
    status(`Sending ${value.toUpperCase()}…`);
    if (sending) return;
    while (pending) {
      sending = pending;
      pending = null;
      try {
        const response = await fetch(endpoint, {method:'POST', body:sending, signal:AbortSignal.timeout(4000)});
        const text = await response.text();
        if (!response.ok || text !== 'ok') throw new Error(text.slice(0,100));
        if (pending === sending) pending = null;
        if (!pending) status('Synced with SignalRGB');
      } catch (e) {
        if (!pending) status(`Not confirmed. ${e.message || 'Check SignalRGB and select Refresh.'}`, true);
      } finally { sending = null; }
    }
  }
  function render(write = true) {
    const rgb = channels(color), [r,g,b] = rgb;
    const max = Math.max(...rgb), diff = max - Math.min(...rgb);
    const angle = !diff ? 0 : Math.PI/3 * (max === r ? (g-b)/diff : max === g ? 2+(b-r)/diff : 4+(r-g)/diff);
    const radius = max ? 50*diff/max : 0;
    const output = outputColor();
    $('sl-marker').style.left = `${50+radius*Math.sin(angle)}%`;
    $('sl-marker').style.top = `${50-radius*Math.cos(angle)}%`;
    $('sl-wheel').setAttribute('aria-valuetext',color);
    $('sl-hex').value = color.toUpperCase();
    $('sl-sample').style.background = output;
    $('sl-bright').value = level;
    $('sl-percent').textContent = `${level}%`;
    $('sl-card').style.setProperty('--linked-color',output);
    const off = output==='#000000';
    if (!off) lastOn={color,level};
    $('sl-output').textContent = off ? 'Off · #000000' : `${output.toUpperCase()} · ${level}%`;
    $('sl-power-label').textContent = off ? 'Turn on' : 'Turn off';
    $('sl-power').classList.toggle('primary',off);
    $('sl-power').setAttribute('aria-label',off ? 'Turn on linked lights' : 'Turn off linked lights');
    for (const button of $('sl-colors').children) {
      button.setAttribute('aria-pressed',String(button.dataset.color===color.toLowerCase()));
    }
    if (write) transmit(output);
  }
  // Reuse the discovery results and device artwork, not the direct editor's
  // last-sent colors. SignalRGB exposes one effect, not per-device readback.
  function deviceList() {
    const list=$('sl-devices');
    list.replaceChildren();
    for (const target of $('rgb-targets').children) {
      const name=target.querySelector('span'), detail=target.querySelector('small');
      if (!name || !detail || detail.textContent==='Preview only') continue;
      const row=document.createElement('li');
      const icon=target.querySelector('svg')?.cloneNode(true);
      if (icon) row.append(icon);
      const title=document.createElement('strong'), info=document.createElement('span');
      title.textContent=name.firstChild.textContent;
      info.textContent=detail.textContent.replace(/ · Detected only$/,'');
      row.append(title,info);
      list.append(row);
    }
    $('sl-none').hidden=!!list.children.length;
  }
  function install() {
    const box = document.createElement('section');
    box.id = 'sl-card';
    box.innerHTML = `<style>
      #sl-card{container-type:inline-size;background:var(--surface);border:1px solid var(--line);border-radius:16px;padding:clamp(16px,3vw,32px);margin-bottom:16px}
      #p-lighting:has(#sl-card:not([hidden])) #rgb-status{font-weight:600;color:var(--ink);font-size:17px}
      #sl-card button:focus-visible,#sl-wheel:focus-visible{outline:3px solid var(--accent);outline-offset:4px}
      #sl-main{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));align-items:center;max-width:1024px;margin:0 auto 28px}
      #sl-wheel{position:relative;touch-action:none;cursor:crosshair;justify-self:center;width:clamp(220px,28cqw,288px);aspect-ratio:1;border-radius:50%;background:radial-gradient(circle closest-side,white,transparent),conic-gradient(red,yellow,lime,cyan,blue,magenta,red);box-shadow:0 0 0 7px var(--surface),0 0 0 8px var(--line)}
      #sl-marker{position:absolute;width:16px;height:16px;transform:translate(-50%,-50%);border:3px solid white;border-radius:50%;box-shadow:0 0 0 2px #1119;pointer-events:none}
      #sl-edit{display:grid;gap:22px;min-width:0;width:min(100%,440px);justify-self:center}
      #sl-card .sl-row{display:flex;align-items:center;justify-content:space-between;gap:12px}
      #sl-hex-group{display:flex;align-items:center;min-width:0;gap:10px;padding:0 12px;height:42px;border:1px solid var(--line-strong);border-radius:10px;background:var(--surface-2)}
      #sl-hex-group:focus-within{outline:2px solid var(--accent)}
      #sl-sample{width:22px;height:22px;flex:none;border-radius:6px;border:1px solid var(--line-strong)}
      #sl-card #sl-hex{width:8ch;min-width:0;border:0;padding:0;background:transparent;font:600 15px Consolas,monospace;color:inherit;outline:none}
      #sl-card #sl-power{height:42px;min-width:112px;flex:none;gap:8px}
      #sl-power svg{width:17px;height:17px;color:var(--accent)}#sl-power.primary svg{color:inherit}
      #sl-colors{display:flex;align-items:center;justify-content:space-between;gap:6px;padding:0 3px}
      #sl-colors button{width:clamp(22px,4cqw,34px);aspect-ratio:1;min-width:0;border-radius:50%;border:1px solid var(--line-strong);padding:0;cursor:pointer}
      #sl-colors button[aria-pressed=true]{box-shadow:0 0 0 3px var(--surface),0 0 0 5px var(--accent)}
      #sl-colors button:hover{outline:2px solid var(--ink-2);outline-offset:2px}
      #sl-bright{display:block;width:100%;accent-color:var(--accent);margin:10px 0 0;cursor:pointer}
      #sl-percent{font-weight:600;font-variant-numeric:tabular-nums}
      #sl-status{font-size:13px;color:var(--ink-2);overflow-wrap:anywhere;min-height:18px}
      #sl-advanced{display:flex;align-items:center;gap:10px;width:100%;padding:20px 0 0;border:0;border-top:1px solid var(--line);color:var(--ink);background:none;cursor:pointer;font:inherit;font-weight:600;text-align:left}
      #sl-advanced::after{content:'';width:8px;height:8px;margin:0 5px 4px 6px;border:solid currentColor;border-width:0 2px 2px 0;transform:rotate(45deg)}
      #sl-advanced[aria-expanded=true]::after{transform:rotate(225deg);margin-bottom:-4px}
      #sl-output{display:flex;align-items:center;gap:8px;margin-left:auto;font-size:13px;font-weight:400;font-variant-numeric:tabular-nums;color:var(--ink-2)}
      #sl-output::before{content:'';width:14px;height:14px;background:var(--linked-color);border-radius:50%;border:1px solid var(--line-strong)}
      #sl-devices{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,210px),1fr));gap:12px;list-style:none;padding:0;margin:18px 0 12px}
      #sl-devices li{display:grid;grid-template-columns:24px minmax(0,1fr);align-items:center;gap:4px 12px;padding:16px;border-radius:11px;background:var(--surface-2);overflow-wrap:anywhere}
      #sl-devices svg{width:24px;height:24px;grid-row:1/3;color:var(--accent)}
      #sl-devices span,#sl-details p{font-size:13px;color:var(--ink-2)}#sl-details p{margin:0;line-height:1.5}
      @container (max-width:660px){#sl-main{grid-template-columns:minmax(0,1fr);gap:28px;margin:10px 0 22px}#sl-wheel{width:min(100%,200px)}#sl-edit{gap:18px}#sl-devices{grid-template-columns:1fr}}
      @container (max-width:355px){#sl-card #sl-power{min-width:0;padding:0 10px}#sl-power svg,#sl-output::before{display:none}#sl-hex-group{gap:6px;padding:0 7px}#sl-output{font-size:12px}#sl-advanced{gap:6px}}
      @container (max-width:260px){#sl-edit .sl-row:first-child{flex-wrap:wrap}#sl-advanced{flex-wrap:wrap}#sl-output{order:3;width:100%}#sl-advanced::after{margin-left:auto}}
    </style>
    <div id="sl-main">
      <div id="sl-wheel" tabindex="0" role="slider" aria-label="Color wheel" aria-description="Arrow keys adjust color"><span id="sl-marker"></span></div>
      <div id="sl-edit">
        <div class="sl-row">
          <label id="sl-hex-group"><span id="sl-sample"></span><input id="sl-hex" aria-label="Hex color" maxlength="7" spellcheck="false"></label>
          <button class="btn" id="sl-power"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M12 2v10 M6 5a9 9 0 1 0 12 0"/></svg><span id="sl-power-label"></span></button>
        </div>
        <div id="sl-colors" role="group" aria-label="Color presets"></div>
        <label><span class="sl-row">Brightness <output id="sl-percent" for="sl-bright"></output></span><input id="sl-bright" type="range" min="1" max="100" aria-label="Linked brightness"></label>
        <div id="sl-status" role="status"></div>
      </div>
    </div>
    <button id="sl-advanced" aria-expanded="false" aria-controls="sl-details">Device controls<span id="sl-output"></span></button>
    <div id="sl-details" hidden>
      <ul id="sl-devices" aria-label="Devices detected by Sentinel"></ul><p id="sl-none" hidden>No devices detected by Sentinel.</p>
      <p>SignalRGB controls linked devices together. For individual controls, close SignalRGB and select Refresh.</p>
    </div>`;
    $('rgb-quick').before(box);
    for (const [name, value] of Object.entries(presets)) {
      const button = document.createElement('button');
      if (name==='White') button.id='sl-white';
      button.title = name==='White' ? 'White at 100% brightness' : name;
      button.dataset.color = value;
      button.setAttribute('aria-label',name);
      button.style.background = value;
      button.onclick = () => { color=value; if (name==='White') level=100; render(); };
      $('sl-colors').append(button);
    }
    const wheel = $('sl-wheel');
    let pointer = null;
    function point(x,y) {
      const h = (Math.atan2(x,-y)*3/Math.PI+6)%6, s = Math.min(1,Math.hypot(x,y));
      color = hex([5,3,1].map(n => 255*(1-s*Math.max(0,Math.min((n+h)%6,4-(n+h)%6,1)))));
      render();
    }
    function move(e) {
      if (pointer !== e.pointerId) return;
      const r=wheel.getBoundingClientRect();
      point(2*(e.clientX-r.left)/r.width-1,2*(e.clientY-r.top)/r.height-1);
    }
    wheel.onpointerdown = e => {
      if (pointer!==null || e.button!==0) return;
      pointer=e.pointerId; wheel.setPointerCapture(pointer); move(e);
    };
    wheel.onpointermove = move;
    wheel.onpointerup = e => { move(e); if(pointer===e.pointerId) pointer=null; };
    wheel.onpointercancel = wheel.onlostpointercapture = e => { if (pointer===e.pointerId) pointer=null; };
    wheel.onkeydown = e => {
      const dir = {ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key];
      if (!dir) return;
      e.preventDefault();
      const marker=$('sl-marker').style;
      point(parseFloat(marker.left)/50-1+dir[0]*.05,parseFloat(marker.top)/50-1+dir[1]*.05);
    };
    $('sl-bright').oninput = e => { level=Number(e.target.value); render(); };
    $('sl-power').onclick = () => {
      if (outputColor()==='#000000') ({color,level}=lastOn);
      else color='#000000';
      render();
    };
    $('sl-hex').onkeydown = e => { if (e.key==='Enter') e.target.blur(); };
    $('sl-hex').onchange = e => {
      const value = '#'+e.target.value.trim().replace(/^#/,'');
      if (!valid(value)) { render(false); status('Enter six hex digits, such as #FFFFFF.',true); return; }
      color=value; render();
    };
    $('sl-advanced').onclick = () => {
      const details=$('sl-details');
      details.hidden=!details.hidden;
      $('sl-advanced').setAttribute('aria-expanded',String(!details.hidden));
      if (!details.hidden) details.scrollIntoView({block:'nearest'});
    };
  }
  async function sync() {
    if ($('rgb-refresh').disabled) return;
    const linked=$('rgb-route').value==='signal' && !$('rgb-quick').hidden;
    if (!linked) {
      if ($('sl-card')) $('sl-card').hidden=true;
      return;
    }
    if (!$('sl-card')) install();
    $('sl-card').hidden=false;
    $('rgb-quick').hidden=$('rgb-controls').hidden=true;
    deviceList();
    if ($('p-lighting').classList.contains('active')) $('pg-sub').textContent='Changes apply live to all lights linked in SignalRGB.';
    $('rgb-status').textContent='Linked lights';
    await readCurrent();
  }
  async function readCurrent() {
    if (sending || !$('sl-card') || $('sl-card').hidden || !$('p-lighting').classList.contains('active')) return;
    const version=++generation;
    render(false);
    status('Checking SignalRGB…');
    try {
      const response=await fetch(endpoint,{signal:AbortSignal.timeout(3000)});
      const current=await response.text();
      if (generation!==version) return;
      if (!response.ok) throw Error();
      if (!valid(current)) { status('Choose a color to replace the current effect.'); return; }
      if (current.toLowerCase()!==outputColor()) { color=current; level=100; }
      render(false); status('Synced with SignalRGB');
    } catch { if (generation===version) status('Cannot read SignalRGB. Select Refresh.',true); }
  }
  function start() {
    if (!$('rgb-route')) return;
    new MutationObserver(sync).observe($('rgb-refresh'),{attributes:true,attributeFilter:['disabled']});
    window.addEventListener('focus',readCurrent);
    sync();
  }
  if (document.readyState==='loading') document.addEventListener('DOMContentLoaded',start,{once:true});
  else start();
})();
