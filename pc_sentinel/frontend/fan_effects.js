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
  function frame(n,t,s){
    const a=rgb(s.first),b=rgb(s.last),phase=t*s.rate/40*(s.reverse?-1:1),width=s.width/10;
    const result=[];
    for(let i=0;i<n;i++){
      const x=wrap(i/n-s.origin),dist=2*Math.min(x,1-x),trail=wrap(phase-x);
      const spark=wave(phase*(1+i%5)+i*0.61803);
      let q=wave(x-phase),v=1,c=null;
      switch(s.mode){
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
      result.push((c||mix(a,b,q)).map(ch=>Math.round(ch*v*s.light/100).toString(16).padStart(2,'0')).join(''));
    }
    return result;
  }
  if(typeof module==='object' && module.exports){module.exports={modes,frame};return;}
  const $=id=>document.getElementById('fx-'+id), canvas=$('canvas');
  if(!canvas)return;
  const ctx=canvas.getContext('2d');
  let origin=0,outputs=[],running=false,physical=false,t=0,handle=0,last=0,epoch=0,writing=null,next=0;
  const options=()=>({mode:$('mode').value,first:$('first').value,last:$('last').value,rate:+$('rate').value,
    width:+$('width').value,light:+$('light').value,reverse:$('reverse').checked,origin});
  function draw(){
    const s=options(),n=outputs[+$('zone').value]?.count||48;
    const colors=frame(n,t,s);ctx.clearRect(0,0,680,190);
    for(let f=0;f<3;f++){
      const x=128+f*212;
      ctx.beginPath();ctx.arc(x,95,76,0,tau);ctx.fillStyle='#121822';ctx.fill();
      for(let j=0;j<7;j++){
        ctx.save();ctx.translate(x,95);ctx.rotate(j*tau/7);ctx.beginPath();ctx.moveTo(0,0);
        ctx.quadraticCurveTo(-8,-42,13,-60);ctx.quadraticCurveTo(40,-41,0,0);
        ctx.fillStyle='#'+colors[Math.floor(j*n/7)]+'85';ctx.fill();ctx.restore();
      }
      for(let j=0;j<n;j++){
        ctx.beginPath();ctx.strokeStyle='#'+colors[j];ctx.lineWidth=11;
        ctx.arc(x,95,73,tau*(j/n-.25),tau*((j+.96)/n-.25));ctx.stroke();
      }
      ctx.beginPath();ctx.arc(x,95,17,0,tau);ctx.fillStyle='#1f2837';ctx.fill();
    }
    return colors.join('');
  }
  function status(text){
    $('state').textContent=text;
    $('play').textContent=running?'Pause preview':'Animate preview';
    $('play').disabled=physical;$('send').disabled=!outputs.length||physical||!!writing;
    $('stop').disabled=!running;$('zone').disabled=physical;
  }
  function stop(message){
    ++epoch; cancelAnimationFrame(handle); running=physical=false;
    status(typeof message==='string'?message:'Preview only');
    return writing||Promise.resolve();
  }
  function devices(devices){
    stop();outputs=[];
    for(const d of devices){
      if(d.type!==0||d.controllable===false||!/^native:[0-9a-f]{24}$/.test(d.id))continue;
      const zones=d.zones.filter(z=>/^ARGB_V2_[123]$/.test(z.name)&&Number.isInteger(z.count)&&z.count>=1&&z.count<=256);
      if(zones.length===3)outputs.push({name:'All fan headers',device:d.id,zone:-1,count:Math.max(...zones.map(z=>z.count))});
      for(const z of zones)outputs.push({name:z.name,device:d.id,zone:z.id,count:z.count});
    }
    $('zone').replaceChildren(...(outputs.length?outputs.map((d,i)=>new Option(d.name,i)):[new Option('Preview only',0)]));
    status('Preview only');draw();
  }
  function tick(now){
    if(!running)return;
    if(document.hidden||!document.getElementById('p-lighting').classList.contains('active')){stop();return;}
    if(now-last>=40){
      t+=Math.min(.15,(now-last)/1000);last=now;
      const pixels=draw();
      if(physical && !writing && now>=next){
        const id=epoch, {device,zone}=outputs[+$('zone').value];
        writing=api('/api/lighting/frame',{method:'POST',body:JSON.stringify({device,zone,pixels})})
          .then(r=>{if(!r.ok)throw Error(r.error||'Lighting output failed.');})
          .catch(error=>{if(id===epoch)stop(error.message);})
          .finally(()=>{writing=null;next=performance.now()+115;$('send').disabled=!outputs.length||physical;});
      }
    }
    if(running)handle=requestAnimationFrame(tick);
  }
  function start(write){
    if(write && (writing||!outputs.length||document.getElementById('rgb-controls').disabled))return;
    if(write && !confirm(`Animate ${outputs[+$('zone').value].name}? Close SignalRGB and other RGB tools first. This changes lighting only, not fan speed. Stop leaves the last color frame.`))return;
    stop();running=true;physical=write;last=performance.now();next=0;
    status(write?'Live on fans':'Preview playing');handle=requestAnimationFrame(tick);
  }
  $('mode').replaceChildren(...modes.map(v=>new Option(v,v)));
  function update(){
    $('rate-text').textContent=(+$('rate').value/10).toFixed(1)+'×';
    $('light-text').textContent=$('light').value+'%';$('width-text').textContent=$('width').value;
    draw();
  }
  for(const key of ['mode','zone','first','last','rate','width','light','reverse'])$(key).oninput=update;
  canvas.onclick=e=>{
    const box=canvas.getBoundingClientRect(),x=(e.clientX-box.left)*680/box.width;
    const cx=128+212*Math.max(0,Math.min(2,Math.round((x-128)/212)));
    origin=wrap(Math.atan2(x-cx,95-(e.clientY-box.top)*190/box.height)/tau);t=0;draw();
  };
  $('play').onclick=()=>running?stop('Preview paused'):start(false);
  $('send').onclick=()=>start(true);$('stop').onclick=()=>stop('Stopped');
  document.addEventListener('visibilitychange',()=>{if(document.hidden)stop();});
  window.addEventListener('pagehide',()=>stop());
  window.fanStudio={devices,stop};update();
})();
