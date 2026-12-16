"""Run `python tools/dock_stress.py` with Playwright Chromium. No running Dock needed."""
from pathlib import Path

from playwright.sync_api import sync_playwright

UI = Path(__file__).resolve().parents[1] / 'ultra_dock' / 'ui'
ORIGIN = 'https://dock.invalid/'
WAFFLE = 'button[data-cat="__menu"]'
MOCK = r"""
window.makeApp = (name, hwnd, category='Work') => ({
    name, hwnd, category, file:name+'.exe', exe:'C:\\Synthetic\\'+name+'.exe',
    pinned:false, kept:false
});
window.mock = {
    settings:{apps:[makeApp('Alpha',101),makeApp('Beta',202,'Play')],
              config:{order:['Play','Work']}, organize:true, cap:3, cap_max:30, individual_apps:2},
    calls:[], fail:null, result:true, inline:false
};
window.__TAURI__ = {core:{async invoke(cmd,args={}) {
    const m = mock, s = m.settings;
    m.calls.push([cmd,structuredClone(args)]);
    if (cmd === m.fail) throw Error('Synthetic failure: '+cmd);
    switch(cmd) {
      case 'edition_info': return {app:'dock',edition:'Release',ports:{alarm:0},self_update:false};
      case 'dock_settings_get': return structuredClone(s);
      case 'dock_cap_info': return {shown:2};
      case 'get_windows': return {organize:s.organize,order:s.config.order,avail:800,
          layout:{inline_window_list:m.inline},
          windows:s.apps.map(a=>({...a,title:a.name,active:false}))};
      case 'get_icon': return 'data:image/svg+xml,'+encodeURIComponent(
          '<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><rect width="12" height="12"/></svg>');
      case 'set_organize': s.organize=args.on; break;
      case 'set_dock_cap': s.cap=args.cap; break;
      case 'show_dock_menu': if(m.hold) await new Promise(resolve=>m.release=resolve); break;
      case 'activate': case 'app_button_click': return m.result;
      case 'close_dock_menu': case 'open_dock_editor': case 'open_dock_settings':
      case 'show_app_menu': case 'set_strip_width': break;
      default: throw Error('Unexpected IPC: '+cmd);
    }
}}};
"""

CASES = []


def scenario(name, *, strip=False, setup=''):
    def register(test):
        CASES.append((name, 'index.html' if strip else 'dock_menu.html', setup, test))
        return test
    return register


def check(actual, expected):
    if actual != expected:
        raise AssertionError(f'expected {expected!r}, got {actual!r}')


def calls(p, command):
    return p.evaluate('cmd => mock.calls.filter(([c])=>c===cmd).map(([,a])=>a)', command)


def actions(p, *expected):
    check(p.evaluate('''mock.calls.map(([c])=>c).filter(c=>!['edition_info','get_windows',
        'get_icon','set_strip_width','dock_settings_get','dock_cap_info'].includes(c))'''), list(expected))


def app(p, name='Alpha'):
    return p.locator('#folders .folder-app').filter(has_text=name)


def headings(p):
    return p.locator('#folders .folder-section h2').all_text_contents()


def refresh(p, change):
    before = len(calls(p, 'dock_settings_get'))
    p.evaluate('(() => {const apps=mock.settings.apps;' + change + '})()')
    p.clock.run_for(950)
    check(len(calls(p, 'dock_settings_get')) - before, 1)


@scenario('waffle opens before release without duplicate click', strip=True)
def pointer(p):
    p.locator(WAFFLE).hover()
    p.mouse.down()
    actions(p, 'show_dock_menu')
    p.mouse.up()
    actions(p, 'show_dock_menu')


@scenario('waffle Enter and Space', strip=True)
def keyboard(p):
    p.locator(WAFFLE).press('Enter')
    actions(p, 'show_dock_menu')
    p.keyboard.press('Space')
    actions(p, 'show_dock_menu', 'show_dock_menu')


@scenario('waffle context click', strip=True)
def context(p):
    p.locator(WAFFLE).click(button='right')
    actions(p, 'show_dock_menu')


@scenario('rapid waffle clicks while opening and after recovery', strip=True)
def burst(p):
    p.evaluate('mock.hold=true')
    button = p.locator(WAFFLE)
    button.click(click_count=8)
    actions(p, 'show_dock_menu')
    p.evaluate('mock.hold=false; mock.release()')
    button.click()
    actions(p, 'show_dock_menu', 'show_dock_menu')


@scenario('strip click targets selected app only', strip=True)
def strip_click(p):
    p.locator('.win[data-h="202"]').click()
    actions(p, 'app_button_click')
    check(calls(p, 'app_button_click'), [{'hwnd': 202}])


