//! Per-taskbar render acknowledgements and stable placement, without Windows calls.
use std::collections::HashSet;
#[derive(Default)]
pub struct ShellRefresh { active: bool, until: u64 }
impl ShellRefresh {
    pub fn update(&mut self, shell: bool, now_ms: u64) -> bool {
        if shell && !self.active { self.until = now_ms.saturating_add(600); }
        self.active = shell;
        shell && now_ms <= self.until
    }
}
/// Only Windows' own Start/search/notification hosts qualify, never arbitrary full-screen apps.
pub fn shell_surface_path(path: &str, windows: &str) -> bool {
    let path = path.replace('/', "\\").to_ascii_lowercase();
    let root = windows.replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase();
    path.starts_with(&(root + "\\systemapps\\")) && matches!(path.rsplit('\\').next(),
        Some("startmenuexperiencehost.exe" | "searchhost.exe" | "shellexperiencehost.exe"))
}
pub fn task_view_surface(path: &str, windows: &str, class: &str) -> bool {
    let path = path.replace('/', "\\").to_ascii_lowercase();
    let root = windows.replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase();
    path == root + "\\explorer.exe"
        && matches!(class, "MultitaskingViewFrame" | "XamlExplorerHostIslandWindow")
}
pub fn switcher_requested(event_pending: bool, visible: bool, alt_down: bool, _win_down: bool) -> bool {
    // Alt preflight precedes Windows building its switcher; Start/Win alone must not restore.
    event_pending || visible || alt_down
}

/// The strip rides the native bar: it is drawn while a real part of the bar is on screen
/// (more than the 2 px sliver Explorer leaves when it retracts), at the bar's own top edge,
/// so it slides in and out with Explorer's animation instead of popping in or lingering.
pub fn bar_on_screen(window_visible: bool, native_height: i32, width: i32, on_screen_height: i32) -> bool {
    window_visible && native_height > 0 && width > native_height && on_screen_height * 8 > native_height
}
/// The last button measurement still places the strip when only the bar's height moved
/// (an auto-hide slide): same horizontal bounds and the same DPI scale. Display only;
/// coverage keeps its own freshness rule outside the slide grace.
pub fn geometry_reusable(measured_at: Option<u64>, measured: (i32,i32), now: (i32,i32), old_scale: f64, new_scale: f64) -> bool {
    measured_at.is_some() && measured == now && (old_scale - new_scale).abs() < 0.001
}
/// How the tracker waits before its next pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace { Frame, Millis(u64) }
/// One pass per composed frame while the bar moves, is part-way on screen or the pointer
/// is at its edge; a quick poll while an auto-hidden bar may start retracting; else idle.
pub fn tracker_pace(moving: bool, partial: bool, at_edge: bool, may_retract: bool) -> Pace {
    if moving || partial || at_edge { Pace::Frame } else if may_retract { Pace::Millis(16) } else { Pace::Millis(80) }
}

#[test]
fn the_strip_rides_the_bar_from_its_first_frames() {
    assert!(!bar_on_screen(true,48,2560,2),"the retracted sliver draws nothing");
    assert!(bar_on_screen(true,48,2560,7),"a sliding bar shows the strip early");
    assert!(bar_on_screen(true,48,2560,48));
    assert!(!bar_on_screen(false,48,2560,48));
    assert!(geometry_reusable(Some(5),(0,2560),(0,2560),1.0,1.0));
    assert!(!geometry_reusable(None,(0,2560),(0,2560),1.0,1.0));
    assert!(!geometry_reusable(Some(5),(0,1920),(0,2560),1.0,1.0));
    assert!(!geometry_reusable(Some(5),(0,2560),(0,2560),1.0,1.25));
    assert_eq!(tracker_pace(true,false,false,false),Pace::Frame);
    assert_eq!(tracker_pace(false,true,false,false),Pace::Frame);
    assert_eq!(tracker_pace(false,false,true,false),Pace::Frame);
    assert_eq!(tracker_pace(false,false,false,true),Pace::Millis(16));
    assert_eq!(tracker_pace(false,false,false,false),Pace::Millis(80));
}

/// Physical-pixel popup bounds on the button's monitor, including negative monitor origins.
pub fn menu_rect(anchor: (i32,i32), work: (i32,i32,i32,i32), wanted: (i32,i32), gap: i32) -> (i32,i32,i32,i32) {
    let (left,top,right,bottom) = (i64::from(work.0),i64::from(work.1),i64::from(work.2),i64::from(work.3));
    let w = i64::from(wanted.0).max(1).min((right-left).max(1));
    let h = i64::from(wanted.1).max(1).min((bottom-top).max(1));
    let x = (i64::from(anchor.0)-w).clamp(left,(right-w).max(left));
    let y = (i64::from(anchor.1)-h-i64::from(gap.max(0))).clamp(top,(bottom-h).max(top));
    (x as i32,y as i32,w as i32,h as i32)
}

