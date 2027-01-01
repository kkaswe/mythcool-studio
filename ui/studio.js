'use strict';
const $ = (id) => document.getElementById(id);
const esc = (s) =>
  String(s ?? '').replace(
    /[&<>"']/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c],
  );
const invoke = (name, args = {}) => window.__TAURI__.core.invoke(name, args);
const icons = {
  screen: 'M4 4h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z M12 18v3M8 21h8',
  large:
    'M3 6h18a1.5 1.5 0 0 1 1.5 1.5v9A1.5 1.5 0 0 1 21 18H3a1.5 1.5 0 0 1-1.5-1.5v-9A1.5 1.5 0 0 1 3 6Z M5 15h14',
  small: 'M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Z M7 16h10',
  library: 'M4 5h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2ZM6 2h12M10 9l6 4-6 4Z',
  stats: 'M2 12h5l3-8 4 16 3-8h5',
  time: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM12 6v6l4 2',
  power: 'M12 2v10M6.3 5.5a9 9 0 1 0 11.4 0',
  refresh: 'M20 11a8.3 8.3 0 0 0-14.6-5L3 9M3 4v5h5m-4 4a8.3 8.3 0 0 0 14.6 5l2.4-3m0 5v-5h-5',
  add: 'M12 5v14M5 12h14',
  remove: 'M6 6l12 12M18 6 6 18',
  up: 'M5 15l7-7 7 7',
  down: 'M5 9l7 7 7-7',
  play: 'M7 4l13 8-13 8z',
  stop: 'M6 5h12a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1Z',
  eye: 'M2 12Q6 5 12 5t10 7q-4 7-10 7T2 12Zm13 0a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z',
  download:'M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5',
  cloud: 'M8 18H6a4.5 4.5 0 0 1-.7-9 7 7 0 0 1 13.4 0A4.5 4.5 0 0 1 18 18h-2M12 12v10M8 18l4 4 4-4',
  folder: 'M3 5h6l2 2h9a2 2 0 0 1 2 2l-2 10a2 2 0 0 1-2 1H4a2 2 0 0 1-2-2V7a2 2 0 0 1 1-2ZM3 11h17',
  search: 'M18 10a7.5 7.5 0 1 1-15 0 7.5 7.5 0 0 1 15 0Zm-2 6 5 5',
  check: 'M5 12l5 5L20 7',
  next: 'M9 6l6 6-6 6',
  prev: 'M15 6l-6 6 6 6',
  info: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0ZM12 11v5m0-9v.5',
  upload: 'M4 14v5a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5M12 16V3M7 8l5-5 5 5',
  tune: 'M4 6h9m4 0h3M4 12h3m4 0h9M4 18h10m4 0h2M17 6a2 2 0 1 1-4 0 2 2 0 0 1 4 0Zm-6 6a2 2 0 1 1-4 0 2 2 0 0 1 4 0Zm7 6a2 2 0 1 1-4 0 2 2 0 0 1 4 0Z',
  chip: 'M5 5h14v14H5ZM9 9h6v6H9ZM8 2v3m8-3v3m-8 14v3m8-3v3M2 8h3m-3 8h3m14-8h3m-3 8h3',
  memory: 'M2 6h20v11H2ZM6 10v3m4-3v3m4-3v3m4-3v3M4 17v2m4-2v2m4-2v2m4-2v2m4-2v2',
  heat: 'M9 14V5a3 3 0 0 1 6 0v9a5 5 0 1 1-6 0Zm3-6v10m6-12h3m-3 4h3',
  sun: 'M17 12a5 5 0 1 1-10 0 5 5 0 0 1 10 0ZM12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5',
  moon: 'M20 15.3A9 9 0 1 1 8.7 4 8.5 8.5 0 0 0 20 15.3Z',
  loop: 'M3 11V9a4 4 0 0 1 4-4h13m-4-3 4 3-4 3m5 5v2a4 4 0 0 1-4 4H4m4 3-4-3 4-3',
  one: 'M3 10V9a4 4 0 0 1 4-4h13m-4-3 4 3-4 3m5 6v1a4 4 0 0 1-4 4H4m4 3-4-3 4-3m2-5 2-1v5',
};
const I = (k) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${icons[k] || icons.info}"/></svg>`;
const B = (act, title, icon, kind = '', attr = '') =>
  `<button type="button" data-act="${act}" class="${kind}" ${attr}>${icon ? I(icon) : ''}${esc(title)}</button>`;
const iconButton = (act, title, icon, attr = '') =>
  B(act, '', icon, 'icon', `title="${esc(title)}" aria-label="${esc(title)}" ${attr}`);
const screens = {
  small: { name: '小屏', model: 'MCVKA08', size: '320 × 240' },
  large: { name: '大屏', model: 'MCVKC03', size: '960 × 360' },
};
icons.dial = 'M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20ZM5 12h2m10 0h2M12 5v2m0 10v2m-2-5 5-5';
const pages = {
  console: ['screen', '控制台'],
  library: ['library', '素材中心'],
  hardware: ['stats', '硬件监控'],
  timer: ['time', '定时开关'],
};
const metricLabels = {
  cpu: 'CPU',
  gpu: 'GPU',
  ram: '内存',
  gpuTemp: '显卡温度',
  cpuTemp: 'CPU 温度',
  gpuClock: '显卡频率',
  fan: '显卡风扇',
  rx: '下载速度',
  tx: '上传速度',
  diskRead: '磁盘读取',
  diskWrite: '磁盘写入',
  ramUsed: '已用内存',
  ramFree: '可用内存',
  uptime: '运行时间',
};
const metricNames = Object.keys(metricLabels);
const basicMetrics = ['cpu', 'gpu', 'ram', 'gpuTemp'];
const floatKeys = new Set(['style','metrics','anchor','accent','opacity','floatAlign','floatDock','floatScale']);
const displayEdits = new Set();
const overlayTimers = {}, overlayTasks = {};
function availableMetrics() {
  return metricNames.filter((key) => {
    if (key === 'ramFree') return state.metrics.ramUsed != null && state.metrics.ramTotal != null;
    return state.metrics[key] != null;
  });
}
function metricPreset(name) {
  if (name === 'all') return [...metricNames];
  if (name === 'valid') return availableMetrics();
  if (name === 'basic') return [...basicMetrics];
  const picked = ['cpu','cpuTemp','ram','ramUsed','gpu','gpuTemp','gpuClock','fan','rx','tx','diskRead','diskWrite','uptime'];
  const valid = availableMetrics();
  return [...new Set([...picked.filter(k => valid.includes(k)), ...picked])].slice(0,8);
}
const colors = {
  mint: ['薄荷绿', '#80f0c4'],
  blue: ['冰川蓝', '#77c8ff'],
  gold: ['琥珀黄', '#ffca79'],
  purple: ['浅紫', '#d5adff'],
  white: ['纯白', '#fff'],
};
const state = {
  page: 'console',
  panel: 'small',
  largePane: 'float',
  profiles: {},
  items: [],
  presets: {},
  devices: [],
  other: [],
  players: {},
  metrics: {},
  plan: null,
  dirty: new Set(),
  index: { small: 0, large: 0 },
  filter: '可播放',
  components: [],
  query: '',
  deviceErrors: [],
  pending: new Set(),
  traces: { cpu: [], cpuTemp: [], gpu: [], ram: [], gpuTemp: [] },
};
const P = () => state.profiles[state.panel],
  Panel = () => screens[state.panel],
  item = (id) => state.items.find((a) => a.id === id),
  device = (p) => state.devices.find((d) => d.model === screens[p].model && !d.error),
  player = () => state.players[state.panel] || {};
const active = (p) => ['playing', 'loading', 'paused'].includes(p?.phase);
const sec = (t) =>
  t > 0
    ? t >= 60
      ? Math.floor(t / 60) + '分' + Math.round(t % 60) + '秒'
      : Number(t.toFixed(2)) + ' 秒'
    : '图片';
const formatSize = (n) =>
  n < 1048576 ? (n / 1024).toFixed(0) + ' KiB' : (n / 1048576).toFixed(1) + ' MiB';
const selected = () => P().playlist[state.index[state.panel]];
const dial31Id = '577adc2833a615a6';
const isPainter = (id=selected(),cfg=P(),key=state.panel) =>
  key==='large' && cfg?.painter && !cfg.rotation && id===dial31Id;
const isVideo = (a) => a?.video ?? /\.(mp4|mov|avi|mkv|webm|m4v)$/i.test(a?.file || '');
const allowed = (a, p = state.panel) =>
  !Array.isArray(a.panels) || a.panels.includes(screens[p].model);
const edition = (a, p = state.panel) => a?.versions?.[screens[p].model];
const playingEdition = (a, p = state.panel) =>
  state.profiles[p].videoVersion !== 'original' ? edition(a, p) : null;
const versionLabel = (a, p = state.panel) =>
  !isVideo(a)
    ? a.group
    : playingEdition(a, p)
      ? screens[p].name + '版 · ' + screens[p].size
      : edition(a, p)
        ? '原片 · ' + a.width + ' × ' + a.height
        : screens[p].name + ' · 实时适配';
const dot = (cls = '') => `<i class="dot ${cls}"></i>`;
const dis = (b) => (b ? 'disabled' : '');
const delay = (ms) => new Promise((r) => setTimeout(r, ms));
let toastTimer,
  renderToken = 0,
  previewTimer,
  lastSeq = 0,
  lastLiveKey = '',
  nextPreview = 0,
  frameBusy = false,
  desktopVisible = true,
  releasing = false,
  pulseBusy = false,
  thumbCache = new Map(),
  lastTrace = 0;
function toast(text, bad = false) {
  const t = $('toast');
  t.textContent = String(text);
  t.classList.toggle('error', bad);
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), bad ? 7500 : 3300);
}
function modal(title, body, tools = '') {
  const d = $('dialog');
  d.innerHTML = `<div class="split"><h2>${esc(title)}</h2>${iconButton('dismiss', '关闭', 'remove')}</div>${body}<div class="tools">${tools || B('dismiss', '知道了', null, 'primary')}</div>`;
  if (!d.open) d.showModal();
}
function fail(e) {
  const message = String(e?.message ?? e);
  if ($('dialog').open) {
    modal('未完成操作', `<p>${esc(message)}</p>`);
  } else toast(message, true);
}
async function busy(key, button, fn) {
  if (state.pending.has(key)) return;
  state.pending.add(key);
  if (button) button.disabled = true;
  try {
    return await fn();
  } catch (e) {
    fail(e);
  } finally {
    state.pending.delete(key);
    if (button?.isConnected) button.disabled = false;
  }
}
function setHeader() {
  $('mainnav').innerHTML = Object.entries(pages)
    .map(([k, [ic, label]]) =>
      B(
        'go',
        label,
        ic,
        k === state.page ? 'active' : '',
        `data-page="${k}" aria-current="${k === state.page ? 'page' : 'false'}"`,
      ),
    )
    .join('');
  $('refresh').innerHTML = I('refresh');
  const n = Object.keys(screens).filter((p) => device(p)).length;
  $('connected').innerHTML = dot(n ? 'good' : '') + `${n} / 2 在线`;
  $('foot').innerHTML = state.other.length
    ? I('info') + '检测到其他屏幕程序，推送画面前请先退出该程序'
    : I('screen') + '关闭窗口后在托盘运行';
  const s = state.plan?.schedule;
  $('footerTime').innerHTML = s
    ? I('time') +
      `${s.off.enabled ? esc(s.off.time) + ' 关屏' : '关屏未启用'}　${s.on.enabled ? esc(s.on.time) + ' 开屏' : '开屏未启用'}${state.plan.live ? '' : '　· 上次核验'}`
    : 'MythCool Studio　v' + esc(state.version);
}
function twins() {
  return `<div class="twins">${Object.entries(screens)
    .map(
      ([k, d]) =>
        `<button class="device ${state.panel === k ? 'chosen' : ''}" data-act="device" data-panel="${k}" aria-pressed="${state.panel === k}">${I(k)}<span><strong>${d.name}</strong><small>${d.model}</small></span>${dot(device(k) ? (device(k).enabled ? 'good' : 'warn') : '')}</button>`,
    )
    .join('')}</div>`;
}
function segment(key, pairs, value) {
  return `<div class="segment">${Object.entries(pairs)
    .map(([v, t]) =>
      B(
        'setting',
        t,
        null,
        v === String(value) ? 'picked' : '',
        `data-key="${key}" data-value="${v}" aria-pressed="${v === String(value)}"`,
      ),
    )
    .join('')}</div>`;
}
function toggle(action, label, enabled, disabled = false) {
  return `<button class="switch ${enabled ? 'enabled' : ''}" data-act="${action}" role="switch" aria-checked="${enabled}" ${dis(disabled)}>${esc(label)}<i></i></button>`;
}
function field(key, title, body) {
  return `<div class="section" data-row="${key}"><label>${title}</label>${body}</div>`;
}
function options(list, v) {
  return list
    .map(
      (x) =>
        `<option value="${x[0]}" ${String(x[0]) === String(v) ? 'selected' : ''}>${esc(x[1])}</option>`,
    )
    .join('');
}
function setupDesk() {
  const d = Panel(),
    p = state.panel,
    s = device(p);
  $('main').innerHTML = `<div class="titlebar"><div id="targets">${twins()}</div><div class="tools">
  ${B('allOn', '全部开屏', 'sun', '', dis(!state.devices.length))}${B('allOff', '全部关屏', 'moon', '', dis(!state.devices.length))}</div></div>
  <div class="grid desk"><div style="min-width:0"><section class="card previewbox">
  <div class="devline"><div class="tinyrow"><h2>${d.name}预览</h2><i class="sep"></i><span>${d.size}</span><span id="liveRate"></span></div>
  ${toggle('power', s ? (s.enabled ? '屏幕已开' : '屏幕已关') : '屏幕离线', !!s?.enabled, !s)}</div>
  <div class="stage"><div class="bezel ${p}"><img id="frame" alt="屏幕内容" hidden><canvas id="liveCanvas" aria-label="实时屏幕画面" hidden></canvas></div><div id="stageHint" class="hint"><span class="spinner"></span></div><div class="mode" id="mode" hidden></div></div>
  <div class="actions" id="actions"></div></section>
  <section class="card playlist" id="playlist"></section></div><section class="card inspector" id="inspector"></section></div>`;
  controls();
  queue();
  inspector();
  lastSeq = 0;
  lastLiveKey = '';
  updatePreview();
}
function controls() {
  if (!$('actions')) return;
  const s = device(state.panel),
    pl = player(),
    running = active(pl),
    local = running && pl.mode === 'preview',
    physical = running && pl.mode === 'screen',
    empty = !P().playlist.length;
  const first = state.index[state.panel],
    n = P().playlist.length;
  const key = [state.panel, pl.phase, pl.mode, first, n, state.other.length, s?.enabled].join('|');
  $('liveRate').textContent = pl.measuredFps > 0 ? ' · ' + pl.measuredFps.toFixed(1) + ' FPS' : '';
  if (key === lastLiveKey) return;
  lastLiveKey = key;
  $('mode').hidden = !running;
  $('mode').innerHTML =
    dot(pl.phase === 'playing' ? 'good' : 'warn') +
    (pl.phase === 'paused'
      ? '等待开屏'
      : pl.phase === 'loading'
        ? '正在载入'
        : local
          ? '仅桌面预览'
          : '正在推送');
  $('actions').innerHTML =
    `<div class="tools">${iconButton('previous', '上一项', 'prev', dis(n < 2))}${B(local ? 'stop' : 'preview', local ? '停止预览' : '动态预览', local ? 'stop' : 'eye', '', dis(empty || physical))}${iconButton('next', '下一项', 'next', dis(n < 2))}</div>
  <div class="tools">${B(physical ? 'stop' : 'send', physical ? '停止推送' : '推送到' + Panel().name, physical ? 'stop' : 'play', physical ? 'bad' : 'primary', dis(!physical && (!s || empty)))}</div>`;
}
function queue() {
  const c = P(),
    q = $('playlist');
  if (!q) return;
  const n = c.playlist.length;
  q.innerHTML = `<div class="split"><h2>${Panel().name}播放列表<small>${n} 项</small></h2>
 <div class="tools">${B('repeat', c.loopOne ? '单项循环' : '列表循环', c.loopOne ? 'one' : 'loop', 'plain')}${B('browse', '素材中心', 'library', 'link')}</div></div>
 <div class="queue">${
   c.playlist
     .map((id, i) => {
       const a = item(id);
       return `<div class="song ${i === state.index[state.panel] ? 'selected' : ''}">
 <button class="pick" data-act="pick" data-i="${i}"><img class="thumb ${playingEdition(a) ? state.panel : ''}" data-thumb="${esc(id)}" data-for="${playingEdition(a) ? state.panel : ''}" alt=""><div class="name"><span class="ellipsis">${isPainter(id)?'梵高横屏 · 表盘 31':esc(a?.name || '素材已丢失')}</span><small class="ellipsis">${isPainter(id)?'动态表盘 · 960 × 360 · 实时数据':a ? esc(versionLabel(a)) + ' · ' + sec(a.duration) : '请移除这一项'}</small></div></button>
 <div class="tools">${iconButton('moveup', '上移', 'up', `data-i="${i}" ${dis(i === 0)}`)}${iconButton('movedown', '下移', 'down', `data-i="${i}" ${dis(i === n - 1)}`)}${iconButton('unqueue', '从列表移除', 'remove', `data-i="${i}"`)}</div></div>`;
     })
     .join('') || `<div class="empty">请在素材中心添加内容</div>`
 }</div>`;
  thumbs(q);
}
let areaRequest = 0;
async function showVideoArea() {
  const el=$('floatArea'), id=selected(), serial=++areaRequest;
  if (!el || state.panel!=='large') return;
  const asset=item(id);
  if (!asset) {el.textContent='选中一段大屏视频后显示可用空间。';return;}
  if (P().style==='none') {el.textContent='浮窗已关闭，视频保持原来的尺寸和位置。';return;}
  try {
    const area=await invoke('video_area',{panel:'large',profile:structuredClone(P()),id});
    if (!el.isConnected || serial!==areaRequest) return;
    el.classList.toggle('noRoom',area.margin!=null && !area.room);
    el.textContent=area.margin==null
      ? (P().metrics.length>4?'图片使用紧凑双列，切换到视频时自动避开主画面。':'图片沿用原有布局，视频的浮窗单独适配。')
      : area.room
        ? '两边各可用 '+area.margin+' px，浮窗只显示在边缘。'
        : (P().fit==='contain'?'画面两侧空间不足，浮窗自动隐藏。':'当前画面没有足够的侧边空间，浮窗隐藏。可选「完整显示」。');
  } catch {if (el.isConnected && serial===areaRequest) el.textContent='选好画面后自动检查两侧空间。';}
}
function queueOverlay() {
  const p=state.panel;
  if(!active(player())) {updatePreview(); return;}
  clearTimeout(overlayTimers[p]);
  overlayTimers[p]=setTimeout(()=>{
    const profile=structuredClone(state.profiles[p]);
    overlayTasks[p]=Promise.resolve(overlayTasks[p]).then(()=>invoke('update_overlay',{panel:p,profile})).catch(fail);
  },65);
}
function statusText(p) {
  if (!state.dirty.has(p)) return '本机已保存';
  if (!active(state.players[p])) return '修改待保存';
  return displayEdits.has(p)?'保存后重新加载视频':'浮窗待保存 · 播放不中断';
}
function inspector() {
  const c = P(),
    el = $('inspector');
  if (!el) return;
  const large = state.panel==='large';
  const target=item(selected());
  if(isPainter()) {
    el.innerHTML=`<div class="split"><h2>梵高横屏</h2><small>31 号表盘</small></div>
      <div class="painterInfo"><b>画板显示实时读数</b>
      <p>左侧显示上传、下载、内存、磁盘读写与本机时钟。中央画板显示 CPU，右侧画板显示显卡。</p>
      <div class="painterTags"><span>CPU 温度</span><span>显卡温度</span><span>使用率</span><span>频率</span><span>风扇</span></div>
      <p>缺少读数时显示 --。温度可在「硬件监控」中连接。</p>
      <p>此表盘使用独立布局。普通视频会继续使用之前的浮窗设置。</p></div>
      ${field('fps','帧率',`<select id="fps" data-set="fps" aria-label="帧率">${options([1,4,6,8,10,12,15,16].map(f=>[f,f+' FPS']),c.fps)}</select>`)}
      <div class="split">${B('plain31','只用蓝色底图',null,'plain')}${B('go','硬件监控','stats','link','data-page="hardware"')}</div>
      <div class="saveRow"><span class="savedLabel" id="saveStatus">${statusText(state.panel)}</span>${B('save','保存设置','check')}</div>`;
    return;
  }
  const useFloat=large && (!target || isVideo(target) || /\.gif$/i.test(target.file) || (c.metrics.length>4 && c.style!=='clock'));
  const monitoring = ['strip', 'dashboard', 'meters', 'rings'].includes(c.style);
  const hasEdition = c.playlist.some((id) => edition(item(id)));
  const floating=large && state.largePane==='float';
  el.innerHTML = `<div class="split ${large?'panelHead':''}">${large?`<div class="panelChooser" role="group" aria-label="大屏设置">
  ${B('pane','视频设置',null,!floating?'current':'',`data-page-key="video" aria-pressed="${!floating}"`)}
  ${B('pane','大屏浮窗',null,floating?'current':'',`data-page-key="float" aria-pressed="${floating}"`)}</div>`:'<h2>画面设置</h2>'}
  ${B('copy', large?'复制到小屏':'复制画面到大屏', null, 'link')}</div>
  <div class="movieSettings" ${floating?'hidden':''}>
 ${hasEdition ? field('videoVersion', '视频来源', segment('videoVersion', { screen: Panel().name + '版 · ' + Panel().size, original: '原片' }, c.videoVersion || 'screen')) : ''}
 ${field('fit', '画面适配', segment('fit', { cover: '铺满裁剪', contain: '完整显示', stretch: '拉伸' }, c.fit))}
 <div class="duo">${field(
   'fps',
   '帧率',
   `<select id="fps" data-set="fps" aria-label="帧率">${options(
     [1, 4, 6, 8, 10, 12, 15, 16].map((f) => [f, f + ' FPS']),
     c.fps,
   )}</select>`,
 )}
 ${field(
   'rotation',
   '内容旋转',
   `<select id="rotation" data-set="rotation" aria-label="内容旋转">${options(
     [0, 90, 180, 270].map((d) => [d, d + '°']),
     c.rotation,
   )}</select>`,
 )}</div>
 ${c.playlist.some((id) => item(id)?.duration === 0) ? field('pictureSeconds', '静态图片停留时间（秒）', `<input aria-label="静态图片停留时间" data-set="pictureSeconds" type="number" min="1" max="3600" value="${c.pictureSeconds}">`) : ''}
 </div>
 ${large?'<div id="floatArea" role="status" class="floatArea">正在检查两侧空间</div>':''}
 <div class="monitorSettings" ${large&&!floating?'hidden':''}>
 ${large?'':'<hr><div class="split"><h2>小屏监控</h2><small>多于 4 项自动缩小</small></div>'}
 <div class="section monitorStyles">${segment('style', { none: '关闭', strip: useFloat?'紧凑列表':'数据条', clock: '时钟', dashboard: '仪表盘', rings: '环形仪表', meters: '分段读数' }, c.style)}</div>
 ${useFloat && c.style!=='none' ? `<div class="duo floatPos">
 ${field('floatDock','浮窗位置',segment('floatDock',c.style==='clock'?{left:'左侧',right:'右侧'}:{left:'左侧',both:'双侧',right:'右侧'},c.style==='clock' && c.floatDock!=='right'?'left':c.floatDock||'both'))}
 ${field('floatAlign','垂直对齐',segment('floatAlign',{top:'上',center:'中',bottom:'下'},c.floatAlign||'center'))}
 </div>
 <div class="section opacity floatScale"><label>浮窗大小 <input id="floatScale" type="range" min="70" max="115" step="5" value="${c.floatScale??85}"><span id="floatScaleVal">${c.floatScale??85}%</span></label></div>`:''}
 ${
   monitoring
     ? field(
         'metrics',
         `<span class="split">监控项目 <span>${c.metrics.length} / ${metricNames.length}</span></span>`,
         `<div class="quickMetrics">${Object.entries({basic:'基础 4 项',normal:'常用 8 项',valid:'仅可用',all:'全部 '+metricNames.length+' 项'}).map(([k,t])=>B('metricPreset',t,null,'',`data-key="${k}"`)).join('')}</div>
         <div class="checks">${Object.entries(metricLabels)
           .map(([key, label]) =>
             B(
               'metric',
               label,
               null,
               c.metrics.includes(key) ? 'picked' : '',
               `data-key="${key}" aria-pressed="${c.metrics.includes(key)}" title="${label}${state.metrics.at && !availableMetrics().includes(key)?' · 暂无读数':''}"`,
             ),
           )
         .join('')}</div>`,
       )
     : ''
 }
 ${
   c.style !== 'none'
     ? `<div class="${useFloat?'floatAccent':'duo'}">${useFloat?'':field('anchor', '显示位置', segment('anchor', { top: '顶部', bottom: '底部' }, c.anchor))}
 ${field(
   'accent',
   '强调色',
   `<div class="swatches" style="height:37px">${Object.entries(colors)
     .map(
       ([k, [label, color]]) =>
         `<button data-act="setting" data-key="accent" data-value="${k}" title="${label}" aria-label="${label}" class="${k === c.accent ? 'picked' : ''}" style="--swatch:${color}"></button>`,
     )
     .join('')}</div>`,
 )}</div>
 <div class="section opacity"><label>底色不透明度 <input id="opacity" data-set="opacity" style="flex:1;width:50%" type="range" min="0" max="100" value="${c.opacity}"><span id="opacityVal">${c.opacity}%</span></label></div>`
     : ''
 }
 </div>
 <div class="saveRow"><span class="savedLabel" id="saveStatus">${statusText(state.panel)}</span>${B('save', '保存设置', 'check')}</div>`;
 if(large && target?.id===dial31Id)el.insertAdjacentHTML('afterbegin',B('enable31','启用梵高横屏','dial','primary'));
 showVideoArea();
}

