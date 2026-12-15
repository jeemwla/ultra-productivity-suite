// No background connection or rendering loop. Only entering Lighting, Refresh and Apply use the SDK.
(() => {
  const el = key => document.getElementById(`rgb-${key}`);
  const device = el('device'), zone = el('zone'), count = el('count'), controls = el('controls');
  const status = message => { el('status').textContent = message; };
  let devices = [], busy = false;
  const current = () => devices.find(d => d.id === device.value);
  const selected = () => current()?.zones.find(z => z.id === Number(zone.value));
  function lock(value) {
    busy = controls.disabled = el('refresh').disabled = value;
  }
  function showZone() {
    const z = selected();
    el('size').hidden = !z || z.min === z.max;
    if (z) {
      count.min = Math.max(1, z.min);
      count.max = z.max;
      count.value = z.count || '';
    }
    el('hint').textContent = !z ? 'Applies to every configured zone on this device.' :
      z.count <= 1 && z.max > 1 ? 'Only ' + z.count + ' LED configured. Check your chain length.' : `${z.count} LEDs configured`;
    status(`${current().name} · ${current().mode || 'Unknown mode'}`);
  }
  function showDevice(preferred) {
    const zones = current().zones;
    zone.replaceChildren(...zones.map(z => new Option(`${z.name} (${z.count})`, z.id)));
    zone.add(new Option('All zones', '-1'));
    if (preferred != null && [...zone.options].some(o => o.value === preferred)) zone.value = preferred;
    showZone();
  }
  device.onchange = () => showDevice();
  zone.onchange = showZone;
  async function load() {
    if (busy) return;
    lock(true);
    controls.hidden = true;
    status('Checking the local OpenRGB server…');
    try {
      const result = await api('/api/lighting');
      if (result.error || !result.devices?.length) throw new Error(result.error || 'No devices detected.');
      devices = result.devices;
      const last = device.value, previousZone = zone.value;
      device.replaceChildren(...devices.map((d,i) => new Option(`${i + 1}. ${d.name}`, d.id)));
      device.value = devices.find(d => d.id === last)?.id ?? devices.find(d => d.zones.some(z => /argb/i.test(z.name)))?.id ?? devices[0].id;
      showDevice(device.value === last ? previousZone : null);
      controls.hidden = false;
    } catch (e) {
      status(`${e.message} Start the OpenRGB SDK server on this PC (127.0.0.1:6742), then refresh.`);
    } finally { lock(false); }
  }
  function preview() {
    const rgb = el('color').value.slice(1).match(/../g).map(v => Math.round(parseInt(v, 16) * Number(el('level').value) / 100));
    const hex = '#' + rgb.map(v => v.toString(16).padStart(2, '0')).join('');
    el('hex').textContent = hex.toUpperCase();
    el('preview').style.background = hex;
    el('preview').style.color = rgb[0]*0.299 + rgb[1]*0.587 + rgb[2]*0.114 > 140 ? '#111' : '#fff';
    return hex;
  }
  for (const [name, hex] of Object.entries({Coral:'#ff5145',Amber:'#ffae30',Mint:'#35ed98',Teal:'#00b8cf',Blue:'#357aff',Violet:'#955aff',Rose:'#ff488b',White:'#ffffff'})) {
    const swatch = document.createElement('button');
    swatch.title = name;
    swatch.setAttribute('aria-label', name);
    swatch.style.backgroundColor = hex;
    swatch.onclick = () => { el('color').value = hex; preview(); };
    el('swatches').append(swatch);
  }
  async function apply(off) {
    if (busy || !current()) return;
    const z = selected();
    const body = {device: device.value, zone: Number(zone.value), color: off ? '#000000' : preview()};
    if (!off && z && !el('size').hidden && count.valueAsNumber !== z.count) {
      if (!count.value || !count.reportValidity()) { status(`Enter an LED count from ${count.min} to ${count.max}.`); return; }
      body.count = count.valueAsNumber;
    }
    lock(true);
    status('Sending color…');
    try {
      const result = await api('/api/lighting', {method:'POST', body:JSON.stringify(body)});
      if (!result.ok) throw new Error(result.error || 'No response from OpenRGB.');
      if (body.count !== undefined) z.count = body.count;
      current().mode = 'Direct';
      showDevice(zone.value);
      status(`Sent ${body.color.toUpperCase()} to ${current().name} · ${z?.name || 'All zones'}.`);
    } catch (e) { status(`${e.message} Refresh to check the current configuration.`); }
    finally { lock(false); }
  }
  el('color').oninput = el('level').oninput = preview;
  el('apply').onclick = () => apply(false);
  el('off').onclick = () => apply(true);
  el('refresh').onclick = window.loadLighting = load;
  preview();
})();