/// Stabilizes recovery, while visibility failures always restore native buttons immediately.
#[derive(Default)]
pub struct HidingStability { ready_since: Option<u64> }
impl HidingStability {
    pub const RECOVERY_MS: u64 = 1500;
    pub fn allow(&mut self, ready: bool, now_ms: u64) -> bool {
        if !ready { self.ready_since = None; return false; }
        let since = self.ready_since.get_or_insert(now_ms);
        now_ms.saturating_sub(*since) >= Self::RECOVERY_MS
    }
    /// A native switcher session pauses hiding but says nothing about the Dock's health,
    /// so it keeps the stable window: hiding resumes the moment the switcher closes.
    pub fn allow_unless_switching(&mut self, ready: bool, switching: bool, now_ms: u64) -> bool {
        if switching { return false; }
        self.allow(ready, now_ms)
    }
    pub fn active(&self, now_ms: u64) -> bool {
        self.ready_since.is_some_and(|since| now_ms.saturating_sub(since) >= Self::RECOVERY_MS)
    }
}

#[derive(Clone, Debug)]
pub struct Surface {
    pub taskbar: isize,
    pub hwnd: isize,
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub rendered: HashSet<isize>,
    pub rendered_at: Option<u64>,
    pub shown: bool,
    pub shelf: bool,
    pub room: u32,
    pub geometry: Option<crate::dock_layout::TaskbarGeom>,
    pub expected_generation: u64,
    pub rendered_generation: u64,
    pub required: bool,
    /// Uptime ms until which a hidden strip still counts as covering its taskbar:
    /// the auto-hidden bar is slid off screen (no native button is visible at all),
    /// or it just slid up and the strip is being placed. Refreshed by the tracker
    /// every pass, so a stalled tracker expires it and coverage fails closed.
    pub parked_until: u64,
}
impl Surface {
    pub fn new(taskbar: isize, hwnd: isize, label: String) -> Self {
        Self { required: !label.ends_with("-left"), expected_generation: 0, rendered_generation: 0, taskbar, hwnd, label, width: 60, height: 48, rendered: HashSet::new(), rendered_at: None, shown: false, shelf: false, room: 0, geometry: None, parked_until: 0 }
    }
    pub fn fresh(&self, now: u64) -> bool {
        self.rendered_at.is_some_and(|at| now.saturating_sub(at) < 5)
    }
    /// Its auto-hidden bar is off screen, sliding, or just settled: placement and
    /// measurement checks are relaxed for this short window (render checks are not).
    pub fn in_grace(&self, now_ms: u64) -> bool { now_ms < self.parked_until }
    /// Hidden only because its auto-hidden taskbar is retracted (or still rising).
    pub fn parked(&self, now_ms: u64) -> bool { !self.shown && self.in_grace(now_ms) }
    /// The strip is on screen, or nobody can see this taskbar's buttons right now.
    pub fn display_ok(&self, now_ms: u64) -> bool { self.shown || self.parked(now_ms) }
}

/// How long one tracker observation of a retracted bar stays valid.
pub const PARK_TTL_MS: u64 = 400;
/// Time a bar that just slid up has to get its strip placed before it counts as uncovered.
pub const RAISE_GRACE_MS: u64 = 900;
/// An auto-hidden taskbar slid off screen: the window exists and is visible to Windows,
/// but less than half of it is on its monitor. Such a bar shows no buttons to anyone.
#[cfg(test)]
pub fn taskbar_retracted(window_visible: bool, native_height: i32, width: i32, on_screen_height: i32) -> bool {
    window_visible && native_height > 0 && width > native_height && on_screen_height < native_height / 2
}
/// Next `parked_until` for one tracker pass.
pub fn next_parked_until(previous: u64, retracted: bool, was_retracted: bool, now_ms: u64) -> u64 {
    if retracted { now_ms.saturating_add(PARK_TTL_MS) }
    else if was_retracted { now_ms.saturating_add(RAISE_GRACE_MS) }
    else { previous }
}

/// Verify the complete native-taskbar topology before global acknowledgement.
/// `expected` entries are (taskbar HWND, expected generation, paired mode).
/// This checks expected_generation only; caller checks native rectangles,
/// visibility, freshness and rendered_generation separately.
/// Optional LEFT surfaces are ignored in fallback while the tracker retires them.
pub fn topology_matches(surfaces: &[Surface], expected: &[(isize, u64, bool)]) -> bool {
    if expected.is_empty() { return false; }
    let mut taskbars = HashSet::new();
    if expected.iter().any(|&(tb, _, _)| !taskbars.insert(tb))
        || surfaces.iter().any(|s| !taskbars.contains(&s.taskbar)) { return false; }
    expected.iter().all(|&(tb, generation, paired)| {
        if !paired && generation != 0 { return false; }
        let required: Vec<_> = surfaces.iter().filter(|s| s.taskbar == tb && s.required).collect();
        let left = required.iter().filter(|s| s.label.ends_with("-left")).count();
        let right = required.len() - left;
        right == 1 && left == usize::from(paired)
            && required.iter().all(|s| s.expected_generation == generation)
    })
}