async function thumbs(parent) {
  const pictures = [...parent.querySelectorAll('img[data-thumb]')];
  const load = async (img) => {
    const id = img.dataset.thumb;
    const panel = img.dataset.for || null,
      key = (panel || 'original') + ':' + id;
    if (!thumbCache.has(key))
      thumbCache.set(
        key,
        invoke('thumbnail', { id, panel }).catch(() => {
          thumbCache.delete(key);
          return null;
        }),
      );
    const src = await thumbCache.get(key);
    if (src && img.isConnected) img.src = src;
  };
  for (let i = 0; i < pictures.length; i += 6) {
    if (!parent.isConnected) return;
    await Promise.all(pictures.slice(i, i + 6).map(load));
  }
}
const dialTypes = { cover: '标准图', portrait: '竖版', alternate: '另一版本' };
const dialState = { scope: 'all', query: '', cache: new Map() };
const dialPack = (x) => (state.presets?.packages || []).find((r) => r.dial === x.dial && r.assets?.length);
function readDial(row, kind) {
  const sha = row.images[kind]?.sha256;
  if (!sha) throw new Error('此版本没有对应的样图');
  if (!dialState.cache.has(sha)) {
    const pending = invoke('dial_image', { dial: row.dial, kind }).catch((e) => {
      dialState.cache.delete(sha);
      throw e;
    });
    dialState.cache.set(sha, pending);
  }
  return dialState.cache.get(sha);
}
async function viewDial(number, kind) {
  const row = state.gallery.views.find((r) => r.dial === number);
  if (!row) return;
  kind = kind || (dialState.scope === 'portrait' && row.images.portrait ? 'portrait' : 'cover');
  const pack = dialPack(row);
  const switches = Object.keys(dialTypes)
    .filter((k) => row.images[k])
    .map((k) =>
      B('viewDial', dialTypes[k], null, k === kind ? 'picked' : '', `data-i="${number}" data-kind="${k}"`),
    )
    .join('');
  modal(
    '表盘 ' + number + ' · ' + row.title,
    `<img id="dialDemo" class="preview dialDemo" alt="正在载入原图">
 <div class="split"><div class="filters">${switches}</div><small id="dialSize"></small></div>
 <p>${pack ? '本机已有 ' + esc(pack.package) + '，可使用其中的 ' + pack.assets.length + ' 份素材。' : '本机没有这个编号的独立素材包。图鉴只展示官方示例。'}</p>`,
    saveButton('view:'+number+':'+kind,state.panel,'保存本屏样图') +
      (pack
        ? B('packMedia', '查看表盘素材', 'library', '', `data-i="${number}"`)
        : B('official', '查看来源', 'info')) +
      (state.layouts?.has(number)
        ? B('layout', '试看本地组合', 'dial', 'primary', `data-i="${number}"`)
        : ''),
  );
  const img = $('dialDemo'),
    size = $('dialSize');
  img.onload = () => {
    size.textContent =
      img.naturalWidth + ' × ' + img.naturalHeight + ' · ' + formatSize(row.images[kind].bytes);
  };
  img.src = await readDial(row, kind);
}
async function layoutDemo(number,target){
  const cfg=state.layouts.get(number);
  if(!cfg||!screens[target])throw new Error('未找到对应布局');
  const row=state.gallery.views.find(v=>v.dial===number), id=cfg.playlist[0];
  const {profile}=mediaProposal(id,target,number);
  const selectors=Object.entries(screens).map(([key,s])=>B('layout',s.name+' '+s.size,null,key===target?'picked':'',`data-i="${number}" data-panel="${key}"`)).join('');
  modal('表盘 '+number+' · '+dialTitle(row,target),
  `<img id="layoutDemo" class="preview" alt="正在渲染本机读数"><div class="filters">${selectors}</div>
  <p>使用当前硬件读数预览。保存表盘包可离线留存原始素材和本屏布局，应用前可核对目标屏幕。</p>`,
  B('viewDial','官方样图',null,'plain',`data-i="${number}"`)+saveButton('dial:'+number,target,'保存表盘包')+
  B('useLayout','载入草稿','add','',`data-i="${number}" data-panel="${target}" disabled`)+applicationButton(id,target,number,true));
  const img=$('layoutDemo'),buttons=[...$('dialog').querySelectorAll('[data-act=useLayout],[data-act=applyMedia]')];
  const url=await invoke('preview',{panel:target,profile,id});
  if(!img.isConnected)return;
  img.src=url;
  await img.decode();
  for(const b of buttons)if(b.isConnected)b.disabled=false;
}
function infoCard(title, lines) {
  return `<article class="card info"><h2>${esc(title)}</h2>${lines.map(([k, v]) => `<div class="statline"><span>${esc(k)}</span><strong>${esc(v)}</strong></div>`).join('')}</article>`;
}
function num(n, s = '', digits = 0) {
  return Number.isFinite(n) ? n.toFixed(digits) + s : '--';
}
function graph(k, color) {
  const canvas = $('graph-' + k);
  if (!canvas) return;
  const ratio = Math.max(1, window.devicePixelRatio || 1),
    w = (canvas.width = Math.ceil(canvas.clientWidth * ratio)),
    h = (canvas.height = Math.ceil(canvas.clientHeight * ratio));
  const c = canvas.getContext('2d');
  const list = state.traces[k];
  c.strokeStyle = '#8196a31c';
  c.lineWidth = 1;
  for (let j = 1; j < 4; j++) {
    c.beginPath();
    c.moveTo(0, (h * j) / 4);
    c.lineTo(w, (h * j) / 4);
    c.stroke();
  }
  c.strokeStyle = color;
  c.lineWidth = 1.8 * ratio;
  c.lineJoin = 'round';
  const fill = c.createLinearGradient(0, 0, 0, h);
  fill.addColorStop(0, color + '5c');
  fill.addColorStop(1, color + '04');
  let run = [];
  function trace() {
    if (!run.length) return;
    c.beginPath();
    run.forEach(([x, y], i) => (i ? c.lineTo(x, y) : c.moveTo(x, y)));
    c.stroke();
    const [x, y] = run.at(-1);
    c.lineTo(x, h);
    c.lineTo(run[0][0], h);
    c.closePath();
    c.fillStyle = fill;
    c.fill();
    c.beginPath();
    c.arc(x, y, 2.4 * ratio, 0, Math.PI * 2);
    c.fillStyle = color;
    c.fill();
    run = [];
  }
  list.forEach((v, i) => {
    if (v == null) {
      trace();
      return;
    }
    run.push([
      ((i + 60 - list.length) * (w - 3 * ratio)) / 59,
      (h - 7 * ratio) * (1 - Math.min(1, v / 100)) + 3 * ratio,
    ]);
  });
  trace();
}
const charts = [
  ['cpu', 'CPU 使用率', '%', 'chip', '#8beac5'],
  ['cpuTemp', 'CPU 温度', '°C', 'heat', '#ff9f89'],
  ['gpu', 'GPU 使用率', '%', 'stats', '#88caff'],
  ['ram', '内存占用', '%', 'memory', '#c6abfd'],
  ['gpuTemp', '显卡温度', '°C', 'heat', '#f1be84'],
];
function hardware() {
  $('main').innerHTML =
    `<div class="titlebar"><div><h1>硬件监控</h1><p>每秒采样一次，图表显示最近 60 个采样点。</p></div><div class="inline" id="sample"></div></div>
 <section class="stats">${charts.map(([id, label, unit, ic, color]) => `<article class="card stat" style="--color:${color}"><div class="split"><h3>${label}</h3><span class="ico">${I(ic)}</span></div><strong id="val-${id}"></strong><canvas id="graph-${id}" aria-label="${label}历史"></canvas></article>`).join('')}</section>
 <div class="sensor-line"><div>${I('heat')}<span id="cpu-source" aria-live="polite"></span></div><span id="cpu-action"></span></div>
 <section class="grid monitorinfo" id="info"></section><div class="libnotice">${I('info')}CPU 温度按需采集，首次连接需要管理员授权，退出控制台即停止。显卡读数来自 AMD ADL。缺失的读数显示为 --。</div>`;
  hardwareUpdate();
}
function hardwareUpdate() {
  if (!$('sample')) return;
  const m = state.metrics;
  $('sample').innerHTML = m.at
    ? dot('good') +
      '<small>最近更新 ' +
      new Date(m.at).toLocaleTimeString('zh-CN', { hour12: false }) +
      '</small>'
    : dot('warn') + '等待采样';
  const source = m.cpuTempSource || '尚未连接 CPU 温度';
  $('cpu-source').textContent = source + (m.cpuTempAt ? '  ·  ' + new Date(m.cpuTempAt).toLocaleTimeString('zh-CN',{hour12:false}) : '');
  const connected = !!m.cpuReaderOwned;
  const action = $('cpu-action');
  if(action.dataset.owned !== String(connected)) {
    action.dataset.owned=String(connected);
    action.innerHTML=B('cpuConnection',connected?'停止采集':'连接 CPU 温度',connected?'stop':'chip','',
      `data-enable="${!connected}" title="只读取 CPU 传感器。授权仅用于本次控制台会话。"`);
  }
  for (const [key, , unit, , color] of charts) {
    const reading=key==='cpuTemp'?num(m.cpuTempExact ?? m.cpuTemp,'',1):num(m[key]);
    $('val-' + key).innerHTML = reading + `<em>${unit}</em>`;
    graph(key, color);
  }
  const ram = m.ramUsed == null ? '--' : num(m.ramUsed, '', 1) + ' / ' + num(m.ramTotal, ' GiB', 1);
  $('info').innerHTML =
    infoCard('处理器与图形设备', [
      ['CPU', m.cpuName || '--'],
      ['CPU 温度', num(m.cpuTempExact ?? m.cpuTemp, ' °C',1)],
      ['GPU', m.gpuName || '--'],
      ['显卡频率', num(m.gpuClock, ' MHz')],
      ['显卡风扇', num(m.fan, ' RPM')],
    ]) +
    infoCard('内存与吞吐量', [
      ['物理内存', ram],
      ['当前网卡', m.network || '--'],
      ['下载 / 上传', num(m.rx, '', 2) + ' / ' + num(m.tx, ' MiB/s', 2)],
      ['磁盘读取', num(m.diskRead, ' MiB/s', 2)],
      ['磁盘写入', num(m.diskWrite, ' MiB/s', 2)],
    ]);
}
function timeView() {
  const s = state.plan?.schedule,
    o = s?.off,
    a = s?.on,
    live = !!state.plan?.live;
  const on = a?.time || '06:00',
    off = o?.time || '23:00',
    both = !!(o?.enabled && a?.enabled);
  const verified = state.plan?.at
    ? new Date(state.plan.at).toLocaleString('zh-CN', { hour12: false })
    : '无';
  const error = state.plan?.error || '';
  const last = (x) =>
    x == null || x === -1 ? '暂无记录' : x === 0 ? '成功' : x === 267011 ? '尚未运行' : '返回码 ' + x;
  $('main').innerHTML =
    `<div class="titlebar"><div><h1>定时开关</h1><p>由 Windows 计划任务执行，两块屏幕共用一组时间。</p></div>${B('reloadPlan', '重新读取', 'refresh')}</div>
 <section class="grid clockgrid"><article class="card clockbox">
 <div class="split"><h2>每日时段</h2>${toggle('enable', both ? '已启用' : s && a.enabled !== o.enabled ? '部分启用' : s ? '已停用' : '未读取', both, !live)}</div>
 <div class="timeslots">
  <div class="timeitem"><label for="onTime">${I('sun')}开屏</label><input id="onTime" type="time" value="${esc(on)}" required ${dis(!live)}></div>
  <div class="timeitem"><label for="offTime">${I('moon')}关屏</label><input id="offTime" type="time" value="${esc(off)}" required ${dis(!live)}></div>
 </div>
 <div id="timeline" class="timeline"></div><div class="split scale"><span>00</span><span>06</span><span>12</span><span>18</span><span>24</span></div>
 <div class="split"><span id="daytime"></span><small>Windows 本地时间</small></div>
 <div class="saveRow"><small>只更新现有的两条任务</small>${B('saveTime', '保存定时', 'check', 'primary', dis(!live))}</div>
 ${!live ? `<div class="note">${I('info')}<div>${s ? '显示上次核验记录，当前为只读。' : '未读取任务，显示默认时间。'}<br>${esc(error)}<br>可在程序目录双击「设置定时.cmd」核验或修改时间。 ${B('appFolder', '打开目录', 'folder', 'link')}</div></div>` : ''}
 </article>
 <article class="card clockbox"><h2>执行状态</h2><div style="height:16px"></div>
 ${[
   ['读取方式', live ? 'Windows 实时读取' : s ? '上次核验记录' : '不可用'],
   ['核验时间', verified],
   ['最近开屏', last(a?.lastResult)],
   ['最近关屏', last(o?.lastResult)],
   ['执行程序', a?.here && o?.here ? 'MythCool Studio' : s ? '其他控制程序' : '--'],
   ['唤醒电脑', s ? (o.wake || a.wake ? '是' : '否') : '--'],
 ]
   .map(([key, v]) => `<div class="statline"><span>${key}</span><strong>${esc(v)}</strong></div>`)
   .join('')}
 <p class="path">${esc(o?.executable || '')}</p>
 </article></section>
 <div class="libnotice">${I('info')}计划任务仅在用户已登录时运行。错过关屏时间不会补关，唤醒后只在开屏时段补开。退出控制台不影响系统定时。</div>`;
  drawTime();
}
function drawTime() {
  const min = (s) => (s ? Number(s.slice(0, 2)) * 60 + Number(s.slice(-2)) : NaN);
  const a = min($('onTime').value),
    b = min($('offTime').value),
    hours = (b - a + 1440) % 1440;
  if (!hours || !Number.isFinite(hours)) {
    $('daytime').textContent = '请选择不同的开关时间';
    $('timeline').innerHTML = '';
    return;
  }
  const points = [0, a, b, 1440].sort((a, b) => a - b);
  $('timeline').innerHTML = points
    .slice(0, 3)
    .map((x, i) => {
      const enabled = a < b ? x >= a && x < b : x >= a || x < b;
      return `<span style="background:${enabled ? '#89e9c3' : '#354356'};width:${(points[i + 1] - x) / 14.4}%"></span>`;
    })
    .join('');
  $('daytime').innerHTML =
    `<small>亮屏时长　</small><b class="mint">${Math.floor(hours / 60)} 小时${hours % 60 ? ' ' + (hours % 60) + ' 分钟' : ''}</b>`;
}

