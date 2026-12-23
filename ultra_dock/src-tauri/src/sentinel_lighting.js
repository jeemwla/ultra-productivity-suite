// Loaded by the Windows Sentinel window, never by the standalone dashboard.
(() => {
  'use strict';
  const endpoint = 'http://sentinellight.localhost/color';
  const $ = id => document.getElementById(id);
  const valid = c => /^#[\da-f]{6}$/i.test(c);
  const hex = values => '#' + values.map(v => Math.round(v).toString(16).padStart(2,'0')).join('');
  const channels = color => color.slice(1).match(/../g).map(v => parseInt(v,16));
  const presets = {Red:'#ff3939', Orange:'#ff8a24', Gold:'#ffd43b', Green:'#38d996', Teal:'#00c4be', Blue:'#328bff', Violet:'#7565ff', Pink:'#ff65bd'};
  let color = '#ffffff', level = 100, pending = null, sending = null, generation = 0;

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
        if (!pending) status(`SignalRGB confirmed ${sending.toUpperCase()}`);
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
    const output = hex(rgb.map(x => x*level/100));
    $('sl-marker').style.left = `${50+radius*Math.sin(angle)}%`;
    $('sl-marker').style.top = `${50-radius*Math.cos(angle)}%`;
    $('sl-wheel').setAttribute('aria-valuetext',color);
    $('sl-hex').value = color.toUpperCase();
    $('sl-sample').style.background = output;
    $('sl-bright').value = level;
    $('sl-percent').textContent = `${level}%`;
    if (write) transmit(output);
  }
  function install() {
    const box = document.createElement('section');
    box.id = 'sl-card';
    box.innerHTML = `<style>
      #sl-card{margin:0 0 16px;padding:clamp(12px,2.2vw,28px);border:1px solid var(--line);border-radius:16px;background:var(--surface)}
      #sl-card h2{font-size:18px;margin:0 0 5px}#sl-card p{color:var(--ink-2);margin:4px 0 12px}
      #sl-main{display:flex;align-items:center;flex-wrap:wrap;gap:clamp(18px,4vw,56px);margin:24px 0}
      #sl-wheel{position:relative;touch-action:none;cursor:crosshair;flex:none;width:min(100%,248px);aspect-ratio:1;border-radius:50%;background:radial-gradient(circle closest-side,white,transparent),conic-gradient(red,yellow,lime,cyan,blue,magenta,red)}
      #sl-marker{position:absolute;width:16px;height:16px;transform:translate(-50%,-50%);border:3px solid white;border-radius:50%;box-shadow:0 0 0 2px #1119;pointer-events:none}
      #sl-edit{flex:1 1 300px;min-width:0;max-width:540px;display:grid;gap:16px}
      #sl-edit .rgb-line{justify-content:flex-start;gap:10px}#sl-sample{width:36px;height:36px;border-radius:9px;border:1px solid var(--line-strong)}
      #sl-hex{width:102px;padding:8px;border:1px solid var(--line-strong);border-radius:8px;color:inherit;background:var(--surface-2);font:15px monospace}
      #sl-bright{width:100%;accent-color:var(--accent);margin-top:10px}#sl-percent{float:right}
      #sl-colors button{width:30px;height:30px;border-radius:50%;border:1px solid var(--line-strong);padding:0;cursor:pointer}
      #sl-colors button:hover{outline:2px solid var(--accent);outline-offset:2px}#sl-status{font-size:13px;color:var(--ink-2);min-height:20px}
    </style>
    <h2>All linked lights</h2><p>SignalRGB applies one color to the whole setup, including linked memory.</p>
    <div id="sl-main">
      <div id="sl-wheel" tabindex="0" role="slider" aria-label="Color wheel" aria-description="Arrow keys adjust color"><span id="sl-marker"></span></div>
      <div id="sl-edit">
        <div class="rgb-line"><span id="sl-sample"></span><input id="sl-hex" aria-label="Hex color" maxlength="7" spellcheck="false"><button class="btn primary" id="sl-white">Pure white</button></div>
        <div id="sl-colors" class="rgb-line"></div>
        <label>Brightness <output id="sl-percent" for="sl-bright"></output><input id="sl-bright" type="range" min="1" max="100" aria-label="Linked brightness"></label>
        <div id="sl-status" role="status"></div>
      </div>
    </div>
    <button class="btn" id="sl-advanced" aria-expanded="false">Device controls</button>`;
    $('rgb-quick').before(box);
    for (const [name, value] of Object.entries(presets)) {
      const button = document.createElement('button');
      button.title = name;
      button.setAttribute('aria-label',name);
      button.style.background = value;
      button.onclick = () => { color=value; render(); };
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
    $('sl-white').onclick = () => { color='#ffffff'; level=100; render(); };
    $('sl-hex').onkeydown = e => { if (e.key==='Enter') e.target.blur(); };
    $('sl-hex').onchange = e => {
      const value = '#'+e.target.value.trim().replace(/^#/,'');
      if (!valid(value)) { render(false); status('Enter six hex digits, such as #FFFFFF.',true); return; }
      color=value; render();
    };
    $('sl-advanced').onclick = () => {
      const controls=$('rgb-controls');
      if (!controls.hidden) window.fanStudio.stop();
      controls.hidden=!controls.hidden;
      $('sl-advanced').setAttribute('aria-expanded',String(!controls.hidden));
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
    $('sl-advanced').setAttribute('aria-expanded','false');
    if ($('p-lighting').classList.contains('active')) $('pg-sub').textContent='Drag the wheel or brightness slider to change linked lights live.';
    $('rgb-status').textContent='SignalRGB connected · Close it before using direct device controls.';
    if (sending) return;
    const version=++generation;
    render(false);
    status('Checking SignalRGB…');
    try {
      const response=await fetch(endpoint,{signal:AbortSignal.timeout(3000)});
      const current=await response.text();
      if (generation!==version) return;
      if (!response.ok) throw Error();
      if (!valid(current)) { status('Choose a color to replace the current effect.'); return; }
      color=current; level=100; render(false); status(`SignalRGB · ${current.toUpperCase()}`);
    } catch { if (generation===version) status('Cannot read SignalRGB. Select Refresh.',true); }
  }
  function start() {
    if (!$('rgb-route')) return;
    new MutationObserver(sync).observe($('rgb-refresh'),{attributes:true,attributeFilter:['disabled']});
    sync();
  }
  if (document.readyState==='loading') document.addEventListener('DOMContentLoaded',start,{once:true});
  else start();
})();