/// Union the required siblings within each physical taskbar, then intersect
/// across taskbars. Caller must separately verify expected labels exist.
/// A known taskbar with no required surface, any stale required sibling, or a
/// mixed/mismatched generation fails closed. Optional surfaces contribute nothing.
#[cfg(test)]
pub fn acknowledged(surfaces: &[Surface], now: u64) -> Vec<isize> {
    acknowledged_at(surfaces, now, 0)
}
/// As `acknowledged`, but a taskbar whose strips are all parked (retracted auto-hide bar)
/// shows nothing to anyone, so it does not narrow what visible taskbars acknowledge.
/// When every taskbar is parked, the union of what they rendered stays hidden; the
/// first bar that slides up must render its own set within the raise grace.
pub fn acknowledged_at(surfaces: &[Surface], now: u64, now_ms: u64) -> Vec<isize> {
    let mut groups = std::collections::BTreeMap::<isize, Vec<&Surface>>::new();
    for s in surfaces { groups.entry(s.taskbar).or_default().push(s); }
    let mut intersection: Option<HashSet<isize>> = None;
    let mut parked_union: HashSet<isize> = HashSet::new();
    for siblings in groups.values() {
        let required: Vec<_> = siblings.iter().copied().filter(|s|s.required).collect();
        let Some(first) = required.first() else {return vec![]};
        let generation = first.expected_generation;
        if required.iter().any(|s| !s.display_ok(now_ms) || !s.fresh(now)
            || s.rendered_at.is_some_and(|at|at > now)
            || s.expected_generation != generation || s.rendered_generation != generation) { return vec![]; }
        let union: HashSet<_> = required.iter().flat_map(|s|s.rendered.iter().copied()).collect();
        if required.iter().all(|s|s.parked(now_ms)) { parked_union.extend(union); continue; }
        match &mut intersection {None=>intersection=Some(union),Some(result)=>result.retain(|h|union.contains(h))}
    }
    let mut result:Vec<_> = intersection.unwrap_or(parked_union).into_iter().collect();
    result.sort_unstable();result
}