@scenario('strip right click sends named app menu', strip=True)
def strip_context(p):
    p.locator('.win[data-h="101"]').click(button='right')
    actions(p, 'show_app_menu')
    check(calls(p, 'show_app_menu'), [{'exe': r'C:\Synthetic\Alpha.exe', 'hwnd': 101,
                                      'folder': None, 'folderExes': None}])


@scenario('folder context menu contains only its members', strip=True,
          setup="mock.settings.apps.push(makeApp('Gamma',303))")
def folder_context(p):
    p.locator('.grp[data-cat="Work"]').click(button='right')
    actions(p, 'show_app_menu')
    check(calls(p, 'show_app_menu'), [{'exe': None, 'hwnd': None, 'folder': 'Work',
                                      'folderExes': [r'C:\Synthetic\Alpha.exe', r'C:\Synthetic\Gamma.exe']}])


@scenario('inline picker selects second same-exe window', strip=True,
          setup="mock.inline=true; mock.settings.apps.push({...mock.settings.apps[0],hwnd:303,name:'Second'})")
def picker(p):
    p.locator('.win[data-h="101"]').click()
    actions(p)
    p.get_by_role('menuitem', name='Second').click()
    actions(p, 'activate')
    check(calls(p, 'activate'), [{'hwnd': 303}])


@scenario('configured order, pinned and kept apps',
          setup="mock.settings.apps.push({...makeApp('Gamma',303),kept:true},{...makeApp('Delta',404),pinned:true})")
def groups(p):
    check(headings(p), ['Play', 'Work', 'On the taskbar'])
    check(p.locator('.folder-section').last.locator('.folder-app span').all_text_contents(), ['Gamma', 'Delta'])
    app(p, 'Delta').click()
    check(calls(p, 'activate'), [{'hwnd': 404}])


@scenario('decoded icon click activates then closes', setup="mock.settings.apps[0].name='Alpha & Notes'")
def icon(p):
    img = app(p, 'Alpha & Notes').locator('img')
    check(img.evaluate('i=>i.naturalWidth'), 12)
    check(any(a['target'] == r'C:\Synthetic\Alpha.exe' and a['hwnd'] == 101 for a in calls(p, 'get_icon')), True)
    img.click()
    actions(p, 'activate', 'close_dock_menu')
    check(calls(p, 'activate'), [{'hwnd': 101}])


@scenario('keyboard activation despite failed icons', setup="mock.fail='get_icon'")
def fallback(p):
    check(app(p, 'Beta').locator('img').count(), 0)
    app(p, 'Beta').press('Enter')
    actions(p, 'activate', 'close_dock_menu')
    check(calls(p, 'activate'), [{'hwnd': 202}])


def unavailable(p):
    status = p.locator('#status')
    check(status.is_visible() and bool(status.inner_text().strip()), True)


@scenario('reject reused handle with different executable')
def reused(p):
    p.evaluate("mock.settings.apps[0]=makeApp('Impostor',101)")
    app(p).click()
    actions(p)
    unavailable(p)


@scenario('reject replacement window of same executable')
def replaced(p):
    p.evaluate('mock.settings.apps[0].hwnd=909')
    app(p).click()
    actions(p)
    unavailable(p)


@scenario('false activation keeps menu open for retry')
def retry(p):
    p.evaluate('mock.result=false')
    app(p).click()
    actions(p, 'activate')
    unavailable(p)
    p.evaluate('mock.result=true')
    app(p, 'Beta').click()
    actions(p, 'activate', 'activate', 'close_dock_menu')
    check(calls(p, 'activate'), [{'hwnd': 101}, {'hwnd': 202}])


@scenario('rejected activation reports failure without closing', setup="mock.fail='activate'")
def rejected(p):
    app(p).click()
    actions(p, 'activate')
    unavailable(p)


@scenario('inline actions: Escape cancels then closes')
def escape(p):
    app(p).click(button='right')
    check(p.locator('.folder-actions').is_visible(), True)
    actions(p)
    p.keyboard.press('Escape')
    check(p.locator('.folder-actions').is_visible(), False)
    actions(p)
    p.keyboard.press('Escape')
    actions(p, 'close_dock_menu')


@scenario('inline Edit folders opens editor, not app')
def edit(p):
    app(p, 'Beta').click(button='right')
    p.locator('.folder-actions').get_by_role('button', name='Edit folders').click()
    actions(p, 'open_dock_editor', 'close_dock_menu')


