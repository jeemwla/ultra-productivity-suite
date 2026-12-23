// Shared renderer: previews and physical ARGB output use the same color samples.
// No device access, timers or animation on load. No fan-speed commands.
(function(){
  'use strict';
  const modes=['Ripple','Orbit','Aurora','Comet','Rainbow wave','Twin spiral','Breathing','Firelight','Ocean','Meteor shower','Prism','Sunrise','Pulse train','Sparkle','Lava','Northern lights','Gradient','Color cycle'];
  const wrap=n=>n-Math.floor(n), tau=2*Math.PI;
  const wave=n=>0.5+0.5*Math.cos(n*tau);
  const mix=(a,b,v)=>a.map((c,i)=>c*(1-v)+b[i]*v);
  const hue=h=>[0,2,1].map(k=>255*Math.min(1,Math.max(0,Math.abs(wrap(h+k/3)*6-3)-1)));
  const rgb=hex=>hex.slice(1).match(/../g).map(h=>parseInt(h,16));
  function frame(n,t,s,raw=false){
    const a=rgb(s.first),b=rgb(s.last),phase=t*s.rate/40*(s.reverse?-1:1),width=s.width/10;
    const result=[];
    for(let i=0;i<n;i++){
      const x=wrap(i/n-s.origin),dist=2*Math.min(x,1-x),trail=wrap(phase-x);
      const spark=wave(phase*(1+i%5)+i*0.61803);
      let q=wave(x-phase),v=1,c=null;
      switch(s.mode){
        case 'Solid':c=a;break;
        case 'Ripple': q=wave(dist-phase);v=.08+.92*q**(2+8*(1-width)); break;
        case 'Orbit':v=.08+.92*q**(1+8*(1-width)); break;
        case 'Aurora':q=wave(x+phase+.24*Math.sin(tau*(2*x-phase)));v=.25+.75*wave(x-phase*.6); break;
        case 'Comet':q=1-trail;v=.05+.95*Math.exp(-trail*6/width);break;
        case 'Rainbow wave':c=hue(x-phase);break;
        case 'Twin spiral':q=wave(2*x-phase);v=.15+.85*q**(2/width);break;
        case 'Breathing':q=wave(phase);v=.06+.94*q;break;
        case 'Firelight':c=mix([255,34,0],[255,185,35],spark*.75);v=.4+.6*wave(phase*1.5+3*x+.1*spark);break;
        case 'Ocean':c=mix([10,33,144],[25,255,237],q);v=.5+.5*wave(x*2+phase);break;
        case 'Meteor shower':v=.04+.96*Math.exp(-wrap(trail*3)*5/width);break;
        case 'Prism':c=hue(Math.floor(wrap(x-phase)*6)/6);break;
        case 'Sunrise':c=mix([130,18,96],[255,190,61],wave(phase*.45+x*.15));break;
        case 'Pulse train':q=wave(3*x-phase);v=.05+.95*q**(1/width);break;
        case 'Sparkle':q=spark;v=.08+.92*spark**(6/width);break;
        case 'Lava':c=mix([125,0,14],[255,109,5],wave(phase+x+.25*wave(x*3-phase)));break;
        case 'Northern lights':c=mix([73,37,219],[23,255,146],wave(2*x+phase));v=.15+.85*wave(phase*.7-x);break;
        case 'Gradient':q=wave(x);break;
        case 'Color cycle':c=hue(phase);break;
      }
      const color=(c||mix(a,b,q)).map(ch=>ch*v*s.light/100);
      result.push(raw?color:hex(color));
    }
    return result;
  }
  function hex(color){return color.map(c=>Math.round(c).toString(16).padStart(2,'0')).join('');}

  // Integrate velocity instead of multiplying elapsed time by the latest slider value.
  // One timeline feeds every ring, including the frame handed to the hardware writer.
  function timeline(){
    let phase=0,velocity=null,previous=null,colors=[],lastMode='',transition=null;
    function sample(now,n,settings,moving=true){
      const dt=previous===null?0:Math.min(.1,Math.max(0,(now-previous)/1000));
      previous=now;
      const target=settings.rate/40*(settings.reverse?-1:1);
      if(velocity===null||!moving)velocity=target;
      if(moving){
        const approach=1-Math.exp(-dt/.12);
        phase+=target*dt+(velocity-target)*.12*approach;
        velocity+=(target-velocity)*approach;
      }
      const next=frame(n,phase*40,{...settings,rate:1,reverse:false},true);
      if(!moving||colors.length!==n){colors=next;transition=null;}
      else {
        if(settings.mode!==lastMode)transition={start:now,from:colors};
        const u=transition?Math.min(1,(now-transition.start)/280):1;
        const f=u*u*(3-2*u),k=1-Math.exp(-dt/.032);
        colors=next.map((c,i)=>transition?mix(transition.from[i],c,f):mix(colors[i],c,k));
        if(u>=1)transition=null;
      }
      lastMode=settings.mode;
      return colors.map(hex);
    }
    return {sample,pause(){previous=null;},get phase(){return phase;}};
  }
  if(typeof module==='object' && module.exports){module.exports={modes,frame,timeline};return;}
  const $=id=>document.getElementById('fx-'+id), canvas=$('canvas');
  if(!canvas)return;
  const ctx=canvas.getContext('2d'),ring=document.createElement('canvas');
  ring.width=ring.height=380;
  const g=ring.getContext('2d');g.scale(2,2);g.translate(95,95);ctx.scale(2,2);
  const clock=timeline();
  let output=null,origin=0,running=false,physical=false,handle=0,epoch=0,writing=null,next=0;
  let settings,applySolid;
  const fixed=new Set(['Rainbow wave','Firelight','Ocean','Prism','Sunrise','Lava','Northern lights','Color cycle']);
  const variable=new Set(['Ripple','Orbit','Comet','Twin spiral','Meteor shower','Pulse train','Sparkle']);
  const still=()=>settings.mode==='Solid'||settings.mode==='Gradient';
  const visible=()=>!document.hidden&&document.getElementById('p-lighting').classList.contains('active')&&!$('canvas').closest('[hidden]');
  function circle(radius,fill){g.beginPath();g.arc(0,0,radius,0,tau);g.fillStyle=fill;g.fill();}
  function draw(now,animate){
    const colors=clock.sample(now,output?.count||48,settings,animate);
    // Paint one high-DPI tile, then copy it. No per-fan phase, separate timers or gaps between LEDs.
    const gradient=g.createConicGradient(-Math.PI/2,0,0);
    colors.forEach((color,i)=>gradient.addColorStop(i/colors.length,'#'+color));
    gradient.addColorStop(1,'#'+colors[0]);
    g.clearRect(-95,-95,190,190);circle(86,'#0b131e');circle(82,gradient);
    g.globalAlpha=.86;circle(72,'#050c17');g.globalAlpha=1;
    g.save();g.fillStyle=gradient;g.globalAlpha=.43;
    for(let j=0;j<9;j++){
      g.beginPath();g.moveTo(0,-15);g.bezierCurveTo(-2,-30,-28,-39,-12,-66);
      g.quadraticCurveTo(7,-70,21,-61);g.bezierCurveTo(0,-38,24,-29,12,-9);g.fill();g.rotate(tau/9);
    }
    g.restore();circle(21,'#0a111d');circle(17,'#1a2a3b');circle(12,'#101b29');circle(4,gradient);
    ctx.clearRect(0,0,680,190);
    for(const x of [128,340,552])ctx.drawImage(ring,x-95,0,190,190);
    return colors;
  }
  function controls(){
    $('play').textContent=running?'Pause preview':'Animate preview';
    $('play').disabled=physical||still();
    $('send').textContent=settings.mode==='Solid'?'Apply color':still()?'Apply gradient':'Start on fans';
    $('send').disabled=!output?.device||physical||!!writing;
    $('stop').disabled=!running;
    $('state').dataset.live=physical?'yes':'no';
  }
  function status(text){$('state').textContent=text;controls();}
  function stop(message){
    ++epoch;cancelAnimationFrame(handle);handle=0;running=physical=false;clock.pause();
    status(typeof message==='string'?message:'Preview only');
    return writing||Promise.resolve();
  }
  function publish(colors){
    const id=epoch,{device,zone}=output,once=still();
    // One in flight. Never enqueue missed frames or send an old frame after a target change.
    const body=JSON.stringify({device,zone,pixels:colors.join(''),sync_rings:true});
    writing=Promise.resolve().then(()=>{
      if(id===epoch&&physical)return api('/api/lighting/frame',{method:'POST',body});
    }).then(r=>{
      if(id!==epoch)return;
      if(!r?.ok)throw Error(r?.error||'Lighting output failed.');
      if(once)stop('Gradient sent');
    }).catch(error=>{if(id===epoch)stop(error.message);}).finally(()=>{
      writing=null;next=performance.now()+105;controls();
    });
  }
  function tick(now){
    handle=0;if(!running)return;
    if(!visible()){stop();return;}
    const colors=draw(now,true);
    if(physical&&!writing&&now>=next)publish(colors);
    if(running)handle=requestAnimationFrame(tick);
  }
  function start(write){
    if(!visible()||document.getElementById('rgb-controls').disabled)return;
    if(write){
      if(!output?.device||writing||physical)return;
      if(!confirm(`Apply ${settings.mode} to ${output.name}? Close other RGB tools first. Only lighting changes. Stop leaves the last frame on the LEDs.`))return;
      if(settings.mode==='Solid'){applySolid('#'+frame(1,0,settings)[0]);return;}
    }
    if(!write&&still())return;
    if(!running)clock.pause();
    running=true;physical=write;
    status(write?'Live on fans':'Preview playing');
    if(!handle)handle=requestAnimationFrame(tick);
  }
  $('mode').replaceChildren(...['Solid',...modes].map(v=>new Option(v,v)));
  $('mode').value='Ripple';
  function update(){
    const mode=$('mode').value;
    settings={mode,first:$('first').value,last:$('last').value,rate:+$('rate').value,
      width:+$('width').value,light:+$('light').value,reverse:$('reverse').checked,origin};
    if(still()&&running)stop('Preview only');
    $('rate-text').textContent=(settings.rate/10).toFixed(1)+'×';
    $('light-text').textContent=settings.light+'%';$('width-text').textContent=settings.width;
    for(const name of ['rate','reverse'])$(name).closest('label').hidden=still();
    $('width').closest('label').hidden=!variable.has(mode);
    $('first').closest('label').hidden=fixed.has(mode);
    $('last').closest('label').hidden=fixed.has(mode)||mode==='Solid';
    $('first-code').textContent=settings.first.toUpperCase();$('last-code').textContent=settings.last.toUpperCase();
    $('scene').textContent=mode;
    if(!running)draw(performance.now(),false);
    controls();
  }
  for(const key of ['mode','first','last','rate','width','light','reverse'])$(key).oninput=()=>{
    update();
    if(!running){
      status('Preview only');
      if(key==='mode'&&!still()&&document.documentElement.dataset.motion!=='off'&&!matchMedia('(prefers-reduced-motion: reduce)').matches)start(false);
    }
  };
  canvas.onclick=e=>{
    const box=canvas.getBoundingClientRect(),x=(e.clientX-box.left)*680/box.width;
    const cx=128+212*Math.max(0,Math.min(2,Math.round((x-128)/212)));
    origin=wrap(Math.atan2(x-cx,95-(e.clientY-box.top)*190/box.height)/tau);update();
  };
  $('play').onclick=()=>running?stop('Preview paused'):start(false);
  $('send').onclick=()=>start(true);$('stop').onclick=()=>stop('Stopped');
  document.addEventListener('visibilitychange',()=>{if(document.hidden)stop();});
  window.addEventListener('pagehide',()=>stop());
  window.fanStudio={stop,solid:()=>'#'+frame(1,0,{...settings,mode:'Solid'})[0],setSolid(color){
    stop();$('mode').value='Solid';$('first').value=color;$('light').value='100';update();
  },select(target,solid){
    stop();output=target;applySolid=solid;
    $('scope').textContent=target?.name||'Preview only';
    $('note').textContent=target?.note||'Preview first. Starting an effect changes only lighting. Stop holds the last frame.';
    update();
  }};
  update();
})();