#[derive(Default)]
pub struct SwitcherPause { until: Option<u64>, down: bool }
impl SwitcherPause {
    /// Restore on the first modifier sample and keep native buttons until the switcher's selection settles.
    pub fn update(&mut self, down: bool, now_ms: u64) -> (bool, bool) {
        let restore = down && !self.down;
        self.down = down;
        if down { self.until = Some(now_ms.saturating_add(300)); }
        (restore, self.until.is_some_and(|until| now_ms <= until))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub fits: bool,
    pub shelf: bool,
}
#[cfg(windows)]
impl Placement {
    pub fn matches_native_rect(&self, (left,top,right,bottom):(i32,i32,i32,i32))->bool {
        left==self.x && top==self.y && i64::from(right)-i64::from(left)==i64::from(self.width)
            && i64::from(bottom)-i64::from(top)==i64::from(self.height)
    }
}

/// Longest z-order walk above a strip. The topmost band is short; a longer walk
/// means the strip lost its topmost position, which also needs a re-raise.
pub const Z_ORDER_WALK_LIMIT: usize = 512;

/// True when the strip's own taskbar sits above it in the z-order. `above` lists the
/// windows above the strip, nearest first. Clicking the taskbar (an empty area, a native
/// button, the clock or tray icons) activates Shell_TrayWnd, which Windows raises over
/// every older topmost window, so an unchanged strip ends up hidden behind its taskbar
/// while its apps' native buttons stay hidden.
pub fn taskbar_above(above: impl IntoIterator<Item = isize>, taskbar: isize) -> bool {
    let mut walked = 0usize;
    for hwnd in above {
        if hwnd == taskbar { return true; }
        walked += 1;
        if walked >= Z_ORDER_WALK_LIMIT { return true; }
    }
    false
}

/// A persistent strip follows the native taskbar and yields to full-screen windows.
pub fn can_reuse_menu(only_menu:bool,width:u32,previous:(i32,i32),current:(i32,i32),old_scale:f64,new_scale:f64,age:Option<u64>)->bool {
    only_menu && (40..=68).contains(&width) && previous==current && (old_scale-new_scale).abs()<0.001 && age.is_some_and(|n|n<=5000)
}
#[test]
fn reuse_is_only_for_a_matching_short_lived_menu() {
    let can=|alone,width,right,age|can_reuse_menu(alone,width,(0,2560),(0,right),1.,1.,age);
    assert!(can(true,52,2560,Some(2300)));
    assert!(!can(false,52,2560,Some(2300)));
    assert!(!can(true,138,2560,Some(2300)));
    assert!(!can(true,52,1920,Some(2300)));
    assert!(!can(true,52,2560,Some(5001)));
    assert!(!can(true,52,2560,None));
}

pub fn covers_monitor(r:(i32,i32,i32,i32),m:(i32,i32,i32,i32),zoomed:bool,framed:bool)->bool {
    let covers=r.0<=m.0 && r.1<=m.1 && r.2>=m.2 && r.3>=m.3;
    covers && !(zoomed && (framed || (r.0<m.0 && r.1<m.1 && r.2>m.2 && r.3>m.3)))
}

#[test]
fn maximized_browser_on_auto_hide_is_not_a_fullscreen_game(){
    let m=(0,0,2560,1440);
    for framed in [false,true] {assert!(!covers_monitor((-8,-8,2568,1448),m,true,framed));}
    assert!(!covers_monitor(m,m,true,true));
    assert!(covers_monitor(m,m,false,false));
    assert!(covers_monitor(m,m,true,false));
    assert!(!covers_monitor((0,0,1200,1000),m,false,false));
    assert!(!covers_monitor((-1450,-456,10,2124),(-1440,-446,0,2114),true,true));
}

pub fn strip_visible(taskbar_visible: bool, fullscreen: bool, fits: bool, requested: bool) -> bool {
    taskbar_visible && !fullscreen && fits && requested
}

/// Place the persistent strip in physical taskbar coordinates. Width requests are
/// CSS pixels; page overflow handles requests larger than the safe native gap.
/// A usable menu-only strip needs 44 CSS pixels (a native-sized 40px button plus padding). Smaller
/// requests are raised to that minimum. Unusable spans return zero width and
/// `fits = false`, so callers must retain native buttons and hide the strip.
/// Menu heights deliberately have no input here: transient popups cannot resize
/// or relocate the persistent strip. No placement ever authorizes a shelf.
pub fn place_in_taskbar(left: i32, top: i32, right: i32, bottom: i32,
                        gap_x: i32, gap_right: i32, scale: f64,
                        requested_w: u32) -> Placement {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    // Widen before subtraction, including for malformed or extreme rectangles.
    let end = right.max(left);
    let x = gap_x.clamp(left, end);
    let safe_end = gap_right.clamp(left, end).max(x);
    let span = (i64::from(safe_end) - i64::from(x)).min(i64::from(i32::MAX));
    let native_height = (i64::from(bottom) - i64::from(top)).clamp(0, i64::from(i32::MAX));
    let minimum = (44.0 * scale).ceil();
    let height = native_height.min((48.0 * scale).floor() as i64) as i32;
    let fits = span as f64 >= minimum && height > 0;
    let width = if fits {
        ((f64::from(requested_w) * scale).ceil().max(minimum).min(span as f64)) as i32
    } else { 0 };
    Placement { x, y: top, width, height, fits, shelf: false }
}

#[cfg(test)]
mod tests {
    /// Owner bug 9 and defect 4: Alt+Tab restored every button and the 1.5 s stability
    /// window then started over, so apps showed twice for seconds. A switcher session pauses
    /// hiding without resetting stability; a health failure still resets it.
    #[test]
    fn a_switcher_session_does_not_restart_the_stability_wait() {
        let mut s = HidingStability::default();
        assert!(!s.allow(true, 0));
        assert!(s.allow(true, HidingStability::RECOVERY_MS));
        assert!(!s.allow_unless_switching(true, true, 1600), "no hiding while the switcher is open");
        assert!(!s.allow_unless_switching(false, true, 1700), "switcher flags are not a health failure");
        assert!(s.allow_unless_switching(true, false, 1800), "hiding resumes as soon as the switcher closes");
        assert!(!s.allow_unless_switching(false, false, 1900), "a real failure still resets");
        assert!(!s.allow(true, 2000) && s.allow(true, 2000 + HidingStability::RECOVERY_MS));
    }

