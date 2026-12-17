const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');

const html=fs.readFileSync(path.join(__dirname,'../ultra_dock/ui/dock.html'),'utf8');
const css=html.slice(html.indexOf('<style>'),html.indexOf('</style>'));

test('grouped app previews keep large, individually accessible icons for two-app folders',()=>{
  assert.match(css,/#app-board \.tile\[data-folder\] \.member > button\[data-file\] img/);
  assert.match(css,/width:clamp\(32px,3rem,48px\);height:clamp\(32px,3rem,48px\)/);
  assert.match(css,/min-height:56px/);
  assert.match(css,/\.member > button\[data-file\]:focus-visible/);
  assert.match(html,/aria-label="Select \$\{esc\(a\.name\)\}"/);
});

test('folders of three or more stay compact and small windows get responsive previews',()=>{
  assert.match(css,/\.members:has\(> \.member:nth-child\(3\)\) \.member.*?width:32px;height:32px/s);
  assert.match(css,/@media \(max-width:400px\)/);
  assert.match(css,/width:clamp\(28px,12vw,40px\)/);
  assert.match(css,/grid-template-columns:repeat\(2,minmax\(0,1fr\)\)/);
});

test('folder totals stay visible and app selection buttons remain the interaction targets',()=>{
  assert.match(html,/item\.folder\?`<p>\$\{esc\(item\.label\|\|item\.category\)\} \(\$\{item\.apps\.length\}\)<\/p>`/);
  assert.match(html,/<button type="button" data-file=/);
  assert.match(css,/\.member > button\[data-file\]\{width:100%;min-width:0;min-height:56px\}/);
});
