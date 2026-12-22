/* PC Sentinel Hardware page: displays, graphics, memory, storage, network adapters, firmware and Windows.
   Pure HTML builders, exported for node tests. A value Windows doesn't report is left out or says so; nothing is
   guessed. No MAC or IP addresses, Wi-Fi names or serial numbers are shown. */
(function (root) {
  "use strict";
  const esc = s => String(s == null ? "" : s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const fin = v => typeof v === "number" && Number.isFinite(v);

  function gib(bytes) {
    if (!fin(bytes) || bytes <= 0) return null;
    const g = bytes / 1024 ** 3;
    return g >= 10 ? `${Math.round(g)} GB` : `${Math.round(g * 10) / 10} GB`;
  }
  function linkSpeed(bps) {
    if (!fin(bps) || bps <= 0) return null;
    if (bps >= 1e9) return `${Math.round(bps / 1e8) / 10} Gbps`;
    return `${Math.round(bps / 1e6)} Mbps`;
  }
  function uptime(s) {
    if (!fin(s) || s < 0) return null;
    const d = Math.floor(s / 86400), h = Math.floor(s % 86400 / 3600), m = Math.floor(s % 3600 / 60);
    return d ? `${d} d ${h} h` : h ? `${h} h ${m} min` : `${m} min`;
  }
  function kv(rows) {
    const shown = rows.filter(([, v]) => v != null && v !== "");
    return shown.length ? `<div class="kvt">${shown.map(([k, v]) => `<span>${esc(k)}</span><span>${esc(v)}</span>`).join("")}</div>` : "";
  }
  function item(title, meta, body, extraClass) {
    return `<div class="hw-item${extraClass ? " " + extraClass : ""}"><div class="h"><b>${esc(title)}</b>${meta ? `<span class="muted">${esc(meta)}</span>` : ""}</div>${body}</div>`;
  }

  /* ---------------------------------------------------------------- displays */
  function hdrText(d) {
    if (d.hdr_on === true) return "On";
    if (d.hdr_supported === true) return "Available, off (Windows Settings > Display > HDR)";
    if (d.hdr_supported === false) return "Not supported";
    return null;
  }
  /* One line of facts for the Power page's display cards. */
  function displayFacts(d) {
    if (!d) return [];
    return [d.connection, d.hdr_on ? "HDR on" : d.hdr_supported ? "HDR available" : null,
      fin(d.bits_per_color) ? `${d.bits_per_color}-bit color` : null, fin(d.scale_pct) ? `${d.scale_pct}% scaling` : null,
      fin(d.size_in) ? `${d.size_in}″` : null].filter(Boolean);
  }
  function displaysHtml(list) {
    const ds = Array.isArray(list) ? list : [];
    if (!ds.length) return `<div class="empty">No displays reported.</div>`;
    return ds.map((d, i) => {
      const rates = Array.isArray(d.rates) ? d.rates.filter(fin) : [];
      const top = rates.length ? Math.max(...rates) : null;
      const refresh = fin(d.hz) ? `${d.hz} Hz${top && top > d.hz ? ` (up to ${top} Hz)` : ""}` : null;
      return item(`${d.model || d.name || "Unknown monitor"}${d.primary ? " (main)" : ""}`, `Display ${i + 1}`, kv([
        ["Resolution", fin(d.width) && fin(d.height) ? `${d.width} × ${d.height}` : null],
        ["Refresh rate", refresh], ["HDR", hdrText(d)],
        ["Color depth", fin(d.bits_per_color) ? `${d.bits_per_color} bits per channel` : null],
        ["Scaling", fin(d.scale_pct) ? `${d.scale_pct}%` : null], ["Screen size", fin(d.size_in) ? `${d.size_in} in (from the monitor)` : null],
        ["Connection", d.connection], ["Graphics", d.gpu]]));
    }).join("");
  }

  /* ---------------------------------------------------------------- graphics */
  function gpusHtml(list) {
    const gs = Array.isArray(list) ? list : [];
    if (!gs.length) return `<div class="empty">No graphics adapters reported.</div>`;
    return gs.map(g => item(g.name, g.integrated ? "Integrated" : "Dedicated", kv([
      ["Video memory", gib(g.memory_bytes) ? `${gib(g.memory_bytes)}${g.integrated ? " reserved" : ""}` : null],
      ["Driver", g.driver_version], ["Driver date", g.driver_date],
      ["Maker", g.vendor || null]]))).join("");
  }

  /* ---------------------------------------------------------------- memory */
  function slotsHtml(m) {
    if (!fin(m.slots_total) || !fin(m.slots_used) || m.slots_total > 16) return "";
    const cells = Array.from({ length: m.slots_total }, (_, i) => `<i class="${i < m.slots_used ? "on" : ""}"></i>`).join("");
    return `<div class="slots" role="img" aria-label="${m.slots_used} of ${m.slots_total} memory slots used">${cells}<span>${m.slots_used} of ${m.slots_total} slots used</span></div>`;
  }
  function memoryHtml(m) {
    if (!m || !fin(m.total_bytes)) return `<div class="empty">Memory modules are not reported on this PC.</div>`;
    const head = kv([["Installed", gib(m.total_bytes)], ["Type", m.type], ["Running at", fin(m.speed_mts) ? `${m.speed_mts} MT/s` : null]]);
    const notes = [];
    if (m.below_rated) notes.push("Memory runs below its rated speed. Turning on XMP or EXPO in the BIOS usually enables the rated speed.");
    if (m.mixed_speeds) notes.push("Modules report different speeds; all of them run at the slowest one.");
    const mods = (m.modules || []).map(x => item(x.slot || "Memory module", gib(x.capacity_bytes), kv([
      ["Maker", x.maker], ["Part number", x.part], ["Type", [x.type, x.form].filter(Boolean).join(" ") || null],
      ["Speed", fin(x.configured_mts) ? `${x.configured_mts} MT/s${fin(x.rated_mts) && x.rated_mts !== x.configured_mts ? ` (rated ${x.rated_mts})` : ""}` : null]]), "sub")).join("");
    return head + slotsHtml(m) + notes.map(n => `<p class="muted mt">${esc(n)}</p>`).join("") + (mods ? `<div class="hw-list mt">${mods}</div>` : "");
  }

  /* ---------------------------------------------------------------- storage */
  function storageHtml(list) {
    const ds = Array.isArray(list) ? list : [];
    if (!ds.length) return `<div class="empty">No drives reported.</div>`;
    return ds.map(d => {
      const bad = d.health && !/healthy/i.test(d.health) && !/unknown/i.test(d.health);
      return item(d.name || "Drive", [d.kind, fin(d.size_gb) && d.size_gb ? `${d.size_gb >= 1000 ? Math.round(d.size_gb / 100) / 10 + " TB" : d.size_gb + " GB"}` : null].filter(Boolean).join(", "), kv([
        ["Health", d.health || "Not reported"], ["Life left", fin(d.life_left) ? `${d.life_left}%` : null],
        ["Temperature", fin(d.temp) ? `${d.temp} °C` : null], ["Powered on", fin(d.hours) ? `${d.hours.toLocaleString()} hours` : null],
        ["Connection", d.bus], ["Firmware", d.firmware]]), bad ? "warn" : "");
    }).join("") + `<p class="muted mt">Wear, temperature and hours appear when the drive reports them to Windows. The Storage page has space and background writers.</p>`;
  }

  /* ---------------------------------------------------------------- network */
  function networkHtml(list, showVirtual) {
    const all = Array.isArray(list) ? list : [];
    const real = all.filter(a => !a.virtual), virt = all.filter(a => a.virtual);
    const shown = showVirtual ? all : real;
    if (!shown.length) return `<div class="empty">No network adapters reported.</div>`;
    const rows = shown.map(a => item(a.name || a.description || "Adapter", `${a.kind}${a.virtual ? ", virtual" : ""}`, kv([
      ["Status", a.connected ? "Connected" : a.status || "Not connected"], ["Adapter", a.description],
      ["Link speed", a.connected ? linkSpeed(a.receive_bps) : null], ["Driver", a.driver_version]]), a.connected ? "" : "dim")).join("");
    const more = !showVirtual && virt.length ? `<p class="muted mt">${virt.length} virtual adapter${virt.length === 1 ? "" : "s"} (VPN, Hyper-V, Bluetooth and similar) hidden.</p>` : "";
    return rows + more;
  }

  /* ---------------------------------------------------------------- this PC */
  function systemHtml(hw) {
    const c = (hw && hw.cpu) || {}, f = (hw && hw.firmware) || {}, o = (hw && hw.os) || {};
    return kv([["Processor", c.name], ["Cores / threads", fin(c.cores) ? `${c.cores} / ${c.threads ?? "?"}` : null],
      ["Base clock", fin(c.base_mhz) ? `${(c.base_mhz / 1000).toFixed(2)} GHz` : null],
      ["Cache", [fin(c.l2_kb) ? `L2 ${Math.round(c.l2_kb / 1024)} MB` : null, fin(c.l3_kb) ? `L3 ${Math.round(c.l3_kb / 1024)} MB` : null].filter(Boolean).join(", ") || null],
      ["Socket", c.socket], ["Motherboard", f.board],
      ["BIOS", [f.bios_vendor, f.bios_version].filter(Boolean).join(" ") || null], ["BIOS date", f.bios_date],
      ["Windows", [o.name, o.architecture].filter(Boolean).join(", ") || null],
      ["Version", o.version ? `${o.version}${o.build ? ` (build ${o.build})` : ""}` : null], ["Running for", uptime(o.uptime_s)]]);
  }

  const api = { displayFacts, displaysHtml, gpusHtml, memoryHtml, storageHtml, networkHtml, systemHtml, gib, linkSpeed, uptime };
  if (typeof module === "object" && module.exports) module.exports = api;
  root.HardwarePanels = api;
})(typeof window === "object" ? window : globalThis);