    use super::*;
    #[cfg(windows)]
    #[test]
    fn dpi_suggested_resize_must_not_count_as_the_requested_physical_placement() {
        let wanted=Placement{x:-1016,y:2054,width:210,height:60,fits:true,shelf:false};
        assert!(!wanted.matches_native_rect((-1016,2054,-753,2129)),"125-percent suggested resize extends outside the measured 60px taskbar");
        assert!(wanted.matches_native_rect((-1016,2054,-806,2114)));
        assert!(!wanted.matches_native_rect((-1015,2054,-805,2114)),"moved native controls also require reflow");
    }
    /// Opening and closing a folder only changes the requested width. The strip must stay
    /// inside its taskbar and keep fitting, so a folder can never cost coverage and
    /// hand the grouped apps back to the native taskbar.
    #[test]
    fn opening_and_closing_a_folder_resizes_the_strip_inside_its_taskbar() {
        let (left,top,right,bottom)=(0,1392,2560,1440);
        let closed=place_in_taskbar(left,top,right,bottom,1437,2072,1.0,128);
        let open=place_in_taskbar(left,top,right,bottom,1437,2072,1.0,400);
        let huge=place_in_taskbar(left,top,right,bottom,1437,2072,1.0,1800);
        for p in [closed,open,huge] {
            assert!(p.fits);assert_eq!(p.x,1437);assert!(p.x+p.width<=2072);assert_eq!((p.y,p.height),(top,48));
        }
        assert_eq!((closed.width,open.width,huge.width),(128,400,2072-1437));
    }
    #[test]
    fn a_taskbar_click_that_raises_the_taskbar_over_the_strip_is_detected() {
        let (taskbar,tooltip,menu)=(100,7,8);
        assert!(!taskbar_above([tooltip,menu],taskbar),"newer topmost popups above the strip are not a covered strip");
        assert!(taskbar_above([tooltip,taskbar,menu],taskbar),"Shell_TrayWnd activated by a click covers the strip");
        assert!(!taskbar_above(std::iter::empty(),taskbar),"a strip at the top of the topmost band is visible");
        assert!(taskbar_above(1000..,taskbar),"an unbounded walk means the strip lost topmost and must be raised");
    }
    #[test]
    fn shell_z_order_refresh_is_bounded_and_restarts_on_next_start_open() {
        let mut refresh = ShellRefresh::default();
        assert!(!refresh.update(false,0));
        assert!(refresh.update(true,10));
        assert!(refresh.update(true,610));
        assert!(!refresh.update(true,611));
        assert!(!refresh.update(false,700));
        assert!(refresh.update(true,800));
        assert!(!refresh.update(true,1401));
    }
    #[test]
    fn start_is_a_shell_surface_but_fullscreen_applications_are_not() {
        assert!(shell_surface_path("C:\\Windows\\SystemApps\\StartPackage\\StartMenuExperienceHost.exe", "C:\\Windows"));
        assert!(shell_surface_path("C:\\WINDOWS\\SystemApps\\CBS\\SearchHost.exe", "C:\\Windows"));
        assert!(!shell_surface_path("C:\\Games\\game.exe", "C:\\Windows"));
        assert!(!shell_surface_path("C:\\Temp\\StartMenuExperienceHost.exe", "C:\\Windows"));
        assert!(!shell_surface_path("C:\\Windows\\SystemAppsFake\\StartMenuExperienceHost.exe", "C:\\Windows"));
    }
    #[test]
    fn task_view_is_distinct_from_fullscreen_file_explorer_and_other_apps() {
        for class in ["MultitaskingViewFrame","XamlExplorerHostIslandWindow"] {
            assert!(task_view_surface("C:\\Windows\\explorer.exe","C:\\Windows",class));
            assert!(!task_view_surface("C:\\Temp\\explorer.exe","C:\\Windows",class));
            assert!(!task_view_surface("C:\\Games\\game.exe","C:\\Windows",class));
        }
        assert!(!task_view_surface("C:\\Windows\\explorer.exe","C:\\Windows","CabinetWClass"));
    }
    #[test]
    fn windows_key_does_not_restore_but_alt_preflights_before_switcher_activation() {
        assert!(!switcher_requested(false,false,false,true));
        assert!(switcher_requested(false,false,true,false));
        assert!(switcher_requested(true,false,false,false));
        assert!(switcher_requested(false,true,false,false));
        let mut pause = SwitcherPause::default();
        for now in (0..200_000).step_by(20) {
            let modifier = now % 500 < 200;
            assert_eq!(pause.update(switcher_requested(false,false,false,modifier),now),(false,false));
        }
    }
    #[test]
    fn transient_menu_is_bounded_on_each_monitors_work_area() {
        for left in [-3840,-1920,0,2560] {
            for scale in [1.0,1.25,1.5,2.0] {
                for (width,height) in [(1920,1032),(800,552),(280,240)] {
                    let (x,y,w,h) = menu_rect((left+width-4,height),(left,0,left+width,height),
                        ((320.0*scale) as i32,(440.0*scale) as i32),8);
                    assert!(x>=left && y>=0 && x+w<=left+width && y+h<=height);
                    assert!(w>0 && h>0);
                }
            }
        }
    }
    #[test]
    fn transient_health_and_overlay_changes_cannot_repeatedly_rehide_native_buttons() {
        let mut gate = HidingStability::default();
        let mut last = false;
        let mut transitions = 0;
        for now in (0..5000).step_by(100) {
            let ready = now % 400 >= 200;
            let hide = gate.allow(ready, now);
            if hide != last { transitions += 1; }
            assert!(!hide || ready, "unavailable replacement must restore immediately");
            last = hide;
        }
        assert_eq!(transitions, 0, "short recovery intervals cannot trigger restore/hide storms");
    }
    #[test]
    fn hidden_taskbars_and_fullscreen_apps_never_get_an_independent_overlay() {
        for taskbar in [false, true] {
            for fullscreen in [false, true] {
                for fits in [false, true] {
                    for requested in [false, true] {
                        assert_eq!(strip_visible(taskbar, fullscreen, fits, requested),
                            taskbar && !fullscreen && fits && requested);
                    }
                }
            }
        }
        assert!(!strip_visible(false, false, true, true), "auto-hide cannot create a floating Dock");
        assert!(!strip_visible(true, true, true, true), "full-screen apps retain their screen");
    }
    #[test]
    fn all_screens_must_acknowledge_before_global_hiding() {
        let mut a = Surface::new(1, 11, "taskbar".into());
        let mut b = Surface::new(2, 22, "taskbar-2".into());
        a.shown = true; a.rendered_at = Some(10); a.rendered.extend([1, 2]);
        b.shown = true; b.rendered_at = Some(10); b.rendered.extend([2, 3]);
        assert_eq!(acknowledged(&[a.clone(), b.clone()], 11), vec![2]);
        b.rendered_at = None;
        assert!(acknowledged(&[a.clone(), b], 11).is_empty());
        assert!(acknowledged(&[a], 15).is_empty());
        assert!(acknowledged(&[], 10).is_empty());
    }
    #[test]
    fn windows_switcher_restores_once_and_blocks_rehiding_through_key_release() {
        let mut pause = SwitcherPause::default();
        assert_eq!(pause.update(false, 0), (false, false));
        assert_eq!(pause.update(true, 20), (true, true));
        assert_eq!(pause.update(true, 40), (false, true));
        assert_eq!(pause.update(false, 60), (false, true));
        assert_eq!(pause.update(false, 339), (false, true));
        assert_eq!(pause.update(false, 341), (false, false));
        assert_eq!(pause.update(true, 360), (true, true));
    }
    #[test]
    fn narrow_gaps_fail_closed_and_exact_minimum_fits_at_all_dpis() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for gap in [0, 14, 43] {
                let p = place_in_taskbar(0, 1000, 1920, 1100, 100, 100 + gap, scale, 400);
                assert!(!p.fits);
                assert_eq!(p.width, 0);
                assert!(!p.shelf);
                assert!(p.height >= 0 && p.height <= 100);
            }
            let minimum = (44.0_f64 * scale).ceil() as i32;
            assert!(!place_in_taskbar(0, 0, 1920, 100, 100, 100 + minimum - 1, scale, 400).fits);
            let p = place_in_taskbar(0, 0, 1920, 100, 100, 100 + minimum, scale, 0);
            assert!(p.fits);
            assert_eq!(p.width, minimum);
        }
    }

    #[test]
    fn restored_buttons_leave_a_usable_menu_in_a_sixty_pixel_gap() {
        let p = place_in_taskbar(0, 0, 1920, 48, 100, 160, 1.0, 400);
        assert!(p.fits);
        assert_eq!(p.width, 60);
        // Placement alone never acknowledges replacement app buttons.
        assert!(acknowledged(&[Surface::new(1, 11, "taskbar".into())], 0).is_empty());
    }
    #[test]
    fn a_complete_switcher_cycle_between_slow_passes_restarts_recovery() {
        let mut gate = HidingStability::default();
        assert!(!gate.allow(true, 0));
        assert!(gate.allow(true, 2100));
        // The fast loop sees the entire pause before the next 700ms pass.
        assert!(!gate.allow(false, 2120));
        assert!(!gate.active(2500));
        assert!(!gate.allow(true, 2800));
        assert!(!gate.active(3500));
        assert!(!gate.allow(true, 4200));
        assert!(gate.allow(true, 4900));
    }
    #[test]
    fn recovery_policy_survives_a_million_simulated_shell_samples() {
        let mut gate = HidingStability::default();
        let mut seed = 0x1357_2468_u64;
        let mut stable_since = None;
        for sample in 0..1_000_000_u64 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let ready = seed >> 60 != 0;
            let now = sample * 20;
            if !ready { stable_since = None; }
            let expected = ready && now.saturating_sub(*stable_since.get_or_insert(now)) >= 1500;
            assert_eq!(gate.allow(ready, now), expected);
        }
    }
    #[test]
    fn stable_recovery_waits_then_restores_immediately_on_failure() {
        let mut gate = HidingStability::default();
        assert!(!gate.allow(true, 100));
        assert!(!gate.allow(true, 1599));
        assert!(gate.allow(true, 1600));
        assert!(!gate.allow(false, 1601));
        assert!(!gate.active(5000));
        assert!(!gate.allow(true, 5000));
        assert!(gate.allow(true, 6500));
    }
    #[test]
    fn wide_gap_clamps_width_and_has_no_shelf_latch() {
        assert!(!place_in_taskbar(0, 672, 1280, 720, 100, 114, 1.0, 400).fits);
        let p = place_in_taskbar(0, 672, 1280, 720, 100, 600, 1.0, 400);
        assert_eq!(p, Placement { x: 100, y: 672, width: 400, height: 48, fits: true, shelf: false });
        let overflow = place_in_taskbar(0, 672, 1280, 720, 100, 600, 1.0, u32::MAX);
        assert_eq!(overflow.width, 500);
        assert_eq!(overflow.height, 48);
    }

    #[test]
    fn strip_stays_inside_taskbar_and_safe_gap_on_both_monitors() {
        for origin in [-3840, -1920, 0, 2560] {
            for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
                for native_height in [0, 1, 32, 48, 72, 120] {
                    for wanted in [0, 30, 78, 400, 1800, u32::MAX] {
                        let left = origin;
                        let right = origin + 1920;
                        let top = -400;
                        let bottom = top + native_height;
                        let p = place_in_taskbar(left, top, right, bottom, left + 100, right - 200, scale, wanted);
                        assert!(p.x >= left + 100);
                        assert!(i64::from(p.x) + i64::from(p.width) <= i64::from(right - 200));
                        assert_eq!(p.y, top);
                        assert!(p.height >= 0 && p.y + p.height <= bottom);
                        assert!(f64::from(p.height) <= 48.0 * scale);
                        assert_eq!(p.fits, native_height > 0);
                        assert!(!p.shelf);
                    }
                }
            }
        }
    }

    #[test]
    fn gap_is_intersected_with_native_bounds() {
        let p = place_in_taskbar(-100, -48, 500, 0, -500, 900, 1.0, 1000);
        assert_eq!(p, Placement { x: -100, y: -48, width: 600, height: 48, fits: true, shelf: false });
        for (gap_x, gap_right) in [(600, 900), (-500, -200), (200, 100)] {
            let p = place_in_taskbar(-100, -48, 500, 0, gap_x, gap_right, 1.0, 400);
            assert!(!p.fits);
            assert_eq!(p.width, 0);
            assert!((-100..=500).contains(&p.x));
        }
    }

    #[test]
    fn invalid_geometry_and_scale_are_safe() {
        for scale in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
            assert_eq!(place_in_taskbar(0, 0, 500, 48, 0, 500, scale, 100),
                       place_in_taskbar(0, 0, 500, 48, 0, 500, 1.0, 100));
        }
        for (left, top, right, bottom) in [(100, 50, 0, 0), (0, 0, 0, 0),
                                         (i32::MIN, i32::MIN, i32::MAX, i32::MAX)] {
            let p = place_in_taskbar(left, top, right, bottom, left, right, 2.0, u32::MAX);
            assert!(p.width >= 0 && p.height >= 0);
            assert!(i64::from(p.x) + i64::from(p.width) <= i64::from(right.max(left)));
            assert!(i64::from(p.y) + i64::from(p.height) <= i64::from(bottom.max(top)));
            assert!(!p.shelf);
        }
    }
}

