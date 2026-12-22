/* PC Sentinel fan animation: what each fan row shows and how fast its blade turns, on any PC.

   Why fans looked frozen on some PCs:
   - Windows "Animation effects" off (common on laptops and "best performance" setups) turns on
     prefers-reduced-motion, and the page then stopped every fan with no sign that it was still spinning.
   - Fans with no speed sensor (control signal only) or a missing reading had no RPM, so they read as 0.
   - Real RPM mapped straight to degrees per second turned faster than the screen refresh can show: a 4-blade
     fan above about 2,400 RPM strobes and looks still or backwards (the wagon-wheel effect).
   Now: Full motion maps RPM onto a range the eye can follow; Reduced (the app setting or Windows) keeps a slow
   turn so a spinning fan still reads as spinning; Off shows a still blade plus words. Stopped and sensorless
   fans say so in words instead of sitting frozen. Pure functions, exported for node tests. */
(function (root) {
  "use strict";
  const fin = v => typeof v === "number" && Number.isFinite(v);
  const MAX_FULL = 720;    // degrees per second: two turns a second, well inside what 60 Hz can draw for 4+ blades
  const MIN_FULL = 120;    // a slow fan still visibly turns
  const MAX_REDUCED = 90;  // a quarter turn a second: motion that shows state without sweeping
  const FULL_AT_RPM = 3000;

  /* spinning | stopped | control_only | no_sensor */
  function fanState(f) {
    if (!f) return "no_sensor";
    const rpm = fin(f.rpm) ? f.rpm : null, duty = fin(f.duty_pct) ? f.duty_pct : null;
    if (rpm == null) return duty == null ? "no_sensor" : "control_only";
    if (rpm < 50 || f.spinning === false) return "stopped";
    return "spinning";
  }

  /* Blade speed for one fan at a motion level ("full" | "reduced" | "off"). A control-only fan whose control
     signal is above zero turns slowly in proportion, since it is being driven but reports no speed. */
  function degPerSecond(f, level) {
    if (level === "off") return 0;
    const state = fanState(f);
    let full = 0;
    if (state === "spinning") {
      full = Math.max(MIN_FULL, MAX_FULL * Math.pow(Math.min(1, f.rpm / FULL_AT_RPM), 0.6));
    } else if (state === "control_only" && f.duty_pct > 0) {
      full = Math.max(MIN_FULL / 2, MAX_FULL * 0.5 * Math.min(1, f.duty_pct / 100));
    }
    if (!full) return 0;
    return level === "reduced" ? Math.min(MAX_REDUCED, full / 4) : full;
  }

  /* The words under the number, so the state never depends on motion or color alone. */
  function fanLabel(f, level) {
    const state = fanState(f);
    if (state === "no_sensor") return { value: "–", unit: "No speed sensor" };
    if (state === "control_only") return { value: fin(f.duty_pct) ? `${Math.round(f.duty_pct)}%` : "–", unit: "Control only, no RPM" };
    if (state === "stopped") return { value: "0", unit: "RPM · stopped" };
    return { value: null, unit: level === "off" ? "RPM · spinning" : "RPM" };
  }

  /* Next blade angle, wrapped to one turn. dt is capped so a background tab never jumps. */
  function advance(angle, f, level, dtSeconds) {
    const dt = Math.max(0, Math.min(0.1, fin(dtSeconds) ? dtSeconds : 0));
    return ((fin(angle) ? angle : 0) + degPerSecond(f, level) * dt) % 360;
  }

  const api = { fanState, degPerSecond, fanLabel, advance, MAX_FULL, MAX_REDUCED };
  if (typeof module === "object" && module.exports) module.exports = api;
  root.FanMotion = api;
})(typeof window === "object" ? window : globalThis);
