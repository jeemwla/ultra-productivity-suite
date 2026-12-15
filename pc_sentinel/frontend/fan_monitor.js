// A full-speed reference is a measured RPM, not the largest value since startup.
// Never command hardware from a web view. Learn only from fresh sensor samples.
(function(root){
  'use strict';
  const valid = n => Number.isFinite(n) && n>=0 && n<=100000;
  function sample(state,fan,at){
    if(!Number.isFinite(at) || (state.at!=null && at-state.at<0.5))return;
    if(state.at==null || at-state.at>8){state.high=[];state.zero=null;}
    state.at=at;
    const rpm=fan.rpm, duty=fan.duty_pct;
    if(!valid(rpm)||rpm>0||!Number.isFinite(duty)||duty<=0)state.zero=null;
    else if(state.zero==null)state.zero=at;
    state.warning=state.zero!=null&&at-state.zero>=10;
    if(!valid(rpm)||rpm<=0||duty!==100){state.high=[];return;}
    state.high.push({rpm,at});
    if(state.high.length>7)state.high.shift();
    // Exclude spin-up, then require five stable samples spanning at least four seconds.
    if(state.high.length!==7||at-state.high[2].at<4)return;
    const values=state.high.slice(2).map(x=>x.rpm).sort((a,b)=>a-b);
    if(values[4]-values[0]<=.05*values[2])return Math.round(values[2]);
  }
  function describe(fan,state,ref,stale){
    if(stale)return 'Waiting for fresh readings';
    if(!valid(fan.rpm))return 'No speed reading';
    if(state?.warning)return 'Check fan: power requested but no rotation reported';
    if(fan.rpm===0)return 'Stopped · may be normal at low temperatures';
    if(fan.duty_pct==null)return 'Speed only · setting not reported';
    if(ref)return `Full speed: ${ref.toLocaleString()} RPM`;
    if(fan.duty_pct===100)return 'Waiting for speed to settle';
    return 'Not calibrated';
  }
  if(typeof module!=='undefined')module.exports={sample,describe};
  if(!root)return;
  const el=id=>document.getElementById('fm-'+id);
  const read=(key,fallback)=>{try{return JSON.parse(localStorage.getItem('fan.monitor.'+key))??fallback;}catch{return fallback;}};
  const write=(key,value)=>{try{localStorage.setItem('fan.monitor.'+key,JSON.stringify(value));}catch{el('notice').textContent='Changes will last only for this session.';}};
  const map=key=>{try{return new Map(read(key,[]));}catch{return new Map();}};
  const states=new Map(),refs=map('refs'),hidden=map('hidden');
  let testing=false;
  let all=[],show=false,hideIdle=read('idle',false)===true,learn=read('learn',true)!==false;
  const id=f=>f.id||f.key;
  const idle=f=>!valid(f.rpm)||f.rpm===0;
  const concealed=f=>hidden.has(id(f))||(hideIdle&&idle(f));
  function observe(snapshot){
    const h=snapshot.hardware;
    if(!h?.live||h.stale){states.clear();return;}
    const current=h.cooling?.fans||[], keys=new Set(current.map(id));
    for(const key of states.keys())if(!keys.has(key))states.delete(key);
    for(const fan of current){
      const key=id(fan);
      if(!key)continue;
      const state=states.get(key)||{};states.set(key,state);
      const result=sample(state,fan,h.cooling.sample_time??snapshot.ts);
      if(!testing && learn && h.source_id==='helper' && h.cooling.sample_time!=null && result>0 && !refs.has(key)){
        refs.set(key,result);write('refs',[...refs]);
      }
    }
  }
  function view(hardware){
    all=hardware.cooling?.fans||[];
    const count=all.filter(concealed).length;
    const warning=all.filter(f=>states.get(id(f))?.warning);
    el('show').textContent=show?'Hide again':`Show hidden (${count})`;
    el('show').hidden=!count&&!show;
    el('restore').hidden=!hidden.size&&!hideIdle;
    el('idle').checked=hideIdle;el('learn').checked=learn;
    el('reset').disabled=!refs.size;
    const eligible=all.filter(f=>Number.isFinite(f.duty_pct));
    const calibrated=eligible.filter(f=>refs.has(id(f))).length;
    el('summary').textContent=eligible.length?`${calibrated} of ${eligible.length} fans with a reported setting calibrated.`:'No fan settings reported yet.';
    el('warning').textContent=warning.length?`Check ${warning.map(f=>f.name).join(', ')}. No rotation reported for at least 10 seconds while a nonzero setting was requested.`:'';
    el('warning').hidden=!warning.length;
    return show?all:all.filter(f=>!concealed(f));
  }
  function repaint(){if(snap?.hardware)renderCooling();}
  el('test').onclick=()=>{el('test-info').hidden=false;el('start').focus();};
  el('dismiss').onclick=()=>{el('test-info').hidden=true;el('test').focus();};
  el('setup').onclick=()=>retrySensors();
  el('start').onclick=async()=>{
    if(testing)return;
    testing=true;el('test-info').hidden=true;el('test').disabled=true;el('setup').hidden=true;
    el('progress').textContent='Follow the Windows prompt. Choose a fan in the test window, or cancel to leave it unchanged.';
    try{
      const res=await api('/api/cooling/calibrate',{method:'POST',headers:{'X-Sentinel-Action':'fan-test'}});
      const fan=all.find(f=>id(f)===res.id);
      if(fan && Number.isInteger(res.rpm) && res.rpm>0 && res.rpm<60000){
        refs.set(res.id,res.rpm);write('refs',[...refs]);
        el('progress').textContent=`${fan.name} reached ${res.rpm.toLocaleString()} RPM. The test has ended.`;
      } else {
        el('progress').textContent=res.message||'Fan not detected. No result saved.';
        el('setup').hidden=!res.setup;
      }
    }catch{el('progress').textContent='Could not confirm the result. Check the test window and your fan speed.';}
    finally{testing=false;el('test').disabled=false;states.clear();repaint();}
  };
  el('show').onclick=()=>{show=!show;repaint();};
  el('restore').onclick=()=>{hidden.clear();show=hideIdle=false;write('hidden',[]);write('idle',false);repaint();};
  el('idle').onchange=e=>{hideIdle=e.target.checked;show=false;write('idle',hideIdle);repaint();};
  el('learn').onchange=e=>{learn=e.target.checked;states.clear();write('learn',learn);repaint();};
  el('reset').onclick=()=>{if(root.confirm('Forget saved full speeds and learn again? This does not change fan speeds.')){refs.clear();states.clear();write('refs',[]);repaint();}};
  document.getElementById('fans').addEventListener('click',e=>{
    const b=e.target.closest('[data-fan-hide]');if(!b)return;
    const f=all.find(x=>x.key===b.dataset.fanHide);if(!f)return;
    if(hidden.has(id(f)))hidden.delete(id(f));else hidden.set(id(f),true);
    write('hidden',[...hidden]);repaint();
  });
  function row(f,element,stale){
    const key=id(f),ref=refs.get(key);
    const btn=element.querySelector('[data-fan-hide]');
    btn.textContent=hidden.has(key)?'Unhide':'Hide';
    btn.setAttribute('aria-label',btn.textContent+' '+element.querySelector('.fn').textContent);
    element.querySelector('.fm-state').textContent=describe(f,states.get(key),ref,stale);
    element.querySelector('.fm-label').textContent=ref?'Of full speed':'Full speed';
    const percent=ref&&valid(f.rpm)&&!stale?Math.round(f.rpm*100/ref):null;
    element.querySelector('.fo').textContent=percent==null?(ref?'–':'Unknown'):`${percent}%`;
    element.querySelector('.fo-b').style.width=Math.min(100,percent||0)+'%';
  }
  root.FanMonitor={observe,view,row};
})(typeof window==='undefined'?null:window);