#[cfg(test)]
mod paired_ack_tests {
    use super::*;
    fn surface(tb:isize,label:&str,ids:&[isize])->Surface{
        let mut s=Surface::new(tb,tb*10,label.into());s.required=true;s.shown=true;s.rendered_at=Some(10);
        s.expected_generation=7;s.rendered_generation=7;s.rendered.extend(ids);s
    }
    #[test] fn sibling_union_then_monitor_intersection(){
        let a=surface(1,"taskbar-left",&[1,2]);let b=surface(1,"taskbar",&[3]);
        let c=surface(2,"taskbar-2-left",&[1,3]);let d=surface(2,"taskbar-2",&[4]);
        assert_eq!(acknowledged(&[a,b,c,d],11),vec![1,3]);
    }
    #[test] fn missing_generation_and_stale_partial_side_fail_closed(){
        for mutation in 0..5{
            let a=surface(1,"taskbar-left",&[1]);let mut b=surface(1,"taskbar",&[2]);
            match mutation{0=>b.rendered_generation=0,1=>b.expected_generation=8,2=>b.rendered_at=None,3=>b.shown=false,_=>b.rendered_at=Some(12)};
            assert!(acknowledged(&[a,b],11).is_empty());
        }
    }
    #[test] fn optional_left_is_ignored_and_empty_required_group_rejects(){
        let optional=Surface::new(1,11,"taskbar-left".into());assert!(!optional.required);
        assert!(acknowledged(&[optional.clone()],11).is_empty());
        let right=surface(1,"taskbar",&[5]);assert_eq!(acknowledged(&[optional.clone(),right.clone()],11),vec![5]);
        let mut other=optional;other.taskbar=2;assert!(acknowledged(&[right,other],11).is_empty());
    }
    #[test] fn legacy_zero_generation_and_required_defaults_work(){
        let mut s=Surface::new(1,11,"taskbar".into());assert!(s.required);assert_eq!(s.expected_generation,0);assert_eq!(s.rendered_generation,0);
        s.shown=true;s.rendered_at=Some(10);s.rendered.insert(9);assert_eq!(acknowledged(&[s],11),vec![9]);
    }
    #[test] fn retracted_auto_hide_bar_keeps_acknowledgement_until_it_expires(){
        let a=surface(1,"taskbar",&[1,2]);let mut b=surface(2,"taskbar-2",&[1]);
        b.shown=false;
        assert!(acknowledged_at(&[a.clone(),b.clone()],11,5_000).is_empty(),"a hidden strip on a visible bar fails closed");
        b.parked_until=next_parked_until(0,true,false,5_000);
        assert_eq!(acknowledged_at(&[a.clone(),b.clone()],11,5_100),vec![1,2],"a retracted bar does not narrow the visible one");
        assert!(acknowledged_at(&[a.clone(),b.clone()],11,5_000+PARK_TTL_MS).is_empty(),"a stalled tracker expires the park");
        b.parked_until=next_parked_until(b.parked_until,false,true,6_000);
        assert_eq!(acknowledged_at(&[a.clone(),b.clone()],11,6_000+RAISE_GRACE_MS-1),vec![1,2]);
        b.shown=true;
        assert_eq!(acknowledged_at(&[a.clone(),b.clone()],11,6_000+RAISE_GRACE_MS+5),vec![1],"once shown, it intersects again");
        b.shown=false;
        assert!(acknowledged_at(&[a,b],11,6_000+RAISE_GRACE_MS).is_empty(),"a raised bar must show its strip within the grace");
    }
    #[test] fn every_bar_retracted_keeps_the_union_of_what_was_rendered(){
        let mut a=surface(1,"taskbar",&[1,2]);let mut b=surface(2,"taskbar-2",&[]);
        a.shown=false;b.shown=false;a.parked_until=1_000;b.parked_until=1_000;
        assert_eq!(acknowledged_at(&[a.clone(),b.clone()],11,900),vec![1,2]);
        b.rendered_generation=3;assert!(acknowledged_at(&[a,b],11,900).is_empty(),"stale generation still fails closed");
    }
    #[test] fn retraction_needs_a_real_mostly_off_screen_bar(){
        assert!(taskbar_retracted(true,60,1440,2));
        assert!(!taskbar_retracted(true,48,2560,48));
        assert!(!taskbar_retracted(false,60,1440,2),"an invisible bar (Explorer restarting) is not parked");
        assert!(!taskbar_retracted(true,0,1440,0));
        assert_eq!(next_parked_until(77,false,false,9_000),77);
    }
}