@scenario('group switch flattens then restores folders')
def toggle(p):
    switch = p.locator('#grouping')
    switch.click()
    check(switch.get_attribute('aria-checked'), 'false')
    check(headings(p), ['Open apps'])
    check(p.locator('.folder-app').count(), 2)
    switch.press('Space')
    check(headings(p), ['Play', 'Work'])
    check(calls(p, 'set_organize'), [{'on': False}, {'on': True}])


@scenario('failed grouping save rolls back', setup="mock.fail='set_organize'")
def rollback(p):
    switch = p.locator('#grouping')
    switch.click()
    actions(p, 'set_organize')
    check(switch.get_attribute('aria-checked'), 'true')
    check(headings(p), ['Play', 'Work'])
    unavailable(p)


@scenario('live addition becomes clickable')
def add(p):
    check(app(p, 'Gamma').count(), 0)
    refresh(p, "apps.push(makeApp('Gamma',303))")
    app(p, 'Gamma').click()
    check(calls(p, 'activate'), [{'hwnd': 303}])


@scenario('live removal drops empty category')
def remove(p):
    app(p, 'Beta').focus()
    refresh(p, 'apps.pop()')
    check(headings(p), ['Work'])
    check(app(p, 'Beta').count(), 0)
    check(app(p).is_visible(), True)


@scenario('live transition to zero apps clears stale buttons')
def empty(p):
    check(p.locator('.folder-app').count(), 2)
    refresh(p, 'apps.length=0')
    check(p.locator('.folder-app').count(), 0)
    check(p.locator('#grouping').is_enabled(), True)


@scenario('live regroup merges categories without changing target')
def regroup(p):
    refresh(p, "apps[0].category='Play'")
    check(headings(p), ['Play'])
    check(p.locator('.folder-section .folder-app').count(), 2)
    app(p).click()
    check(calls(p, 'activate'), [{'hwnd': 101}])


@scenario('identical polls preserve node identity and keyboard focus')
def stable(p):
    app(p).focus()
    node = app(p).element_handle()
    for _ in range(3):
        refresh(p, '')
        check(node.evaluate('el=>el.isConnected && document.activeElement===el'), True)
    p.keyboard.press('Enter')
    check(calls(p, 'activate'), [{'hwnd': 101}])


@scenario('narrow resized overflow scrolls to last app',
          setup="mock.settings.apps=Array.from({length:72},(_,i)=>makeApp('Item '+i,100+i))")
def overflow(p):
    p.set_viewport_size({'width': 300, 'height': 350})
    folders = p.locator('#folders')
    check(folders.evaluate('el=>el.scrollHeight>el.clientHeight && el.scrollWidth<=el.clientWidth+1'), True)
    app(p, 'Item 71').click()
    check(folders.evaluate('el=>el.scrollTop>0'), True)
    check(calls(p, 'activate'), [{'hwnd': 171}])


def run(browser, assets, filename, setup, test):
    context = browser.new_context(viewport={'width': 800 if filename == 'index.html' else 400,
                                            'height': 740}, service_workers='block')
    try:
        # Serve a single in-memory snapshot, never a live endpoint or file:// profile.
        context.route('**/*', lambda r: r.fulfill(**assets[r.request.url])
                      if r.request.url in assets else r.abort())
        p = context.new_page()
        errors = []
        p.on('pageerror', lambda e: errors.append(str(e)))
        p.set_default_timeout(1800)
        p.clock.install(time='2026-01-01T00:00:00Z')
        p.clock.pause_at('2026-01-01T00:00:02Z')
        p.add_init_script(MOCK + setup)
        p.goto(ORIGIN + filename)
        p.locator(WAFFLE if filename == 'index.html' else '.folder-app').first.wait_for()
        test(p)
        check(errors, [])
    finally:
        context.close()


def main():
    types = {'html': 'text/html', 'css': 'text/css', 'js': 'text/javascript'}
    assets = {ORIGIN + name: {'body': (UI / name).read_bytes(),
                              'content_type': types[name.split('.')[-1]] + '; charset=utf-8'}
              for name in ('index.html', 'dock_menu.html', 'tokens.css', 'suite.css', 'no_context_menu.js')}
    check(len(CASES), 25)
    failures = 0
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        print('Chromium', browser.version)
        for number, (name, filename, setup, test) in enumerate(CASES, 1):
            try:
                run(browser, assets, filename, setup, test)
            except Exception as exc:
                failures += 1
                print(f'FAIL {number:02} {name}: {exc}', flush=True)
            else:
                print(f'PASS {number:02} {name}', flush=True)
        browser.close()
    print(f'{len(CASES) - failures}/{len(CASES)} passed; {failures} failed')
    return int(bool(failures))


if __name__ == '__main__':
    raise SystemExit(main())