function page() {
  clearTimeout(previewTimer);
  renderToken++;
  lastSeq = 0;
  lastLiveKey = '';
  setHeader();
  ({ console: setupDesk, library, hardware, timer: timeView })[state.page]();
}
function go(name) {
  state.page = name;
  page();
  window.scrollTo(0, 0);
}
function showHint(text, busy = false) {
  if (!$('stageHint')) return;
  $('stageHint').hidden = !text && !busy;
  $('stageHint').innerHTML = (busy ? '<i class="spinner"></i>' : '') + esc(text);
}
function showFrame(src) {
  if (!$('frame')) return;
  $('liveCanvas').hidden = true;
  $('frame').src = src;
  $('frame').hidden = false;
  showHint('');
}
function updatePreview() {
  clearTimeout(previewTimer);
  const token = ++renderToken;
  if (state.page !== 'console' || !$('frame') || active(player())) return;
  const panel = state.panel,
    profile = structuredClone(P()),
    id = selected();
  if (!id) {
    $('frame').hidden = true;
    $('liveCanvas').hidden = true;
    showHint('请先添加一项素材');
    return;
  }
  if (!$('frame').src) showHint('', true);
  previewTimer = setTimeout(async () => {
    try {
      const result = await invoke('preview', { panel, profile, id });
      if (token === renderToken && state.page === 'console' && !active(player())) showFrame(result);
    } catch (e) {
      if (token === renderToken) showHint(String(e));
    }
  }, 130);
}
function drawPacket(canvas, panel, data) {
  const bytes = data instanceof ArrayBuffer ? new Uint8Array(data)
    : ArrayBuffer.isView(data) ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength)
    : Array.isArray(data) ? Uint8Array.from(data) : null;
  if (!bytes || !bytes.byteLength) return 0;
  if (bytes.byteLength < 12) throw Error('桌面预览数据不完整');
  const header = new DataView(bytes.buffer, bytes.byteOffset, 12);
  const seq = Number(header.getBigUint64(0, true));
  const w = header.getUint16(8, true), h = header.getUint16(10, true);
  if (screens[panel].size !== w + ' × ' + h || bytes.byteLength !== 12 + w * h * 4)
    throw Error('桌面预览尺寸不符');
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  const pixels = new Uint8ClampedArray(bytes.buffer, bytes.byteOffset + 12, w * h * 4);
  canvas.getContext('2d', { alpha: false }).putImageData(new ImageData(pixels, w, h), 0, 0);
  return seq;
}
async function live() {
  if (
    frameBusy ||
    !desktopVisible ||
    document.hidden ||
    state.page !== 'console' ||
    !active(player()) ||
    player().phase === 'paused'
  )
    return;
  frameBusy = true;
  const panel = state.panel,
    token = renderToken;
  try {
    const v = await invoke('frame', { panel, previous: lastSeq });
    const canvas = $('liveCanvas');
    if (v && desktopVisible && token === renderToken && panel === state.panel && active(player()) && canvas) {
      const seq = drawPacket(canvas, panel, v);
      if (seq) {
        lastSeq = seq;
        $('frame').hidden = true;
        canvas.hidden = false;
        showHint('');
      }
    }
  } catch (e) {
    showHint(String(e));
  } finally {
    frameBusy = false;
  }
}
async function refresh(show = false) {
  const r = await invoke('panels');
  state.devices = r.panels;
  state.deviceErrors = r.messages || [];
  if (show) toast(r.messages.join('\n'), !r.ok);
  setHeader();
  if (state.page === 'console') setupDesk();
}
async function readTasks() {
  try {
    state.plan = await invoke('task_status');
  } catch (e) {
    state.plan = { error: String(e), live: false };
  }
  setHeader();
  if (state.page === 'timer') timeView();
}
function scheduleDraft() {
  if (!$('onTime') || !$('offTime')) return false;
  const p = state.plan?.schedule;
  const enabled = document.querySelector('[data-act=enable]')?.getAttribute('aria-checked') === 'true';
  return $('onTime').value !== $('onTime').defaultValue || $('offTime').value !== $('offTime').defaultValue ||
    enabled !== !!(p?.on?.enabled && p?.off?.enabled);
}
function parkWindow() {
  desktopVisible = false;
  clearTimeout(previewTimer);
  // A draft must survive closing to the tray, including partially typed timer values.
  if (releasing || state.dirty.size || state.pending.size || $('dialog').open || scheduleDraft()) return;
  releasing = true;
  invoke('release_window').catch(fail).finally(() => { releasing = false; });
}
window.addEventListener('studio-parked', parkWindow);
async function pulse() {
  if (pulseBusy) return;
  pulseBusy = true;
  try {
    const r = await invoke('pulse'),
      before = player(),
      was = state.other.join();
    desktopVisible = r.visible !== false && !r.parked;
    if (r.parked) parkWindow();
    if (!desktopVisible) return;
    state.metrics = r.metrics;
    state.players = r.players;
    state.other = r.competing;
    if (was !== state.other.join()) setHeader();
    if (r.metrics.at && r.metrics.at !== lastTrace) {
      lastTrace = r.metrics.at;
      for (const k in state.traces) {
        let trace = state.traces[k];
        trace.push(k==='cpuTemp' ? (r.metrics.cpuTempExact ?? r.metrics.cpuTemp) : r.metrics[k]);
        if (trace.length > 60) trace.shift();
      }
      hardwareUpdate();
      if (
        r.visible !== false &&
        !document.hidden &&
        state.page === 'console' &&
        !active(player()) &&
        P().style !== 'none' &&
        Date.now() > nextPreview
      ) {
        nextPreview = Date.now() + 10000;
        updatePreview();
      }
    }
    if (r.changed && !state.pending.has('power')) await refresh();
    if (state.page === 'console' && $('frame')) {
      const v = player();
      if (v.error && v.error !== before.error) toast(v.error, true);
      if (!displayEdits.has(state.panel) && active(v) && v.current && v.current !== selected()) {
        const match = P().playlist.indexOf(v.current);
        if (match >= 0) {
          state.index[state.panel] = match;
          queue();
          inspector();
        }
      }
      if (active(before) && !active(v)) {
        lastSeq = 0;
        updatePreview();
      }
      controls();
    }
  } catch (e) {
    if (!state.lost) {
      toast('控制台状态读取失败，' + e, true);
      state.lost = true;
    }
  } finally {
    pulseBusy = false;
  }
}
function mark(layerOnly=false) {
  state.dirty.add(state.panel);
  if(!layerOnly) displayEdits.add(state.panel);
  if ($('saveStatus')) $('saveStatus').textContent = statusText(state.panel);
}
async function persist(p = state.panel) {
  const profile = structuredClone(state.profiles[p]);
  clearTimeout(overlayTimers[p]);
  await overlayTasks[p];
  const continuous=await invoke('save_profile', { panel: p, profile });
  if (JSON.stringify(profile) === JSON.stringify(state.profiles[p])) {
    state.dirty.delete(p);
    displayEdits.delete(p);
  }
  if (p === state.panel && $('saveStatus'))
    $('saveStatus').textContent = statusText(p);
  return continuous===true;
}
async function play(mode, p = state.panel) {
  const profile = state.profiles[p];
  if (!profile.playlist.length) {
    toast('先添加素材');
    return;
  }
  if (mode === 'screen' && state.other.length) {
    modal(
      '请先释放屏幕',
      `<p>检测到 ${esc(state.other.join('、'))} 正在运行。为避免两路程序争用同一块 USB 屏幕，请先从托盘退出官方程序。开关屏与桌面预览仍可使用。</p>`,
      B('dismiss', '关闭') + B('localInstead', '仅在桌面预览', 'eye', 'primary'),
    );
    return;
  }
  const first = state.index[p];
  renderToken++;
  lastSeq = 0;
  lastLiveKey = '';
  clearTimeout(overlayTimers[p]);
  await overlayTasks[p];
  await invoke('play', { panel: p, profile: structuredClone(profile), mode, first });
  state.dirty.delete(p);
  displayEdits.delete(p);
  state.players[p] = { mode, phase: 'loading', current: profile.playlist[first] };
  if (state.panel === p) {
    controls();
    if ($('saveStatus')) $('saveStatus').textContent = '本机已保存';
  }
}
async function halt(p = state.panel) {
  clearTimeout(overlayTimers[p]);
  await overlayTasks[p];
  await invoke('stop', { panel: p });
  state.players[p] = {};
  lastSeq = 0;
  lastLiveKey = '';
  controls();
  updatePreview();
}
async function changedList() {
  const p = state.panel,
    pl = player();
  mark();
  if (state.page === 'console') {
    queue();
    controls();
    inspector();
    updatePreview();
  } else results();
  await persist(p);
  if (active(pl)) {
    if (!state.profiles[p].playlist.length) {
      await halt(p);
    } else if (pl.phase !== 'paused') {
      await play(pl.mode, p);
    } else {
      await halt(p);
      toast('列表已修改，开屏后可重新推送');
    }
  }
}
async function power(panel, on) {
  const r = await invoke('power', { panel, on });
  await refresh();
  toast(r.messages.join('\n'), !r.ok);
}
async function cmd(btn) {
  const a = btn.dataset.act,
    d = btn.dataset,
    i = Number(d.i),
    p = state.panel,
    c = P(),
    v = player(),
    n = c.playlist.length;
  switch (a) {
    case 'go':
      go(d.page);
      break;
    case 'device':
      state.panel = d.panel;
      page();
      break;
    case 'pane':
      state.largePane=d.pageKey;
      inspector();
      break;
    case 'videoPanel':
      if(!screens[d.panel])break;
      state.panel = d.panel;
      if (state.filter.startsWith('表盘包 '))state.filter='表盘';
      library();
      break;
    case 'refresh':
      await refresh(true);
      break;
    case 'power':
      if (device(p)) await power(p, !device(p).enabled);
      break;
    case 'allOn':
    case 'allOff':
      await power(null, a === 'allOn');
      break;
    case 'browse':
      state.filter = '可播放';
      state.query = '';
      go('library');
      break;
    case 'return':
      go('console');
      break;
    case 'setting':
      c[d.key] = d.value;
      mark(floatKeys.has(d.key));
      if (d.key === 'videoVersion') queue();
      inspector();
      if(floatKeys.has(d.key)) queueOverlay(); else updatePreview();
      break;
    case 'metricPreset': {
      const keys=metricPreset(d.key);
      if(!keys.length) {toast('正在等待硬件采样');break;}
      c.metrics=keys;
      mark(true);
      inspector();
      queueOverlay();
      break;
    }
    case 'metric': {
      const idx = c.metrics.indexOf(d.key);
      if (idx >= 0) {
        if (c.metrics.length === 1) {
          toast('至少保留一个监控项目');
          break;
        }
        c.metrics.splice(idx, 1);
      } else {
        if (c.metrics.length >= metricNames.length) {
          toast('已选全部监控项目');
          break;
        }
        c.metrics.push(d.key);
      }
      mark(true);
      inspector();
      queueOverlay();
      break;
    }
    case 'save': {
      const continuous=await persist(p);
      if (active(v) && v.phase !== 'paused' && !continuous) await play(v.mode,p);
      toast(continuous?'浮窗已保存，视频继续播放':v.phase === 'paused' ? '设置已保存，重新推送时生效' : '已保存' + screens[p].name + '设置');
      break;
    }
    case 'plain31':
    case 'enable31': {
      if (p!=='large' || selected()!==dial31Id) break;
      c.painter=a==='enable31';
      if(c.painter)c.rotation=0;
      await changedList();
      break;
    }
    case 'copy': {
      const target = p === 'small' ? 'large' : 'small';
      if (active(state.players[target])) {
        toast('请先停止另一块屏幕的播放');
        break;
      }
      modal(
        '复制到' + screens[target].name,
        `<p>只复制画面与监控设置。${screens[target].name}的播放列表、视频来源、图片时长和循环方式都将保留。</p>`,
        B('dismiss', '取消') + B('confirmCopy', '确认复制', 'check', 'primary'),
      );
      break;
    }
    case 'confirmCopy': {
      const target = p === 'small' ? 'large' : 'small';
      if (active(state.players[target])) {
        toast('请先停止另一块屏幕的播放');
        break;
      }
      const prior = state.profiles[target];
      const next = structuredClone({
        ...c,
        painter: prior.painter||false,
        playlist: prior.playlist,
        videoVersion: prior.videoVersion || 'screen',
        floatDock:prior.floatDock||'both',
        floatAlign:prior.floatAlign||'center',
        floatScale:prior.floatScale??85,
        loopOne: prior.loopOne,
        pictureSeconds: prior.pictureSeconds,
      });
      await invoke('save_profile', { panel: target, profile: next });
      state.profiles[target] = next;
      state.dirty.delete(target);
      displayEdits.delete(target);
      $('dialog').close();
      toast('画面设置已复制，两块屏的播放列表保持独立');
      break;
    }
    case 'repeat':
      c.loopOne = !c.loopOne;
      await changedList();
      break;
    case 'previous':
    case 'next':
    case 'pick':
      if (n) {
        state.index[p] = a === 'pick' ? i : (state.index[p] + (a === 'next' ? 1 : -1) + n) % n;
        queue();
        inspector();
        if (active(v) && v.phase !== 'paused') await play(v.mode);
        else updatePreview();
      }
      break;
    case 'moveup':
    case 'movedown': {
      const keep = selected(),
        dst = i + (a === 'moveup' ? -1 : 1);
      if (dst < 0 || dst >= n) break;
      [c.playlist[dst], c.playlist[i]] = [c.playlist[i], c.playlist[dst]];
      state.index[p] = Math.max(c.playlist.indexOf(keep), 0);
      await changedList();
      break;
    }
    case 'unqueue': {
      const keep = selected();
      c.playlist.splice(i, 1);
      state.index[p] = Math.max(c.playlist.indexOf(keep), 0);
      await changedList();
      break;
    }
    case 'filter':
      state.filter = d.group;
      state.query='';
      dialState.scope='all';
      library();
      break;
    case 'viewDial':
      await viewDial(i, d.kind);
      break;
    case 'layout':
      await layoutDemo(i, d.panel || p);
      break;
    case 'useLayout': {
      const layout=state.layouts.get(i);
      if(!layout)throw new Error('找不到布局');
      stageMedia(layout.playlist[0],d.panel,i);
      break;
    }
    case 'wallpapers':
    case 'packMedia':
      if ($('dialog').open) $('dialog').close();
      state.filter = a === 'wallpapers' ? '壁纸' : '表盘包 ' + i;
      state.query = '';
      go('library');
      break;
    case 'inspect':
      await inspect(d.id);
      break;
    case 'addItem': {
      const row = item(d.id);
      if (!row || !allowed(row,p) || d.for!==p) throw new Error('已切换屏幕，请重新选择');
      const list=c.playlist, index=list.indexOf(d.id), keep=selected();
      if(index<0 && list.length>=96)throw new Error('列表已满，请先移除一项');
      if(index<0) list.push(d.id);else list.splice(index,1);
      state.index[p]=Math.max(0,list.indexOf(keep));
      mark();
      results();
      toast((index<0?'已加入':'已移出')+screens[p].name+'草稿，保存或推送后生效');
      break;
    }
    case 'preview':
    case 'localInstead':
      $('dialog').close();
      await play('preview');
      break;
    case 'send':
      await play('screen');
      break;
    case 'stop':
      await halt();
      break;
    case 'folder':
      await invoke('reveal', { target: 'media' });
      break;
    case 'videoFolder':
      await invoke('reveal', { target: p });
      break;
    case 'downloadFolder':
      await invoke('reveal', { target: 'downloads-' + p });
      break;
    case 'appFolder':
      await invoke('reveal', { target: 'app' });
      break;
    case 'onlineLibrary':
      if ($('dialog').open) $('dialog').close();
      await officialPicker.open(state.panel);
      break;
    case 'sync': await showUpdates();break;
    case 'checkSource': await checkSource(false);break;
    case 'fetchSource': await checkSource(true);break;
    case 'keepNew': await keepNew();break;
    case 'saveMedia': await saveMaterial(d.key,d.for);break;
    case 'savedFolder': await invoke('reveal',{target:'saved-'+d.for});break;
    case 'seeExample': await seeExample(d.kind,i);break;
    case 'draft': stageMedia(d.id,d.for);break;
    case 'applyMedia': await confirmMedia(d.id,d.for,i);break;
    case 'confirmMedia': await sendMedia(d.id,d.for,i);break;
    case 'clearSearch': state.query='';state.filter='可播放';library();break;
    case 'dialScope': dialState.scope=d.scope;library();break;
    case 'official': {
      const content = (state.presets.packages || [])
        .map(
          (x) =>
            `<div class="statline"><span>${esc(x.package)}</span><strong>${x.assets.length} 项 · ${esc(x.version)}</strong></div>`,
        )
        .join('');
      modal(
        '官方表盘来源',
        `<p>「官方素材」按屏幕勾选下载。视频来自官方发行包，实时表盘使用官方底图和本机硬件读数。表盘样图只供参考。</p>${content}<p>需要账号或独立图层包的动态皮肤，请先在官方客户端获取，再点「本机与更新」导入。</p>`,
        B('onlineLibrary','官方素材','cloud','primary') +
        B('dismiss', '关闭') +
          B('rawFolder', '打开原包目录', 'folder') +
          B('openVendor', '打开官方客户端', 'screen'),
      );
      break;
    }
    case 'rawFolder':
      await invoke('reveal', { target: 'presets' });
      break;
    case 'openVendor':
      if (Object.values(state.players).some((x) => active(x) && x.mode === 'screen')) {
        modal('屏幕正在播放', '<p>请先停止设备推送，再打开官方程序。</p>');
        break;
      }
      await invoke('show_official');
      $('dialog').close();
      toast('已请求启动官方程序。如未显示窗口，请查看系统托盘。');
      break;
    case 'import': {
      const r = await invoke('pick_media', { panel: p });
      if (r.cancelled) break;
      state.items = r.items;
      state.query = '';
      if (state.panel === p)
        state.filter = r.ids.some((id) => item(id)?.group === '本地导入') ? '本地导入' : '可播放';
      if (state.page === 'library') library();
      toast(
        `${screens[p].name}新增 ${r.added} 项，已跳过 ${r.ids.length - r.added} 个重复文件。${r.errors.length ? '\n' + r.errors.slice(0, 2).join('\n') : ''}`,
        !!r.errors.length,
      );
      break;
    }
    case 'cpuConnection': {
      const enabled=d.enable==='true';
      await invoke('cpu_connection',{enabled});
      toast(enabled?'已接入 CPU 温度，浮窗将随采样刷新':'CPU 温度采集已停止');
      await pulse();
      break;
    }
    case 'reloadPlan':
      await readTasks();
      break;
    case 'enable': {
      const enabled = btn.getAttribute('aria-checked') !== 'true';
      btn.classList.toggle('enabled', enabled);
      btn.setAttribute('aria-checked', String(enabled));
      btn.firstChild.nodeValue = enabled ? '已启用' : '已停用';
      break;
    }
    case 'saveTime': {
      const change = {
        off: $('offTime').value,
        on: $('onTime').value,
        enabled: document.querySelector('[data-act=enable]').getAttribute('aria-checked') === 'true',
      };
      if (!change.off || !change.on || change.off === change.on) {
        toast('请填写不同的开屏和关屏时间', true);
        break;
      }
      const r = await invoke('save_tasks', { change });
      state.plan = r;
      setHeader();
      if (state.page === 'timer') timeView();
      toast('Windows 两项任务已更新并回读确认。');
      break;
    }
    case 'dismiss':
      $('dialog').close();
      break;
  }
}
document.addEventListener('click', (e) => {
  const b = e.target.closest('[data-act]');
  if (!b || b.disabled) return;
  const key = b.dataset.act;
  if (['setting', 'metric', 'metricPreset', 'pane', 'go', 'device', 'filter', 'enable', 'dismiss'].includes(key)) {
    cmd(b).catch(fail);
    return;
  }
  busy(['power', 'allOff', 'allOn'].includes(key) ? 'power' : key, b, () => cmd(b));
});
document.addEventListener('input', (e) => {
  const t = e.target;
  if (t.id === 'search') {
    state.query = t.value;
    results();
  }
  if (t.id === 'onTime' || t.id === 'offTime') drawTime();
  if (t.id === 'opacity' || t.id==='floatScale') {
    P()[t.id] = Number(t.value);
    $(t.id+'Val').textContent = t.value + '%';
    mark(true);
    queueOverlay();
  }
});
document.addEventListener('change', (e) => {
  const t = e.target;
  if(t.matches('[data-new-id]'))refreshSelection();
  if (t.dataset.set && t.id !== 'opacity') {
    const value = Number(t.value);
    if (!Number.isInteger(value) || !t.checkValidity() || value < 0 || !t.value) {
      t.value = P()[t.dataset.set];
      toast('请填写范围内的整数', true);
      return;
    }
    P()[t.dataset.set] = value;
    mark();
    updatePreview();
    showVideoArea();
  }
});
document.addEventListener('visibilitychange', () => {
  if (!document.hidden) {
    pulse();
    refresh().catch(fail);
  }
});
async function start() {
  const data = await invoke('boot');
  Object.assign(state, {
    profiles: data.profiles,
    items: data.items,
    presets: data.presets || {},
    gallery: data.gallery || {},
    components: data.components || [],
    version: data.version,
    other: data.competing,
  });
  state.layouts = new Map(data.layouts || []);
  if(!data.smoke && isPainter(data.profiles.large?.playlist[0],data.profiles.large,'large'))state.panel='large';
  page();
  await pulse();
  const checks = [refresh(), readTasks()];
  await Promise.allSettled(checks);
  if (!device('small') && device('large') && state.page === 'console') {
    state.panel = 'large';
    setupDesk();
  }
  if (data.warnings?.length) toast(data.warnings.join('\n'), true);
  setInterval(pulse, 950);
  setInterval(live, 205);
  if (data.smoke) {
    for (
      let i = 0;
      i < 125 && ((!$('frame')?.naturalWidth && state.items.length) || !state.metrics.at);
      i++
    ) {
      await delay(100);
      if (i % 5 === 0) await pulse();
    }
    let thumbnails = 0,
      dialPreviews = 0;
    const verifyImage = async (src) => {
      const img = new Image();
      img.src = src;
      await img.decode();
      if (!img.naturalWidth) throw new Error('图像未能加载');
    };
    for (const row of state.items) {
      await verifyImage(await invoke('thumbnail', { id: row.id }));
      thumbnails++;
    }
    for (const row of state.gallery?.views || []) {
      await verifyImage(await readDial(row, 'cover'));
      dialPreviews++;
    }
    const screenVideos = {};
    for (const [p, target] of Object.entries(screens)) {
      const videos = state.items.filter((a) => allowed(a, p) && isVideo(a));
      const adapted = videos.filter((a) => edition(a, p) || a.officialKey);
      for (const a of adapted) {
        const media = edition(a, p) || a;
        if (media.width + ' × ' + media.height !== target.size || !media.file.includes(target.model + '_'))
          throw Error('屏幕版与设备不匹配');
        await verifyImage(await invoke('thumbnail', { id: a.id, panel: p }));
      }
      screenVideos[target.model] = { videos: videos.length, adapted: adapted.length, display: target.size };
    }
    const scratch = document.createElement('canvas');
    let binaryPreview = true;
    for (const panel of ['small', 'large']) {
      const packet = await invoke('frame', {panel, previous: 0});
      const seq = drawPacket(scratch, panel, packet);
      const pixel = scratch.getContext('2d').getImageData(0, 0, 1, 1).data;
      binaryPreview &&= seq === 1 && pixel.join(',') === '243,117,19,255';
    }
    const report = {
      ok: binaryPreview && !!$('inspector') && !state.lost && (!state.items.length || !!$('frame')?.naturalWidth),
      binaryPreview,
      screenVideos,
      assets: state.items.length,
      detected: state.devices.map((x) => x.model),
      previewWidth: $('frame')?.naturalWidth || 0,
      ready: !!$('mainnav').childElementCount,
      thumbnails,
      dialPreviews,
      planLive: !!state.plan?.live,
      planSnapshot: !!state.plan?.schedule && !state.plan?.live,
      metrics: !!state.metrics.at,
      cpuTemp: state.metrics.cpuTempExact ?? state.metrics.cpuTemp ?? null,
      cpuSource: state.metrics.cpuTempSource || null,
      errors: state.deviceErrors,
    };
    const painterProfile=state.layouts.get(31);
    if (painterProfile?.painter && item(dial31Id)) {
      state.panel='large';
      state.index.large=0;
      state.profiles.large=structuredClone(painterProfile);
      queue();
      inspector();
      report.painter31=!!document.querySelector('[data-act="plain31"]') && $('playlist').textContent.includes('梵高横屏');
      await verifyImage(await invoke('preview',{panel:'large',profile:painterProfile,id:dial31Id}));
      report.ok=report.ok && report.painter31;
    }
    const offlineReport = { components:0, examples:0, liveFaces:0, panelCounts:{}, viewCount:state.gallery?.views?.length || 0 };
    for(let index=0;index<state.components.length;index++){
      await verifyImage(await invoke('component_image',{index}));
      offlineReport.components++;
    }
    for(let dial=0;dial<exampleRows().length;dial++){
      await verifyImage(await invoke('dial_image',{dial,kind:'monitor'}));
      offlineReport.examples++;
    }
    for(const p of Object.keys(screens)){
      const all=materials(p);
      for (const entry of all.filter(r => r.media?.liveFace)) {
        const {profile} = mediaProposal(entry.id, p);
        if (entry.type!=='表盘' || (p==='small' && profile.metrics.join(',')!=='cpu,cpuTemp'))
          throw Error('实时表盘没有按屏幕适配');
        await verifyImage(await invoke('preview',{panel:p,profile,id:entry.id}));
        offlineReport.liveFaces++;
      }
      offlineReport.panelCounts[p]=Object.fromEntries(['可播放','视频','壁纸','表盘','组件','监控示例'].map(k=>[k,expandedGroup(all,k,p).length]));
    }
    report.collection=offlineReport;
    report.officialPicker=await officialPicker.selfcheck();
    report.ok=report.ok&&report.officialPicker.ok;
    state.page='hardware';
    hardware();
    report.hardwareCharts=document.querySelectorAll('.stat canvas').length;
    report.cpuControl=!!document.querySelector('[data-act="cpuConnection"]');
    report.cpuDisplay=$('val-cpuTemp')?.textContent || '';
    report.ok=report.ok && report.cpuControl && report.hardwareCharts===5 && !!report.cpuDisplay;
    await invoke('ui_ready', { report });
  }
}
start().catch((e) => {
  $('main').innerHTML =
    `<div class="empty"><h2>控制台没有加载完成</h2><p>${esc(e?.message || e)}</p></div>`;
  invoke('ui_ready', { report: { ok: false, error: String(e) } }).catch(() => {});
});