#[cfg(test)]
mod topology_tests {
    use super::*;
    fn s(tb:isize,left:bool,generation:u64)->Surface {
        let mut s=Surface::new(tb,tb*10,if left{format!("taskbar-{tb}-left")}else{format!("taskbar-{tb}")});
        s.required=true;s.expected_generation=generation;s
    }
    #[test] fn paired_requires_exactly_one_required_sibling_of_each_side(){
        let right=s(1,false,7);let left=s(1,true,7);
        assert!(!topology_matches(&[right.clone()],&[(1,7,true)]));
        assert!(!topology_matches(&[left.clone()],&[(1,7,true)]));
        assert!(topology_matches(&[left.clone(),right.clone()],&[(1,7,true)]));
        assert!(!topology_matches(&[left,right.clone(),right],&[(1,7,true)]));
    }
    #[test] fn missing_native_taskbar_and_unpruned_removed_taskbar_fail(){
        let right=s(1,false,0);
        assert!(!topology_matches(&[right.clone()],&[(1,0,false),(2,0,false)]));
        assert!(!topology_matches(&[right,s(2,false,0)],&[(1,0,false)]));
        assert!(!topology_matches(&[],&[]));
        assert!(!topology_matches(&[],&[(1,0,false)]));
    }
    #[test] fn generations_must_match_expected_on_both_siblings(){
        assert!(!topology_matches(&[s(1,true,7),s(1,false,8)],&[(1,7,true)]));
        assert!(!topology_matches(&[s(1,true,8),s(1,false,8)],&[(1,7,true)]));
        assert!(!topology_matches(&[s(1,false,7)],&[(1,7,false)]));
        assert!(!topology_matches(&[s(1,false,7)],&[(1,0,false)]));
    }
    #[test] fn fallback_ignores_optional_left_but_rejects_required_left(){
        let right=s(1,false,0);let mut left=s(1,true,99);left.required=false;
        assert!(topology_matches(&[right.clone(),left.clone()],&[(1,0,false)]));
        left.required=true;assert!(!topology_matches(&[right,left],&[(1,0,false)]));
    }
    #[test] fn duplicate_expectations_and_optional_replacement_sibling_fail(){
        assert!(!topology_matches(&[s(1,false,0)],&[(1,0,false),(1,0,false)]));
        let mut left=s(1,true,7);left.required=false;
        assert!(!topology_matches(&[left,s(1,false,7)],&[(1,7,true)]));
        assert!(topology_matches(&[s(1,true,7),s(1,false,7),s(2,false,0)],&[(1,7,true),(2,0,false)]));
    }
}
