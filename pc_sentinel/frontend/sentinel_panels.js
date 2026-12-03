/* PC Sentinel panels: sensor setup guide, Max Performance measurement, background writers. Pure HTML builders,
   exported for node tests. Every number shown comes from a measurement; missing data says so. */
(function (root) {
  "use strict";
  const esc = s => String(s == null ? "" : s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const fin = v => typeof v === "number" && Number.isFinite(v);
  const n1 = v => Number(v).toFixed(1), n0 = v => String(Math.round(v));

  function rate(bps) {
    if (!fin(bps)) return "–";
    if (bps >= 1e6) return `${n1(bps / 1e6)} MB/s`;
    if (bps >= 1e3) return `${n0(bps / 1e3)} KB/s`;
    return `${n0(bps)} B/s`;
  }
  function bytes(b) {
    if (!fin(b)) return "–";
    if (b >= 1e12) return `${n1(b / 1e12)} TB`;
    if (b >= 1e9) return `${n1(b / 1e9)} GB`;
    if (b >= 1e6) return `${n0(b / 1e6)} MB`;
    return `${n0(b / 1e3)} KB`;
  }

  /* ---------------------------------------------------------------- sensor setup */
  function sensorBanner(g) {
    if (!g || g.state === "ok") return null;
    const links = g.links || {};
    const kind = ["legacy_driver", "restart_needed", "cpu_unsupported", "helper_partial"].includes(g.state) ? "info" : "warning";
    const lhm = links.lhm ? `<a href="${esc(links.lhm)}" target="_blank" rel="noopener">LibreHardwareMonitor releases (official)</a>` : "";
    const pawn = links.pawnio ? `<a href="${esc(links.pawnio)}" target="_blank" rel="noopener">PawnIO driver releases (official)</a>` : "";
    const what = `<details class="mt"><summary>What are these?</summary><p class="muted mt">LibreHardwareMonitor is a free, open-source program that reads temperatures, fan speeds and power. It needs a small kernel driver to reach the sensors. Older versions used WinRing0, which Microsoft Defender flags as vulnerable; current versions use PawnIO, which is installed separately. PC Sentinel's own sensor helper is built on the same open-source library and uses PawnIO too; it only reads sensors and never changes fans or clocks. Ultra Suite only reads what they report.</p></details>`;
    return { kind, title: g.title || "Sensors", html: `${esc(g.text)} <span class="sg-links">${[lhm, pawn].filter(Boolean).join(" · ")}</span>${what}`,
      setup: g.state === "lhm_missing",
      // PC Sentinel's own sensor helper: "Try again" re-checks and runs its setup (one Windows permission prompt)
      retry: g.retry === true, retryLabel: g.retry_label || "Try again" };
  }

  function missingReading(g) {
    if (!g) return "needs full sensors";
    if (g.state === "helper_driver_blocked") return "sensor driver blocked by Windows";
    if (g.state === "restart_needed") return "restart to finish sensor setup";
    if (g.state === "cpu_unsupported") return "not reported by this CPU";
    if (g.state === "helper_stopped") return "sensor helper not answering";
    return g.state === "driver_missing" || g.state === "helper_driver_missing" ? "sensor driver missing" : g.state === "lhm_stopped" ? "LibreHardwareMonitor not running" : "needs full sensors";
  }

  /* ---------------------------------------------------------------- Max Performance measurement */
  const METRIC = [["single_mbps", "One core", v => `${n0(v)} MB/s`], ["multi_mbps", "All cores", v => `${n0(v)} MB/s`], ["wake_us", "Wake-up delay", v => `${n1(v)} µs`]];

  function verdict(c) {
    if (!c) return "";
    if (!c.real) return `<span class="pill">No measurable difference (within ±${n1(c.noise_pct)}%)</span>`;
    return c.better_pct > 0 ? `<span class="pill good">${n1(c.better_pct)}% better</span>` : `<span class="pill warning">${n1(-c.better_pct)}% worse</span>`;
  }

  function benchHtml(s, running) {
    s = s || {};
    const b = s.before, a = s.after, cmp = s.compare || {};
    const cell = (r, k, f) => r && fin(r[k]) ? f(r[k]) : "not measured";
    const when = r => r ? new Date(r.ts * 1000).toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" }) : "";
    const why = (b && a && cmp.not_comparable) || [];
    const rows = METRIC.map(([k, label, f]) => `<tr><th scope="row">${label}</th><td class="num">${cell(b, k, f)}</td><td class="num">${cell(a, k, f)}</td><td>${b && a ? (why.length ? `<span class="pill">Not compared</span>` : verdict(cmp[k])) : ""}</td></tr>`).join("");
    const ctx = r => r ? [r.ac === false ? "on battery" : r.ac === true ? "plugged in" : null, fin(r.background_load_pct) ? `${n0(r.background_load_pct)}% CPU busy before` : null].filter(Boolean).join(" · ") : "";
    const head = (title, r) => `${title}${r ? `<br><span class="muted">${esc(when(r))}${ctx(r) ? ` · ${esc(ctx(r))}` : ""}</span>` : ""}`;
    const unfair = why.length ? `<div class="banner info mt"><div class="ic">i</div><div><div class="t">These two runs can't be compared fairly</div><div class="s">${why.map(esc).join(" ")} Measure both again under the same conditions.</div></div></div>` : "";
    const hint = !b && !a ? "Measure once with Max Performance off, then use it and measure again. Each run takes about 12 seconds."
      : !a ? "Now use Max Performance and measure again to compare." : !b ? "Go back to your previous plan and measure to get a baseline." : "Differences inside the run-to-run spread are not counted.";
    return `<table class="bench"><thead><tr><th scope="col">Measured</th><th scope="col">${head("Max Performance off", b)}</th><th scope="col">${head("Max Performance on", a)}</th><th scope="col">Result</th></tr></thead><tbody>${rows}</tbody></table>${unfair}
      <p class="muted mt">${running ? "Measuring… keep other apps quiet and stay plugged in for a moment." : esc(hint)} Workload: SHA-256 hashing of a fixed 4 MB buffer, and 200 thread wake-ups after short idle gaps; three passes each.</p>`;
  }

  /* ---------------------------------------------------------------- background writers */
  const LEVEL_TEXT = { heavy: "Heavy", warning: "Warning", notice: "Notice" };
  const LEVEL_CLASS = { heavy: "critical", warning: "warning", notice: "" };

  const WINDOWS_PARTS = { system: "Windows kernel (System)", registry: "Windows registry", "memory compression": "Windows memory compression" };
  const hosted = n => /^(.+?) \((.+)\)$/.exec(n);  // "msedgewebview2 (ultra suite)": a helper named after its host app
  const exe = n => { const h = hosted(n); return WINDOWS_PARTS[n] || (h ? `${h[1]}.exe, used by ${h[2]}.exe` : `${n}.exe`); };
  const cappedNote = r => r.capped && fin(r.issued_bps_1h) ? ` It sent ${rate(r.issued_bps_1h)} of write requests, but the drives received less than that in total, so the rest was traffic between programs, not drive writes.` : "";
  const confirmedFix = ki => ki && ki.fixed_in && ki.fixed_in.status === "confirmed" && ki.fixed_in.source_url && ki.fixed_in.confirmed_on;
  const retiredIssue = ki => ki && ki.retired && confirmedFix(ki);

  function writerSentence(r) {
    const ki = r.known_issue && !retiredIssue(r.known_issue) ? r.known_issue : null;
    const who = ki ? esc(ki.title) : `<b>${esc(r.name)}</b>`;
    if (!r.level) return `${who} wrote ${bytes(r.bytes_today)} today.`;
    return `${who} is writing up to ${rate(r.avg_bps_1h)} almost all the time (${n0(r.active_share_1h * 100)}% of the last hour). At this pace that is up to ${bytes(r.per_day_estimate)} a day.${cappedNote(r)}${ki ? " A matching process name does not establish that the known issue caused these writes." : ""}`;
  }

  function writersHtml(rep, ignored) {
    ignored = ignored || [];
    if (!rep) return `<div class="muted">Reading write activity…</div>`;
    if (!rep.available) return `<div class="muted">Windows' per-process write counters aren't available on this PC.</div>`;
    const rows = (rep.top || []).filter(r => !ignored.includes(r.name));
    const flagged = rows.filter(r => r.level);
    const warm = rep.observed_minutes_1h < 48 ? `<p class="muted">Watching for ${rep.observed_minutes_1h} of the 60 minutes needed before anything can be flagged.</p>` : "";
    const table = rows.length ? `<table class="wr"><thead><tr><th scope="col">Program</th><th scope="col">Average, last hour</th><th scope="col">Active</th><th scope="col">Today</th><th scope="col">Status</th><th scope="col"><span class="sr-only">Actions</span></th></tr></thead><tbody>${rows.map(r => `<tr>
      <td>${esc(r.known_issue ? r.known_issue.title : r.name)}<div class="muted">${esc(exe(r.name))}${r.self ? " · this app" : ""}</div></td><td class="num">${rate(r.avg_bps_1h)}</td><td class="num">${n0(r.active_share_1h * 100)}%</td><td class="num">${bytes(r.bytes_today)}</td>
      <td>${r.level ? `<span class="pill ${LEVEL_CLASS[r.level]}">${LEVEL_TEXT[r.level]}</span>` : `<span class="pill good">Normal</span>`}</td>
      <td><button class="btn" type="button" data-wr-detail="${esc(r.name)}">Details</button></td></tr>`).join("")}</tbody></table>` : "";
    const head = flagged.length ? flagged.map(r => `<div class="banner ${r.level === "notice" ? "info" : "warning"} mt"><div class="ic">!</div><div><div class="t">${LEVEL_TEXT[r.level]}: constant background writes</div><div class="s">${writerSentence(r)}</div></div></div>`).join("")
      : `<p>No sustained writer flagged in the available samples.</p>`;
    const drive = fin(rep.drive_write_bps) ? `<p class="muted mt">All drives together: ${rate(rep.drive_write_bps)} right now.</p>` : "";
    const ign = ignored.length ? `<p class="muted mt">Ignored: ${ignored.map(n => `${esc(n)} <button class="linkbtn" type="button" data-wr-unignore="${esc(n)}">show again</button>`).join(", ")}</p>` : "";
    const sandboxed = fin(rep.sandboxed_bps) && rep.sandboxed_bps > 0 ? ` Sandboxed browser helpers moved ${rate(rep.sandboxed_bps)} between processes; they cannot write files, so they are left out.` : "";
    return `${head}${warm}${table}${drive}${ign}<p class="muted mt">Each program's write requests, capped every minute by what all drives actually received, so a program is never shown writing more than the drives did. Requests can include traffic between programs and network sends, so real drive writes can be lower still.${sandboxed} These counters do not identify a destination drive. Host writes are not flash wear. A quiet sample does not rule out an issue at another time.</p>`;
  }

  function writerDetail(r) {
    if (!r) return "";
    const ki = r.known_issue;
    const retired = retiredIssue(ki), fixed = ki && ki.fixed_in;
    const fixStatus = !fixed ? "" : confirmedFix(ki)
      ? `<p>Vendor-confirmed fix: ${esc(fixed.version)} (confirmed ${esc(fixed.confirmed_on)}). <a href="${esc(fixed.source_url)}" target="_blank" rel="noopener">Official confirmation</a></p>`
      : `<p>Candidate fix: ${esc(fixed.version)} is an unconfirmed reported target. A version number alone does not confirm a fix.</p>`;
    const fixes = ki && !retired ? (ki.fixes || []).map(f => `<li><b>${esc(f.title)}</b><p>${esc(f.steps)}</p>${f.command ? `<p class="muted">Command (run in an administrator PowerShell yourself):</p><pre>${esc(f.command)}</pre><p class="muted">Undo:</p><pre>${esc(f.undo || "")}</pre>` : ""}</li>`).join("") : "";
    const sources = ki ? (ki.sources || []).map(s => `<a href="${esc(s.url)}" target="_blank" rel="noopener">${esc(s.title)}</a>`).join("<br>") : "";
    return `<div class="wr-detail"><h3>${esc(ki ? ki.title : r.name)}</h3><p class="muted">${esc(exe(r.name))} · up to ${rate(r.avg_bps_1h)} average over the last hour · active ${n0(r.active_share_1h * 100)}% of minutes · up to ${bytes(r.bytes_today)} today</p>${r.capped ? `<p class="muted">${cappedNote(r).trim()}</p>` : ""}${r.self ? `<p>This is part of Ultra Suite. Most of this number is traffic between the app's own windows and processes, not files on your drive.</p>` : ""}
      ${ki ? `<p>${esc(ki.explanation)}</p>${fixStatus}${retired ? `<p>Windows reports a driver version (${esc(ki.installed_version)}) at or past the documented fix. Observed writes still need investigation; a version match does not identify their cause.</p>` : `<ol>${fixes}</ol>${ki.check ? `<p class="muted">Check it yourself (no admin needed):</p><pre>${esc(ki.check)}</pre>` : ""}`}<p class="muted">Last reviewed: ${esc(ki.last_reviewed || "unknown")}. Sources:<br>${sources}</p>`
        : `<p>This program writes steadily. Common reasons: logging, sync or backup tools, browser caches, or a stuck update. Check its settings, update it, or ask its maker. Sentinel never stops programs itself.</p>`}
      <p><button class="btn" type="button" data-wr-ignore="${esc(r.name)}">Ignore this app</button></p></div>`;
  }

  function liveHtml(rep) {
    if (!rep || !rep.measure_elapsed && !rep.measuring) return "";
    const rows = (rep.live || []).slice(0, 10);
    return `<p class="muted">${rep.measuring ? `Measuring every 5 seconds: ${n0(rep.measure_elapsed || 0)} of ${rep.measure_seconds} s` : `Measured for ${n0(rep.measure_elapsed)} s`}</p>
      ${rows.length ? `<table class="wr"><thead><tr><th scope="col">Program</th><th scope="col">Average write rate</th></tr></thead><tbody>${rows.map(r => `<tr><td>${esc(r.name)}</td><td class="num">${rate(r.avg_bps)}</td></tr>`).join("")}</tbody></table>` : `<p class="muted">No writes measured yet.</p>`}`;
  }

  function overviewPill(rep, ignored) {
    const hit = ((rep && rep.flagged) || []).filter(r => !(ignored || []).includes(r.name) && (r.level === "warning" || r.level === "heavy"));
    return hit.length ? `<span class="pill ${hit.some(r => r.level === "heavy") ? "critical" : "warning"}">Constant writes: ${esc(hit[0].known_issue ? hit[0].known_issue.title : hit[0].name)}</span>` : "";
  }

  /* ---------------------------------------------------------------- PSU sizing verdict
     v comes from /api/power/psu-check. Status color always ships with an icon and a title in words. */
  const PSU_ICON = { good: "✓", tight: "!", too_small: "✕" };
  function psuVerdictHtml(v) {
    if (!v || v.state === "not_applicable") return "";
    const w = x => `${Math.round(x).toLocaleString()} W`;
    const parts = [[`Processor${v.cpu && v.cpu.name ? ` (${v.cpu.name})` : ""}`, v.cpu && v.cpu.watts, v.cpu && !v.cpu.known]]
      .concat((v.gpus || []).map(g => [`Graphics (${g.name})`, g.watts, !g.known]))
      .concat([["Rest of the PC (board, memory, drives, fans, USB)", v.rest_watts, false]]);
    const table = `<div class="kvt psu-nums">${parts.filter(p => fin(p[1])).map(([k, x, est]) => `<span>${esc(k)}</span><span class="num">${w(x)}${est ? " (estimate)" : ""}</span>`).join("")}` +
      `<span>Full-load need</span><span class="num"><b>${w(v.need_watts)}</b></span>` +
      `<span>Recommended (need + 20%, rounded up)</span><span class="num">${w(v.recommended_watts)}</span>` +
      (fin(v.rated_watts) ? `<span>Your PSU</span><span class="num"><b>${w(v.rated_watts)}</b></span>` +
        `<span>${v.margin_watts >= 0 ? "Headroom over the need" : "Shortfall"}</span><span class="num">${v.margin_watts >= 0 ? "+" : "−"}${w(Math.abs(v.margin_watts))} (${v.margin_pct >= 0 ? "+" : ""}${v.margin_pct}%)</span>` : "") + `</div>`;
    if (v.state === "no_rating") {
      return `<div class="psu-v idle"><div class="psu-v-h"><b>${esc(v.title)}</b></div><p class="muted">${esc(v.text)}</p>${table}</div>`;
    }
    const top = Math.max(v.rated_watts, v.recommended_watts) * 1.08, pct = x => `${Math.min(100, x / top * 100).toFixed(1)}%`;
    const bar = `<div class="psu-bar" role="img" aria-label="Your PSU ${w(v.rated_watts)}; full-load need ${w(v.need_watts)}; recommended ${w(v.recommended_watts)}">` +
      `<i class="fill" style="width:${pct(v.rated_watts)}"></i><span class="mk need" style="left:${pct(v.need_watts)}"><em>Need ${w(v.need_watts)}</em></span>` +
      `<span class="mk rec" style="left:${pct(v.recommended_watts)}"><em>Recommended ${w(v.recommended_watts)}</em></span></div>`;
    const notes = (v.notes || []).map(n => `<p class="muted">${esc(n)}</p>`).join("");
    return `<div class="psu-v ${esc(v.state)}"><div class="psu-v-h"><span class="psu-v-ic" aria-hidden="true">${PSU_ICON[v.state] || "i"}</span><b>${esc(v.title)}</b></div>` +
      `<p>${esc(v.text)}</p>${bar}${table}${notes}<p class="muted">Based on the makers' published power limits for the detected parts, not a measurement. Overclocking adds to the need.</p></div>`;
  }

  const api = { rate, bytes, sensorBanner, missingReading, benchHtml, writersHtml, writerDetail, liveHtml, overviewPill, writerSentence, psuVerdictHtml };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.SentinelPanels = api;
})(typeof window !== "undefined" ? window : globalThis);
