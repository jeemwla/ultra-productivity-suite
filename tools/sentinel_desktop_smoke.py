"""Exercise the injected desktop editor against a slow fake Windows bridge."""
from pathlib import Path
from lighting_smoke import CSS, LIGHTS, MOCK, ROOT, sync_playwright

EDITOR = ROOT.parents[1] / 'ultra_dock/src-tauri/src/sentinel_lighting.js'
BRIDGE = """
tools=['SignalRGB'];window.sent=[];window.inflight=0;window.maximum=0;
window.fetch=async (url,opts)=>{
  if(url!=='http://sentinellight.localhost/color')throw Error('Unexpected address');
  if(!opts.body)return new Response('#ffffff');
  sent.push(opts.body);maximum=Math.max(maximum,++inflight);
  await new Promise(r=>setTimeout(r,140));--inflight;
  return window.failBridge ? new Response('Not confirmed',{status:504}) : new Response('ok');
};
"""


def run(browser):
    page = browser.new_page(viewport={'width': 960, 'height': 740})
    page.set_default_timeout(5000)
    errors = []
    page.on('pageerror', lambda e: errors.append(str(e)))
    page.route('**/*', lambda route: route.abort())
    page.set_content(f'<style>{CSS}body{{display:block;padding:10px;height:auto;overflow:auto}}</style>'
                     f'<div id="pg-sub"></div><section id="p-lighting" class="page active">{LIGHTS}')
    page.add_script_tag(content=MOCK + BRIDGE)
    for script in (ROOT / 'fan_effects.js', ROOT / 'lighting.js', EDITOR):
        page.add_script_tag(path=str(script))
    ev = page.evaluate
    ev('loadLighting()')
    page.wait_for_selector('#sl-card')
    assert page.is_visible('#sl-power') and page.inner_text('#sl-power') == 'Turn off'
    assert page.locator('#sl-colors button').count() == 9
    assert page.is_visible('#sl-colors #sl-white') and page.is_hidden('#sl-details')
    page.click('#sl-advanced')
    assert page.is_visible('#sl-details') and page.is_hidden('#rgb-controls')
    assert page.locator('#sl-devices li').count() == 3
    assert '2 RGB sticks' in page.inner_text('#sl-devices')
    assert page.inner_text('#sl-output') == '#FFFFFF · 100%'
    for width in [960, 640, 380, 320, 960]:
        page.set_viewport_size({'width':width,'height':800})
        assert ev('document.documentElement.scrollWidth') <= width, width
        assert ev('Array.from(document.querySelectorAll("#sl-colors button")).every(b=>b.offsetTop===document.querySelector("#sl-white").offsetTop)')
    assert ev('new Set(Array.from(document.querySelectorAll("#sl-devices li"),li=>li.offsetWidth)).size===1')
    assert ev('!sent.length && !calls.length')
    wheel = page.locator('#sl-wheel').bounding_box()
    x = wheel['x'] + wheel['width']/2
    y = wheel['y'] + wheel['height']/2
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(x, y-wheel['height']/2, steps=25)
    page.wait_for_function('sent.length>=2')  # Must write before pointer release.
    page.mouse.up()
    page.wait_for_function('inflight===0')
    assert ev('maximum===1 && !calls.length && sent.at(-1).startsWith("#ff")')
    ev('''() => {const slider=document.querySelector('#sl-bright');
          slider.value=50;slider.dispatchEvent(new Event('input'))}''')
    assert ev('sent.at(-1).startsWith("#80")')
    assert '50%' in page.inner_text('#sl-output')
    page.wait_for_function('inflight===0')
    previous = ev('sent.at(-1)')
    page.click('#sl-power')
    page.wait_for_function('inflight===0')
    assert ev('sent.at(-1)==="#000000"')
    assert page.inner_text('#sl-power') == 'Turn on'
    page.click('#sl-power')
    page.wait_for_function('inflight===0')
    assert ev('sent.at(-1)') == previous and page.input_value('#sl-bright') == '50'
    page.click('#sl-white')
    page.wait_for_function('inflight===0')
    assert ev('sent.at(-1)==="#ffffff"') and page.input_value('#sl-bright') == '100'
    ev('failBridge=true')
    page.click('#sl-colors button')
    page.wait_for_function('inflight===0')
    assert 'Not confirmed' in page.inner_text('#sl-status')
    page.click('#rgb-refresh')
    page.wait_for_selector('#sl-card')
    page.wait_for_function("document.querySelector('#sl-status').textContent==='Synced with SignalRGB'")
    assert page.is_visible('#sl-details') and page.inner_text('#sl-output') == '#FFFFFF · 100%'
    assert page.is_hidden('#rgb-controls')
    ev('tools=[];loadLighting()')
    assert page.is_hidden('#sl-card') and page.is_visible('#rgb-controls')
    assert not errors, errors


if __name__ == '__main__':
    with sync_playwright() as pw:
        app = pw.chromium.launch()
        try:
            run(app)
            print('Desktop lighting: live drag, confirmation, white and fallback passed.')
        finally:
            app.close()
