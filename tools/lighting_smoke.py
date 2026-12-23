"""Offline Lighting UI smoke test. Requires Playwright and its Chromium browser."""
import os
from pathlib import Path
from playwright.sync_api import sync_playwright


ROOT = Path(__file__).resolve().parents[1] / 'pc_sentinel' / 'frontend'
PAGE = (ROOT / 'index.html').read_text(encoding='utf8')
CSS = PAGE.split('<style>', 1)[1].split('</style>', 1)[0]
LIGHTS = PAGE.split('id="p-lighting">', 1)[1].split('<!-- COOLING -->', 1)[0]
MOCK = """
window.calls=[]; window.busy=0; window.peak=0; window.frames=0;
window.devices=[{id:'native:'+'2'.repeat(24),name:'Gigabyte B850M EAGLE WIFI6E ICE',type:0,
  zones:[48,24,12].map((count,id)=>({id,name:'ARGB_V2_'+(id+1),count,min:1,max:256}))},
  {id:'dimm:1',name:'Corsair Vengeance RGB',model:'CMH32GX5M2E6000C36',type:1,controllable:false,zones:[{name:'Memory 1'}]},
  {id:'dimm:2',name:'Corsair Dominator RGB',model:'CMT32GX5M2X7200C34',type:1,controllable:false,zones:[{name:'Memory 2'}]},
  {id:'led',name:'LED strip',type:0,zones:[{id:0,name:'LED_C',count:1,min:1,max:1}]}];
window.sync=true;window.tools=[];window.links=[];
HTMLAnchorElement.prototype.click=function(){links.push(this.href)};
window.api=async(path,opts)=>{
 if(!opts)return {devices,sync_rings:sync,other_tools:tools};
 calls.push({path,body:JSON.parse(opts.body),at:performance.now()});peak=Math.max(peak,++busy);
 await new Promise(resolve=>setTimeout(resolve,130));busy--;return {ok:JSON.parse(opts.body).device!==window.fail};
};
const draw=CanvasRenderingContext2D.prototype.drawImage;
CanvasRenderingContext2D.prototype.drawImage=function(...args){if(this.canvas.id==='fx-canvas')frames++;return draw.apply(this,args);};
"""


def run(browser):
    page = browser.new_page(color_scheme='dark', viewport={'width': 980, 'height': 800})
    page.set_default_timeout(4500)
    errors = []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.route('**/*', lambda route: route.abort())
    page.set_content(f'<style>{CSS}body{{display:block;padding:12px;height:auto;overflow:auto}}</style>'
                     f'<section id="p-lighting" class="page active">{LIGHTS}')
    page.add_script_tag(content=MOCK)
    for script in ('fan_effects.js', 'lighting.js'):
        page.add_script_tag(path=str(ROOT / script))
    ev = page.evaluate
    ev('loadLighting()')
    assert not errors, errors
    assert page.is_visible('#fan-studio') and not page.is_visible('#rgb-actions')
    assert not ev('calls.length')
    assert page.locator('#rgb-targets button').nth(1).inner_text().startswith('Memory')
    assert ev("[...document.querySelectorAll('#rgb-targets button')].filter(b=>b.innerText.startsWith('Memory')).length===1")
    for width in [980, 660, 380, 320, 980]:
        page.set_viewport_size({'width': width, 'height': 820})
        assert ev('document.documentElement.scrollWidth') <= width, width
    if 'STUDIO_CAPTURE' in os.environ:
        page.screenshot(path=os.environ['STUDIO_CAPTURE'], full_page=True)
    page.click('#fx-play')
    print('Preview draws in one second:', ev('''async()=>{frames=0;await new Promise(r=>setTimeout(r,1000));return frames/3}'''))
    assert ev('frames>9 && calls.length===0')
    page.select_option('#fx-mode', 'Aurora')
    page.click('#fx-reverse')
    page.click('#fx-send')  # Browser dismisses confirmation by default.
    page.click('#rgb-white')
    assert not ev('calls.length')
    page.on('dialog', lambda dialog: dialog.accept())
    page.click('#fx-send')
    page.wait_for_function('calls.length>=3')
    assert ev('peak===1 && calls.every(c=>c.body.zone===-1 && c.body.sync_rings && c.body.pixels.length===288)')
    assert ev('calls.every((c,i)=>!i||c.at-calls[i-1].at>=230)')
    page.select_option('#rgb-zone', '1')
    ev('fanStudio.stop()')
    assert page.is_disabled('#fx-stop')
    page.click('#fx-send')
    page.wait_for_function('calls.at(-1).body.zone===1')
    assert ev('calls.at(-1).body.pixels.length===144')
    page.locator('#rgb-targets button').nth(1).click()
    assert page.is_visible('#rgb-unavailable') and not page.is_visible('#fan-studio')
    assert ev("document.querySelector('#rgb-unavailable').innerText.includes('Memory 1 · CMH32GX5M2E6000C36') && document.querySelector('#rgb-unavailable').innerText.includes('Memory 2 · CMT32GX5M2X7200C34')")
    assert page.locator('#rgb-unavailable').inner_text().startswith('Memory 1')
    assert not page.is_visible('#rgb-actions') and not page.is_visible('#rgb-off')
    before = ev('calls.length')
    page.wait_for_timeout(310)
    assert ev('calls.length') == before
    page.locator('#rgb-targets button').nth(2).click()
    assert page.is_visible('#rgb-actions') and not page.is_visible('#fan-studio')
    page.locator('#rgb-targets button').first.click()
    page.select_option('#fx-mode', 'Solid')
    page.click('#fx-send')
    page.wait_for_function('busy===0')
    assert ev("calls.at(-1).path==='/api/lighting' && calls.at(-1).body.color==='#159687'")
    ev('calls=[]')
    page.click('#rgb-white')
    page.wait_for_function('calls.length===2 && busy===0')
    assert ev("calls.every(c=>c.path==='/api/lighting' && c.body.color==='#ffffff' && c.body.zone===-1)")
    assert ev("calls[0].body.device.startsWith('native:') && calls[1].body.device==='led' && peak===1")
    assert ev("fanStudio.solid()==='#ffffff' && document.querySelector('#fx-light').value==='100'")
    ev("frames=0;fail='led'")
    page.wait_for_timeout(310)
    assert ev('frames===0 && calls.length===2'), 'Static output must stay idle'
    page.fill('#rgb-solid', '#223344')
    page.click('#rgb-apply')
    page.wait_for_function('calls.length===4 && busy===0')
    assert ev("calls.at(-1).body.color==='#223344'")
    assert '1 of 2' in page.inner_text('#rgb-summary')
    ev("tools=['SignalRGB'];loadLighting()")
    assert page.input_value('#rgb-route') == 'signal'
    page.click('#rgb-white')
    assert ev("links.length===1 && links[0]==='signalrgb://effect/apply/Solid%20Color?color=%23ffffff&breathe=false&speed=0&-silentlaunch-'")
    assert ev('calls.length===4'), 'SignalRGB handoff must not compete for the board'
    ev('tools=[]')
    ev('sync=false;loadLighting()')
    assert page.is_disabled('#fx-send'), 'Mixed lengths need ring support'
    ev('devices=[];loadLighting()')
    assert not page.is_visible('#rgb-quick')
    assert page.is_disabled('#fx-send') and page.is_visible('#fan-studio')
    assert not errors, errors
    print('Responsive layout, synchronized frames, confirmation, switching, slow writes and preview-only checks passed.')


if __name__ == '__main__':
    with sync_playwright() as pw:
        web = pw.chromium.launch()
        try:
            run(web)
        finally:
            web.close()
