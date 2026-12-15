// Share Overview's process list, including its search, PID details and sample clock.
const resourceNames = {cpu:'CPU',gpu:'GPU',ram:'Memory'};
let resource = '', previousSort = null;
const processHome = document.querySelector('[data-card="apps"]');
const processHeader = processHome.querySelector('.ch'), processBody = processHome.querySelector('.cb');
function focusPerformance(key){
  resource = key;
  const panel = $('p-performance'), host = $('pf-app-host');
  if (key) panel.dataset.focus = key; else delete panel.dataset.focus;
  for (const link of $('pf-tabs').children) link.setAttribute('aria-current',link.hash === '#performance'+(key?'/'+key:'') ? 'page':'false');
  for (const metric of Object.keys(resourceNames)) panel.querySelector(`[data-chart="${metric}"]`).closest('.card').hidden = !!key && key !== metric;
  $('pf-temps-card').hidden = key === 'ram';
  $('pf-stats').hidden = host.hidden = !key;
  if (key) {
    $('pg-title').textContent = resourceNames[key];
    $('pg-sub').textContent = 'Live usage, recent activity and top apps';
    document.title = resourceNames[key] + ' · PC Sentinel';
    if (!previousSort) previousSort = {key:appsKey,query:$('apps-search').value};
    host.append(processHeader,processBody);
    processHeader.querySelector('h2').textContent = key === 'ram' ? 'Apps using the most memory' : 'Top apps by '+resourceNames[key];
    $('apps-search').value = '';
    appsKey = key === 'ram' ? 'mem' : key;
    appsOrder = []; appsLimit = 40;
    if (Date.now()-lastAppsRequest > 2500) loadApps();
    renderApps();
  } else if (previousSort) {
    processHome.append(processHeader,processBody);
    processHeader.querySelector('h2').textContent = 'Top apps';
    appsKey = previousSort.key; $('apps-search').value = previousSort.query; previousSort = null; appsOrder = [];
    renderApps();
  }
}
function resourceStats(s){
  if (!resource) return;
  const unit = (v,suffix) => Number.isFinite(v) ? n1(v)+suffix : 'Unavailable';
  const free = Number.isFinite(s.ram_total_gb) && Number.isFinite(s.ram_used_gb) ? Math.max(0,s.ram_total_gb-s.ram_used_gb) : null;
  const items = resource === 'ram' ? [['In use',unit(s.ram_used_gb,' GB')],['Available',unit(free,' GB')],['Total usable',unit(s.ram_total_gb,' GB')],['Usage',unit(s.ram_load,'%')]] :
    [['Load',unit(s[resource+'_load'],'%')],['Temperature',unit(s[resource+'_temp'],' °C')],['Power',unit(s[resource+'_power'],' W')],['Clock',unit(s[resource+'_clock'],' MHz')]];
  const box = $('pf-stats');
  if (!box.children.length) box.replaceChildren(...items.map(()=>{const d=document.createElement('div');d.className='card';d.append(document.createElement('span'),document.createElement('strong'));return d;}));
  items.forEach(([name,val],i)=>{setText(box.children[i].firstChild,name);setText(box.children[i].lastChild,val);});
}
