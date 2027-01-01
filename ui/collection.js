'use strict';
// One screen-scoped view of videos, wallpaper, layouts, reference images and their components.
const sampleNames = ['落樱 · 晴昼','落樱 · 夜色','落樱 · 薄暮','蓝色仪表','玫红仪表','星形监控','仪表样式'];
let collectionGeneration=0;
const dialTitle = (r,p) => r.dial===31 && p==='large' && state.layouts?.has(31) ? '梵高横屏 · 手绘画室' : r.title;
const sizeText = p => screens[p].size;
const typeName = a => a.liveFace?'实时表盘':isVideo(a)?'视频':a.duration>0?'动图':'图片';
const inPack = a => /表盘图层|表盘动图/.test(a.group);
const exampleRows = () => state.gallery?.monitorExamples || [];
const cardKey = (k,id) => k+':'+id;
function materials(p){
  const available=state.items.filter(a=>allowed(a,p));
  const assets=available.map(a=>({
    type:a.liveFace?'表盘':isVideo(a)?'视频':inPack(a)?'组件':'壁纸',name:a.name,media:a,id:a.id,
    search:[a.file,a.group,a.package,a.codec,edition(a,p)?.file, a.id===dial31Id?'梵高 画室 横屏':''].join(' '),
    ready:!inPack(a),key:cardKey('asset',a.id)
  }));
  const dials=(state.gallery?.views||[]).filter(r=>allowed(r,p)).map(r=>{
    const layout=state.layouts.get(r.dial),id=layout?.playlist?.[0];
    const usable=!!(id && item(id) && allowed(item(id),p));
    return {type:'表盘',name:dialTitle(r,p),dial:r,id:usable?id:null,ready:usable,layout:usable?layout:null,
      search:'表盘 '+String(r.dial).padStart(2,'0')+' dial'+r.dial+' '+r.title+(r.dial===31?' 梵高 van gogh 手绘 横屏':''),
      key:cardKey('dial',r.dial)};
  });
  const examples=exampleRows().map((m,i)=>({type:'监控示例',name:sampleNames[i]||'监控示例 '+(i+1),example:i,search:'示例 监控 '+m.entry,key:'view:'+i+':monitor'}));
  const parts=state.components.map((part,i)=>({type:'组件',name:part.name,part:i,search:part.category+' '+part.file,key:'part:'+i}));
  return [...assets,...dials,...examples,...parts];
}
function expandedGroup(rows,filter,p){
  if(filter==='可播放'){
    const list=state.profiles[p].playlist;
    const ready=rows.filter(r=>r.ready);
    const score=r=>{
      if(r.id===state.players[p]?.current && (r.type!=='表盘' || (p==='large'&&r.dial?.dial===31&&state.profiles[p].painter)))return -40;
      if(list.includes(r.id)&&r.type!=='表盘')return -20;
      if(r.dial?.dial===31&&p==='large')return -19;
      if(r.type==='壁纸'&&r.media.width+' × '+r.media.height===sizeText(p))return -10;
      if(r.type==='视频')return 0;
      if(r.type==='表盘')return 1;
      return 2;
    };
    return ready.sort((a,b)=>score(a)-score(b));
  }
  if(filter==='播放列表'){
    return state.profiles[p].playlist.map(id=>rows.find(r=>r.id===id && r.dial?.dial===31 && isPainter(id,state.profiles[p],p))||rows.find(r=>r.media && r.id===id)).filter(Boolean);
  }
  if(filter==='本地导入')return rows.filter(r=>r.media?.group==='本地导入');
  if(filter.startsWith('表盘包 ')){
    const dial=Number(filter.slice(4)),pack=dialPack({dial});
    return rows.filter(r=>r.media && pack?.assets.some(a=>a.id===r.id));
  }
  if(filter==='表盘'){
    const rank=r=>r.media?.liveFace?1:r.layout?(r.dial.dial===31&&p==='large'?0:1):r.dial.images.portrait&&p==='large'?2:3;
    return rows.filter(r=>r.type==='表盘'&&(dialState.scope==='all'||(dialState.scope==='ready'&&r.ready)||(dialState.scope==='portrait'&&r.dial?.images.portrait))).sort((a,b)=>rank(a)-rank(b));
  }
  return rows.filter(r=>r.type===filter);
}
function screenShelf(p){
  const s=screens[p],chosen=state.panel===p;
  return `<button class="screenChoice ${p}" data-panel="${p}" data-act="videoPanel" aria-pressed="${chosen}">
    <span class="aspectIcon"></span><strong>${s.name}</strong><span>${s.size}</span><small>${s.model}</small>
  </button>`;
}
function library(){
  const p=state.panel,all=materials(p);
  const classNames=['可播放','视频','壁纸','表盘','监控示例','组件'];
  if(all.some(r=>r.media?.group==='本地导入')) classNames.push('本地导入');
  const tray=classNames.map(k=>{
    const n=k==='表盘'?all.filter(r=>r.type==='表盘').length:expandedGroup(all,k,p).length;
    return `<button data-act="filter" data-group="${k}" aria-pressed="${k===state.filter}">${k}<span>${n}</span></button>`;
  }).join('');
  $('main').innerHTML=`
   <section class="collection" data-size="${p}">
   <div class="split collectHeading"><div class="collectionName"><h1>素材中心</h1><span class="localTag">${dot('good')} 离线可用</span></div>
     <div class="tools">${iconButton('folder','打开本地素材目录','folder')}${B('sync','本机与更新','refresh')}${B('onlineLibrary','官方素材','cloud','cloudButton')}${B('import','导入文件','upload','primary')}</div></div>
   <div class="screenSwitch"><div class="chooseScreen">${screenShelf('large')}${screenShelf('small')}</div>
     <div class="tools">${B('filter',Panel().name+'列表 · '+P().playlist.length,'library',state.filter==='播放列表'?'queued':'plain','id="queueLink" data-group="播放列表"')}${B('return','返回控制台','screen','link')}</div></div>
   <div class="categories"><div class="categoryTabs">${tray}</div>
     <div class="search"><span>${I('search')}</span><input type="search" id="search" aria-label="搜索当前屏幕素材" placeholder="名称、表盘号或分类" value="${esc(state.query)}"></div>
   </div>
   <div class="libraryNote"><div class="libcontext">
    ${state.filter==='表盘'?`<div class="filters">${Object.entries({all:'全部表盘',ready:'可用布局',portrait:'含竖版'}).map(([key,v])=>B('dialScope',v,null,dialState.scope===key?'picked':'',`data-scope="${key}"`)).join('')}</div>`:''}
    ${state.filter.startsWith('表盘包 ')?B('filter','返回表盘','prev','link','data-group="表盘"'):''}
    <span id="libcount"></span></div>
    <div class="tools">${state.filter==='视频'&&state.items.some(a=>edition(a,p))?B('videoFolder','本屏视频目录','folder','plain'):''}${state.items.some(a=>a.officialKey&&allowed(a,p))?B('downloadFolder','本屏下载目录','folder','plain'):''}${B('official','来源说明','info','plain')}</div>
   </div>
   <div class="collectionGrid" id="grid" data-panel="${p}"></div></section>`;
  results();
}
function saveButton(key,p,title='保存到本地',iconOnly=false){
  const attr=`data-key="${esc(key)}" data-for="${p}" aria-label="${esc(title)}" title="${esc(title)}"`;
  return B('saveMedia',iconOnly?'':title,'download',iconOnly?'icon saveLocal':'',attr);
}
function materialCard(r,p){
  let attrs,source,detail,type=r.type,tag='',action='',cls='',badge='';
  const s=screens[p],a=r.media,selected=r.id && state.profiles[p].playlist.includes(r.id);
  if(a){
    const cut=edition(a,p);
    attrs=`data-act="inspect" data-id="${a.id}"`;
    source=`data-thumb="${a.id}" data-for="${cut?p:''}"`;
    detail=isVideo(a)?sec(cut?.duration??a.duration)+' · '+formatSize(cut?.bytes??a.bytes):r.type==='组件'?a.width+' × '+a.height+' · '+typeName(a):(a.width+' × '+a.height===s.size?'原生尺寸':'等比适配')+' · '+a.codec.toUpperCase();
    type=a.liveFace?'实时表盘':isVideo(a)?'视频':inPack(a)?'表盘图层':a.duration>0?'动图':'壁纸';
    if(!isVideo(a))cls=inPack(a)?'partImage':'stillImage';
    if(a.liveFace){detail=s.size;tag='<span class="contentTag">'+I('dial')+' 实时</span>';cls='activeDial';}
    const tip=(selected?'从草稿移除':'加入'+s.name+'草稿')+' · '+a.name;
    action=a.liveFace?B('draft','','dial','icon',`data-id="${a.id}" data-for="${p}" title="载入表盘草稿" aria-label="载入${esc(a.name)}表盘草稿"`):B('addItem','',selected?'check':'add',selected?'icon inlist':'icon',`data-id="${a.id}" data-for="${p}" title="${esc(tip)}" aria-label="${esc(tip)}" aria-pressed="${!!selected}"`);
  }else if(r.dial){
    const n=r.dial.dial,combo=!!r.layout;
    attrs=combo && !(state.filter==='表盘' && dialState.scope==='portrait')?`data-act="layout" data-panel="${p}" data-i="${n}"`:`data-act="viewDial" data-i="${n}"`;
    source=`data-dial="${n}"`;
    badge=String(n).padStart(2,'0');
    type=combo?'动态表盘':'表盘样图';
    detail=combo?s.size:'仅供预览'+(r.dial.images.portrait?' · 含竖版':'');
    cls='dialCard '+(combo?'activeDial':'sampleImage');
    if(combo){
      tag=`<span class="contentTag">${I('dial')} 实时</span>`;
      action=iconButton('viewDial','查看官方样图和图层','dial',`data-i="${n}" data-panel="${p}"`);
    }
  }else{
    const monitor=r.example!==undefined,id=monitor?r.example:r.part;
    attrs=`data-act="seeExample" data-i="${id}" data-kind="${monitor?'monitor':'part'}"`;
    source=`data-${monitor?'monitor':'part'}="${id}"`;
    cls=monitor?'sampleImage':'partImage';
    detail=monitor?'官方样图':state.components[id].category;
  }
  const live=player();
  const isCurrent=!!(r.id && active(live)&&live.current===r.id && (r.dial ? (r.dial.dial===31?isPainter(r.id):live.style===r.layout?.style) : !isPainter(r.id)));
  if(isCurrent)tag=`<span class="contentTag active">${dot('good')} ${live.phase==='paused'?'已暂停':live.mode==='preview'?'预览中':'播放中'}</span>`;
  const key=r.dial && !dialPack(r.dial)?'view:'+r.dial.dial+':cover':r.key;
  const caption=r.dial && dialPack(r.dial)?'保存表盘包与布局':r.dial||r.example!==undefined?'保存本屏样图':r.part!==undefined?'保存原始组件':'保存'+s.name+'版';
  return `<article class="assetTile ${a?'asset ':''}${cls}${isCurrent?' isCurrent':''}" data-target="${p}" data-type="${a&&isVideo(a)?'video':'image'}" data-key="${r.key}">
   <button class="tileImage" ${attrs} title="预览 ${esc(r.name)}"><img alt="${esc(r.name)}" ${source}>${r.dial?'':tag}
    <span class="inspectGlyph">${I('eye')}</span></button>
   <div class="tileFoot"><div class="tileText"><h3 class="ellipsis" title="${esc(r.name)}">${badge?`<span class="serial">${badge}</span>`:''}${esc(r.name)}</h3>
    <small class="ellipsis">${isCurrent&&r.dial?'播放中 · ':''}${esc(type)} · ${esc(detail)}</small></div><div class="tileTools">${saveButton(key,p,caption+' · '+r.name,true)}${action}</div></div>
  </article>`;
}
function results(){
  const grid=$('grid');if(!grid)return;
  const generation=++collectionGeneration;
  const p=state.panel,all=materials(p),filter=state.filter;
  const q=state.query.toLowerCase().trim();
  const group=q && filter==='可播放'?all:expandedGroup(all,filter,p);
  const rows=group.filter(r=>!q || [r.name,r.search,r.type,screens[p].name,screens[p].model].join(' ').toLowerCase().includes(q));
  const text=filter==='表盘'?'实时表盘可载入草稿，样图中的读数仅供参考':filter==='组件'?'装饰图层单独收纳，原组件可保存':filter==='监控示例'?'仅供参考，图片中的读数不会更新':filter==='播放列表'?'选中的草稿将在保存或推送后生效':filter.startsWith('表盘包 ')?filter+' · 原始素材':'点击画面预览，保存和应用分开操作';
  $('libcount').textContent=(q?'匹配 ':'共 ')+rows.length+' 项　·　'+text;
  $('queueLink').innerHTML=I('library')+Panel().name+'列表 · '+P().playlist.length+(state.dirty.has(p)?' *':'');
  grid.innerHTML=rows.map(r=>materialCard(r,p)).join('')||`<div class="empty">${I('search')}${q?'没有匹配的素材':'这个分类暂时没有内容'}${B('clearSearch','查看可播放内容','library')}</div>`;
  thumbs(grid);
  const images=[...grid.querySelectorAll('img:not([data-thumb])')];
  (async()=>{
    for(let i=0;i<images.length && grid.isConnected && generation===collectionGeneration;i+=3){
      await Promise.all(images.slice(i,i+3).map(async img=>{
        const d=img.dataset;
        if(!img.isConnected)return;
        try{
          let src;
          if(d.dial!==undefined){
            const n=Number(d.dial),row=state.gallery.views.find(v=>v.dial===n);
            const cfg=state.layouts.get(n);
            if(dialState.scope==='portrait'&&filter==='表盘'&&row.images.portrait)src=await readDial(row,'portrait');
            else if(cfg && img.closest('.activeDial')){
              try{src=await invoke('preview',{panel:p,profile:cfg,id:cfg.playlist[0]});}
              catch{src=await readDial(row,'cover');}
            }else src=await readDial(row,row.images.thumb?'thumb':'cover');
          }else if(d.monitor!==undefined)src=await invoke('dial_image',{dial:Number(d.monitor),kind:'monitor'});
          else src=await invoke('component_image',{index:Number(d.part)});
          if(img.isConnected&&generation===collectionGeneration)img.src=src;
        }catch{if(img.isConnected)img.alt='本地预览不可用';}
      }));
    }
  })().catch(fail);
}
function mediaProposal(id,p,dial=0){
  const asset=item(id),prior=state.profiles[p],template=dial?state.layouts.get(dial):null;
  if(!screens[p] || !asset || !allowed(asset,p) || (dial&&template?.playlist?.[0]!==id))throw new Error('素材与目标屏幕不匹配');
  const list=prior.playlist.slice();
  if(!list.includes(id))list.push(id);
  if(list.length>96)throw new Error('播放列表最多 96 项');
  const profile=structuredClone(template||prior);
  profile.playlist=list;
  profile.fps=prior.fps;
  profile.pictureSeconds=prior.pictureSeconds;
  if(template){
    if(p==='small')profile.painter=false;
    profile.loopOne=true;
  }else{
    profile.painter=id===dial31Id?false:!!prior.painter;
    if(isVideo(asset)&&edition(asset,p))profile.videoVersion='screen';
    if(!isVideo(asset))profile.fit='contain';
  }
  if(asset.liveFace && !dial){
    const {style,accent,metrics}=asset.liveFace;
    Object.assign(profile,{style,accent,metrics:[...metrics],anchor:'bottom',rotation:0,
      fit:'contain',painter:false,loopOne:true,opacity:78});
  }
  return {profile,index:list.indexOf(id)};
}
function applicationButton(id,p,n=0,disabled=false){
  return B('applyMedia','应用到'+screens[p].name,'screen','primary',`data-id="${id}" data-i="${n}" data-for="${p}" ${dis(disabled)}`);
}
async function inspect(id){
  const p=state.panel,a=item(id);
  if(!a||!allowed(a,p))return;
  const cut=edition(a,p),ver=cut||a;
  const cfg=a.liveFace?mediaProposal(id,p).profile:{...P(),style:'none',videoVersion:cut?'screen':P().videoVersion,painter:false,rotation:0};
  if(!isVideo(a))cfg.fit='contain';
  modal(Panel().name+'预览 · '+a.name,
    `<p>${Panel().size}　·　${isVideo(a)?sec(ver.duration??a.duration):typeName(a)}　·　${formatSize(ver.bytes)}</p>
     <img id="demo" class="preview" alt="正在适配画面"><small class="path">${esc(ver.file)}</small>
     <p>预览不会中断播放。保存只生成本地副本，应用时会再确认目标屏幕。</p>`,
    saveButton('asset:'+id,p,'保存本屏版')+
    B('draft','载入草稿','add','',`data-id="${id}" data-for="${p}"`)+applicationButton(id,p,0,true));
  const img=$('demo'),use=$('dialog').querySelector('[data-act=applyMedia]');
  const src=await invoke('preview',{panel:p,profile:cfg,id});
  if(!img.isConnected)return;
  img.src=src;
  await img.decode();
  if(use.isConnected)use.disabled=false;
}
function stageMedia(id,p,dial=0){
  const {profile,index}=mediaProposal(id,p,dial);
  state.panel=p;state.profiles[p]=profile;state.index[p]=index;
  $('dialog').close();
  mark();go('console');toast('已载入'+screens[p].name+'草稿，尚未推送');
}
function confirmMedia(id,p,dial){
  const {profile}=mediaProposal(id,p,dial);
  const s=screens[p],layout=dial?state.gallery?.views?.find(r=>r.dial===dial):null;
  const name=layout?dialTitle(layout,p):item(id).name;
  const offline=!device(p),paused=state.players[p]?.phase==='paused'||device(p)?.enabled===false,competing=!!state.other.length;
  const blocked=offline?'当前设备离线，可保存到本地，连接后再应用。':paused?'当前屏幕已关闭，请先在控制台开屏。':competing?'另一程序正在管理屏幕。请先退出官方控制程序，再应用。':'确认后将切换此屏内容并保存本屏设置，另一块屏幕的画面保持不变。';
  modal('应用到'+s.name+' · '+s.model,
    `<p>${esc(name)}　·　${s.size}　·　${profile.fps} FPS</p><img class="preview" id="confirmFrame" alt="应用效果预览"><p>${blocked}</p>`,
    B('dismiss','取消')+B('confirmMedia','确认应用到'+s.name,'play','primary',`data-id="${id}" data-i="${dial}" data-for="${p}" disabled`));
  const image=$('confirmFrame'),ok=$('dialog').querySelector('[data-act=confirmMedia]');
  image.onload=()=>{if(ok.isConnected&&!offline&&!paused&&!competing)ok.disabled=false;};
  return invoke('preview',{panel:p,profile,id}).then(src=>{if(image.isConnected)image.src=src;});
}
async function sendMedia(id,p,dial){
  if(!device(p)||device(p).enabled===false||state.players[p]?.phase==='paused'||state.other.length)throw new Error('设备状态已变化，请刷新后重试');
  const {profile,index}=mediaProposal(id,p,dial);
  clearTimeout(overlayTimers[p]);await overlayTasks[p];
  await invoke('play',{panel:p,profile,mode:'screen',first:index});
  state.panel=p;state.profiles[p]=profile;state.index[p]=index;state.dirty.delete(p);displayEdits.delete(p);
  state.players[p]={mode:'screen',phase:'loading',current:id};
  $('dialog').close();go('console');toast('已应用到'+screens[p].name);
}
async function saveMaterial(key,p){
  if(!screens[p]||!key)return;
  const result=await invoke('save_media',{key,panel:p});
  if(!result.ok)throw new Error('保存未完成');
  modal(result.created?'已保存到本地':'本地已有相同文件',
     `<p>${screens[p].name} · ${screens[p].size}　·　${formatSize(result.bytes)}</p>
     <p class="savedName">${esc(result.file)}</p><small class="path">${esc(result.directory)}</small>
     <p>${key.startsWith('dial:')?'已保留表盘原包，有可用布局时另存本屏布局文件。':''}当前播放不变。</p>`,
     B('dismiss','完成')+B('savedFolder','打开保存目录','folder','primary',`data-for="${p}"`));
}
async function seeExample(kind,i){
  const p=state.panel,sample=kind==='monitor',part=state.components[i];
  if(!sample&&!part)return;
  const title=sample?(sampleNames[i]||'监控示例 '+(i+1)):part.name;
  modal(title,`<img class="preview" id="reference" alt="本地预览"><p>${sample?'示例中的时钟和读数为固定图像。可按 '+sizeText(p)+' 保存样图。':'单独的素材图层，保存时保留原始尺寸与透明通道。'}</p>`,
    B('dismiss','关闭')+saveButton(sample?'view:'+i+':monitor':'part:'+i,p,sample?'保存本屏样图':'保存原始组件'));
  const image=$('reference');
  image.src=await(sample?invoke('dial_image',{dial:i,kind:'monitor'}):invoke('component_image',{index:i}));
}
const updateState={local:null,remote:null,checked:false,running:false};
function resource(action,revision='',ids=[]){
  return invoke('resource_update',{action,revision,ids});
}
function refreshSelection(){
  const count=document.querySelectorAll('[data-new-id]:checked').length;
  const target=$('keepNew');
  if(target){target.disabled=!count;target.textContent=count?'导入已选 · '+count:'请选择新内容';}
}
function updateModal(){
  const {local,remote,running,checked}=updateState;
  const rows=local?.items||[];
  const list=rows.map(r=>`<label class="updateRow"><input type="checkbox" data-new-id="${esc(r.id)}">
    <span>${r.dial?'表盘 '+Number(r.dial):'内置素材'}<small>${esc(r.source)} · ${esc(r.version)} · ${formatSize(r.bytes)}</small></span><b>${Number(r.count)} 项新内容</b></label>`).join('');
  const info=remote?.new ? `发现新版发行包 · ${esc(remote.date)}${remote.size?' · '+formatSize(remote.size):''}。下载后只读取显示资源，不安装。`:
    remote?.downloaded?'已读取官方新版，勾选后才加入离线库。':checked?'暂未发现更新的官方发行包。':'手动检查只读取官方发行包的更新时间。';
  modal('本机与更新',
    `<section class="sourceBox"><div class="split"><h3>按屏选择视频和表盘</h3>${B('onlineLibrary','官方素材','cloud','primary')}</div><p>打开目录不会联网。勾选素材后，可单独加入大屏或小屏。</p></section>
    <section class="sourceBox"><div class="split"><h3>本机新内容</h3>${B('sync','重新扫描','refresh','plain',dis(running))}</div>
       ${list||'<p>暂无新增素材。已下载的官方表盘会在这里列出。</p>'}</section>
    <section class="sourceBox"><div class="split"><h3>官方发行包</h3>${B('checkSource',checked?'再次检查':'检查更新','cloud','',dis(running))}</div>
      <p>${esc(info)}</p>${remote?.new?`<label class="onlineOpt"><input id="optIn" type="checkbox">仅此次下载新的官方整包，提取素材后清理安装文件</label>${B('fetchSource','下载新版并比较','download','primary','disabled')}`:''}
      <small>登录后才能获取的单款皮肤，请在官方客户端获取，再扫描本机。</small>
    </section>`,
    B('official','来源说明','info','plain')+B('dismiss','暂不下载')+(rows.length?B('keepNew','请选择新内容','check','primary','id="keepNew" disabled'):''));
  if($('optIn'))$('optIn').onchange=e=>{$('dialog').querySelector('[data-act=fetchSource]').disabled=!e.target.checked||updateState.running;};
}
async function showUpdates(){
  if(updateState.running)return;
  updateState.local=await resource('scan');
  updateModal();
}
async function checkSource(fetching){
  if(updateState.running)return;
  const v=updateState.remote;
  if(fetching&&(!v?.new||!$('optIn')?.checked))return;
  updateState.running=true;
  modal(fetching?'正在比较新版素材':'正在检查官方版本',`<p>${fetching?'只提取通过厂商签名校验的素材，播放不受影响。':'读取版本信息，不下载素材。'}</p>`,B('dismiss','返回浏览'));
  const runTitle=$('dialog').firstElementChild;
  try{
    const remote=await resource(fetching?'fetch':'check',fetching?v.revision:'');
    if(!remote.ok)throw new Error(remote.error||'暂时无法检查官方版本');
    updateState.remote=remote;updateState.checked=true;
    if(fetching)updateState.local=await resource('scan');
  }catch(e){
    updateState.remote=null;updateState.checked=false;
    if(runTitle.isConnected&&$('dialog').open)modal('离线素材仍可使用',`<p>${esc(e?.message||e)}</p>`,B('dismiss','关闭')+B('sync','返回本机与更新','prev'));
    else toast('更新未完成，离线素材仍可使用',true);
    return;
  }finally{updateState.running=false;}
  if(runTitle.isConnected&&$('dialog').open)updateModal();else toast('已完成检查，可在本机与更新中查看');
}
async function keepNew(){
  const ids=[...document.querySelectorAll('[data-new-id]:checked')].map(n=>n.dataset.newId);
  if(!ids.length||updateState.running)return;
  updateState.running=true;
  try{
    const r=await resource('import','',ids);
    if(!r.ok)throw new Error('导入未完成');
    state.presets=r.presets;state.items=r.items;state.gallery=r.gallery;state.layouts=new Map(r.layouts||[]);
    thumbCache.clear();dialState.cache.clear();state.query='';state.filter='可播放';
    $('dialog').close();if(state.page==='library')library();
    toast('已导入 '+r.packs+' 份资源包，新增 '+r.added+' 个可播放文件。当前播放不变。');
  }finally{updateState.running=false;}
}
