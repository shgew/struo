'use strict'
const FPS=CARD.video.fps,OPEN=2,PRE=1.3,HOLD=1.5,CLIMB=6,OUTRO=1.6,CHECK=CARD.video.controls_seconds,CARD_IN=.9,CARD_HOLD=3,HANDOVER=[1.3,4]
const TEXT={hud:'Helix · cached builds',intro:'helix, with a warm cache',sub:'fresh outputs · same-orb cache, not cloud',...CARD.text}
const clock=s=>s<.1?`${(s*1000).toFixed(2)}ms`:`${s.toFixed(3)}s`
const BLOCKS=[]
RUNS.forEach((run,i)=>{const start=i?BLOCKS[i-1].end:OPEN,go=start+PRE;BLOCKS.push({i,run,start,go,mount:MOUNTS[i],end:go+Math.max(run.struo[0],run.cargo[0])/run.speed+HOLD})})
const END=BLOCKS.at(-1).end,CLIMBED=END+CLIMB,FRAMES=Math.ceil((CLIMBED+OUTRO+CHECK+CARD_IN+CARD_HOLD)*FPS)
const lerp3=(a,b,u)=>a.map((v,i)=>v+(b[i]-v)*u),glide=v=>{v=Math.max(0,Math.min(1,v));return v*v*v*(v*(v*6-15)+10)},aim=m=>[m.x+4,m.top*.6,m.z]
const TURNS=BLOCKS.map(b=>[b.i?b.start-HANDOVER[0]:OPEN-.9,b.i?b.start+HANDOVER[1]:b.go+.4,b.mount])
const through=(t,first,point)=>TURNS.reduce((at,[from,to,m])=>t>from?lerp3(at,point(m),glide((t-from)/(to-from))):at,first),gaze=t=>through(t,[0,3,10],aim)
const ALTITUDE=10.2,ENTRY=-34,CRUISE=RUNS.length*GAP/(END-OPEN),STEP=1/120,drop=t=>(1-Math.min(1,t/OPEN))**2,along=t=>ENTRY+CRUISE*(t-OPEN)-16*drop(t)
const TRACK=(()=>{const xs=[0];for(let n=0;n*STEP<CLIMBED;n++){const t=n*STEP,x=xs[n],[gx,,gz]=gaze(t);xs.push(x+CRUISE*(gx-x)/Math.max(10,gz-along(t))*STEP)}return xs})()
function across(t){const f=Math.max(0,Math.min(TRACK.length-1.001,t/STEP)),n=Math.floor(f);return TRACK[n]+(TRACK[n+1]-TRACK[n])*(f-n)}
function cruiseView(t){const settle=ease(t/(OPEN+PRE));return{pos:[across(t),ALTITUDE+12*drop(t),along(t)],target:gaze(t),focus:through(t,[0,0,2],m=>[m.x,m.top*.5,m.z-4]),fov:52,cy:H/2+70,slab:14-5*settle,aperture:.5+.5*settle,fog:48}}
const OVERVIEW={pos:[0,58,-52],target:[0,0,27],focus:[0,2,30],fov:40,cy:H/2,slab:32,aperture:.5,fog:28}
function flightView(t){const from=cruiseView(t);if(t<=END)return from;const u=glide((t-END)/CLIMB),view={};for(const k in OVERVIEW)view[k]=Array.isArray(OVERVIEW[k])?lerp3(from[k],OVERVIEW[k],u):from[k]+(OVERVIEW[k]-from[k])*u;return view}
function drawLand(t){solid();g.fillStyle='#000';g.fillRect(0,0,W,H);setView(flightView(t));HAZE=0;land();climberTags();const sky=g.createLinearGradient(0,0,0,250);sky.addColorStop(0,'rgba(0,0,0,.92)');sky.addColorStop(.4,'rgba(0,0,0,.8)');sky.addColorStop(1,'rgba(0,0,0,0)');g.fillStyle=sky;g.fillRect(0,0,W,250);const climb=(t-END)/CLIMB;for(const pk of[...PEAKS].sort((a,c)=>c.z-a.z)){const b=BLOCKS[pk.run],start=b.start;if(t>=start&&(pk.run===BLOCKS.length-1||t<b.end)&&climb<.3)peakLabel(pk,{featured:true,elapsed:LIT[PEAKS.indexOf(pk)],alpha:ease((t-start)/.5)*(1-ease(climb/.3))});if(climb>.5)peakLabel(pk,{ref:50,beside:true,alpha:ease((climb-.5)/.35)})}}
function controls(t){
 if(t<CLIMBED+OUTRO)return;if(CARD.format==='tools')return board();solid();g.fillStyle='#000';g.fillRect(0,0,W,H);hud('Helix · seeded filesystem cache');
 txt('cached work, fresh checkout',100,235,{font:'pixel',size:62});
 txt(`medians of ${CARD.sample_count} pairs · same-orb store, not cloud`,104,300,{size:26,color:COL.grey});
 txt('Cargo',1030,400,{size:30,align:'right'});txt('Struo',1550,400,{size:30,align:'right',color:COL.orange});
 RUNS.forEach((r,i)=>{const y=495+i*110;txt(r.label,104,y,{size:34});txt(clock(r.cargo[0]),1030,y,{font:'pixel',size:58,align:'right'});txt(clock(r.struo[0]),1550,y,{font:'pixel',size:58,align:'right',color:COL.orange})});
 txt('Default shared-cache mode. Local outputs/state cleared. Dependencies prefetched.',104,789,{size:22});
 txt('Same-orb seed reset per run. OS cache not flushed. No cloud/network claim.',104,826,{size:22,color:COL.grey});
 const seed=CARD.data[CARD.variant].seed.struo.median;
 txt(`Excluded Struo seed: ${clock(seed)}. Setup, prefetch and seed reset excluded.`,104,863,{size:22,color:COL.grey});
 const warm=CARD.warm.recovered.leaf;
 txt(`Separate warm leaf edits (n=${warm.cargo.n}): Cargo ${clock(warm.cargo.median)} / Struo ${clock(warm.struo.median)}.`,104,900,{size:22,color:COL.grey});
 const privateFresh=CARD.private.restored.fresh;
 txt(`Private-state fresh control (n=5): Cargo ${clock(privateFresh.cargo.median)} / Struo ${clock(privateFresh.struo.median)}.`,104,937,{size:22,color:COL.grey});
 txt('Routes illustrative; finish clocks measured. Comment edits may reuse unchanged metadata.',104,974,{size:21,color:COL.grey});
}
// Closing scoreboard for a "tools" card: every tool's median per scenario.
function board(){
 solid();g.fillStyle='#000';g.fillRect(0,0,W,H);hud(TEXT.hud)
 const cells=CARD.summary.cells,tools=CARD.board.tools,pair=tools.length===2
 const cols=pair?[1160,1640]:tools.map((_,i)=>820+i*235)
 const rowY=pair&&CARD.board.rows.length<=2?(r=>515+r*145):(r=>480+r*100)
 txt(CARD.board.title,100,220,{font:'pixel',size:58})
 txt(CARD.board.subtitle,104,280,{size:24,color:COL.grey})
 tools.forEach((tool,i)=>txt(tool.label,cols[i],395,{size:28,align:'right',color:tool.id==='struo'?COL.orange:COL.white}))
 CARD.board.rows.forEach((row,r)=>{const y=rowY(r),values=tools.map(tool=>cells[tool.id==='cargo'&&row.cargo_scenario||row.scenario]?.[tool.id]?.median),sorted=values.filter(v=>v!=null).sort((x,y)=>x-y),best=sorted[0],tie=sorted[1]<best*1.05
  txt(row.label,104,y,{size:32})
  if(row.detail)txt(row.detail,104,y+32,{size:20,color:COL.grey})
  values.forEach((v,i)=>{const id=tools[i].id,colour=id==='struo'?COL.orange:COL.white
   if(v==null){txt(row.missing||'n/a',cols[i],y,{size:26,align:'right',color:COL.grey});return}
   txt(pair?clock(v):`${v.toFixed(1)}s`,cols[i],y,{font:'pixel',size:pair?56:50,align:'right',color:colour,alpha:v===best?1:.62})
   if(pair&&v===best&&sorted[1]!=null)txt(`${(sorted[1]/v).toFixed(1)}× faster`,cols[i],y+34,{size:22,align:'right',color:COL.grey})
   else if(!pair&&(v===best||tie&&v<best*1.05))txt(tie?'within 5%: tie':'fastest',cols[i],y+30,{size:18,align:'right',color:COL.grey})})})
 const condY=pair&&CARD.board.rows.length<=2?855:905
 CARD.board.conditions.forEach((line,i)=>txt(line,104,condY+i*36,{size:21,color:i?COL.grey:COL.white}))
}
function card(t){const since=t-CLIMBED-OUTRO-CHECK,dark=ease(since/CARD_IN),show=ease((since-.35)/.8);if(dark<=0)return;solid();g.fillStyle=`rgba(0,0,0,${dark})`;g.fillRect(0,0,W,H);const high=170,wide=high*img.mark.width/img.mark.height;g.globalAlpha=show;g.drawImage(img.mark,W/2-wide/2,338,wide,high);g.globalAlpha=1;txt('struo.run',W/2,644,{size:96,weight:600,align:'center',alpha:show});txt('by tuist',W/2,716,{size:32,color:COL.grey,align:'center',alpha:show})}
function drawFlight(t){g.setTransform(1,0,0,1,0,0);g.globalAlpha=1;g.filter='none';const landTime=Math.min(t,CLIMBED+OUTRO);LIT=PEAKS.map(pk=>Math.max(0,Math.min(pk.sec,(landTime-BLOCKS[pk.run].go)*RUNS[pk.run].speed)));SHOWN=PEAKS.map(pk=>ease((landTime-BLOCKS[pk.run].start)/.6));EMPHASIS=BLOCKS.map(b=>.45+.55*Math.max(ease((landTime-END)/2),ease((landTime-b.start+.4)/.8)*(1-ease((landTime-b.end-.2)/1.2))));
 if(t<CLIMBED+OUTRO){drawLand(landTime);if(t<.3){g.fillStyle=`rgba(0,0,0,${1-ease(t/.3)})`;g.fillRect(0,0,W,H)}const climb=(t-END)/CLIMB,outro=climb>.5,intro=t<OPEN,b=BLOCKS.find(b=>t<b.end)||BLOCKS.at(-1),general=outro||intro,last=b.i===BLOCKS.length-1,show=outro?ease((climb-.5)/.25):intro?1-ease((t-OPEN+.3)/.3):ease((t-b.start)/.4)*(1-(last?ease(climb/.3):ease((t-b.end+.3)/.3)));hud(general?TEXT.hud:`illustrative replay · ${b.run.speed}× measured time`);g.filter='blur(26px)';g.fillStyle='rgba(0,0,0,.85)';g.fillRect(10,H-232,1420,240);g.filter='none';txt(general?TEXT.intro:b.run.title,60,H-182,{font:'pixel',size:44,alpha:show});txt(`${TEXT.sub}${general?'':' · '+b.run.cacheLabel}`,62,H-138,{size:23,color:COL.grey,alpha:show});valleyLegend()}controls(t);card(t)
}
SCENES.flight=async function(){drawFlight(+query.get('t')||0)}
window.renderFrame=n=>{drawFlight(n/FPS);tube(n%61*13.7);return document.getElementById('out').toDataURL('image/jpeg',.94)}
window.RENDER_INFO={frames:FRAMES,fps:FPS,seconds:FRAMES/FPS,blocks:BLOCKS.map(b=>({start:b.start,go:b.go,end:b.end,title:b.run.title,speed:b.run.speed})),end:END,climbed:CLIMBED,controls:CLIMBED+OUTRO,runs:RUNS}
