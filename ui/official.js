'use strict';
// No network when opened. The two baskets are independent even when a user
// selects the same item twice. Only the explicit buttons can start a transfer.
const officialPicker = (() => {
  const groups = { video: '视频', face: '实时表盘', sample: '表盘样图' };
  const panels = ['large', 'small'];
  const help = {
    video: '视频保留完整画面，按目标尺寸生成 12 帧/秒的无声 MP4。',
    face: '官方底图配合 Studio 实时监控。小屏仅显示 CPU 占用和温度。',
    sample: '官方静态示例，图中读数不会更新。独立动态皮肤可从本机客户端导入。',
  };
  let current = null;
  const box = () => $('sourcePicker');
  const control = (action) => invoke('official_control', { action });
  const button = (action, text, icon = '', attrs = '') =>
    `<button type="button" data-pick="${action}" ${attrs}>${icon ? I(icon) : ''}${esc(text)}</button>`;
  const count = (s) => panels.reduce((n, p) => n + s.checked[p].size, 0);
  const missing = (s) => s.catalog[s.panel].items.filter((x) => x.kind === s.kind && !x.installed);
  const rows = (s) => {
    const term = s.query.trim().toLowerCase();
    return s.catalog[s.panel].items.filter(
      (x) =>
        x.kind === s.kind &&
        (!s.onlyNew || !x.installed) &&
        (!term ||
          [x.title, x.key, x.detail, x.number, x.number === 31 ? '梵高 画室' : '']
            .join(' ')
            .toLowerCase()
            .includes(term)),
    );
  };
  function info(s, message, bad = false) {
    if (s !== current) return;
    const e = $('pickInfo');
    e.textContent = message;
    e.classList.toggle('pickError', bad);
    e.title = message;
  }
  function syncSelection(s) {
    const n = count(s),
      target = s.checked[s.panel];
    $('pickSummary').textContent = panels
      .map((p) => screens[p].name + ' ' + s.checked[p].size + ' 项')
      .join('　·　');
    $('pickDownload').disabled = !n || s.running;
    $('pickDownload').innerHTML = I('download') + (n ? '下载已选（' + n + '）' : '下载已选');
    $('pickClear').disabled = !n || s.running;
    for (const p of panels) $('count-' + p).textContent = s.checked[p].size || '';
    const available = rows(s).filter((r) => !r.installed);
    const all = !!available.length && available.every((r) => target.has(r.key));
    $('pickAll').textContent = all ? '取消本页全选' : '全选当前结果';
    $('pickAll').disabled = !available.length || s.running;
    $('pickViewLocal').hidden = !s.catalog[s.panel].items.some((r) => r.kind === s.kind && r.installed);
  }
  function tiles(s) {
    const list = rows(s);
    const grid = $('pickGrid');
    grid.innerHTML =
      list
        .map((row) => {
          const checked = s.checked[s.panel].has(row.key);
          const img = s.images[row.key];
          const glyph = row.kind === 'video' ? 'play' : row.kind === 'face' ? 'dial' : 'eye';
          const figure = img ? `<img src="${esc(img)}" alt="" loading="lazy" />` : I(glyph);
          return `<label class="pickTile ${row.installed ? 'downloaded' : ''}" title="${esc(row.title + ' · ' + row.detail)}">
        <span class="pickVisual ${row.kind}">${figure}</span>
        <span class="pickTitle"><strong>${row.number ? '<span>' + String(row.number).padStart(2, '0') + '</span> ' : ''}${esc(row.title)}</strong>
        <small>${esc(row.detail)}</small></span>
        ${
          row.installed
            ? '<span class="pickDone">' + I('check') + '已下载</span>'
            : `<input type="checkbox" data-key="${esc(row.key)}" aria-label="${esc(screens[s.panel].name + ' ' + row.title)}" ${checked ? 'checked' : ''}>`
        }
      </label>`;
        })
        .join('') ||
      `<div class="pickEmpty">${I(s.query ? 'search' : 'check')}${s.query ? '未找到匹配的素材' : '本屏这个分类已全部下载'}${button('reset', '显示全部')}</div>`;
    grid.scrollTop = 0;
    syncSelection(s);
  }
  function draw(s) {
    const dialog = box();
    dialog.dataset.size = s.panel;
    dialog.dataset.category = s.kind;
    dialog.classList.toggle('withImages', !!Object.keys(s.images).length);
    for (const p of panels) $('target-' + p).setAttribute('aria-pressed', String(p === s.panel));
    $('pickTypes').innerHTML = Object.keys(groups)
      .map((key) => {
        const total = s.catalog[s.panel].items.filter(
          (r) => r.kind === key && (!s.onlyNew || !r.installed),
        ).length;
        return button(
          'type',
          groups[key] + '  ' + total,
          '',
          `data-kind="${key}" aria-pressed="${s.kind === key}"`,
        );
      })
      .join('');
    $('pickTip').textContent = help[s.kind];
    $('pickQuery').value = s.query;
    $('pickNew').checked = s.onlyNew;
    $('pickPreview').hidden = !!Object.keys(s.images).length;
    $('pickNet').textContent = s.cached
      ? '本次素材已校验，可继续选择。关闭后释放临时数据。'
      : '目录离线可查。点预览或下载才会联网读取共享素材区，约 ' +
        formatSize(s.catalog[s.panel].transferBytes) +
        '。仅保存勾选项。';
    tiles(s);
  }
  function dismiss(s) {
    if (s !== current || s.running) return;
    current = null;
    box().close();
    box().replaceChildren();
    control('close').catch(() => {});
    if (s.changed && state.page === 'library') library();
  }
  function setBusy(s, running) {
    s.running = running;
    $('pickOptions').disabled = running;
    $('pickGrid').inert = running;
    $('pickProgress').hidden = !running;
    $('pickCancel').hidden = !running;
    $('pickCancel').disabled = false;
    $('pickCancel').textContent = '取消任务';
    $('pickClose').disabled = running;
    $('pickReturn').disabled = running;
    $('pickViewLocal').disabled = running;
    $('pickPreview').disabled = running;
    syncSelection(s);
  }
  function stop(s) {
    if (!s.running || s.stopping) return;
    s.stopping = true;
    $('pickCancel').disabled = true;
    $('pickCancel').textContent = '正在取消';
    info(s, '正在停止，已完成的项目会保留。');
    control('cancel').catch(() => {});
  }
  async function run(s, preview) {
    if (s.running || (!preview && !count(s))) return;
    const order = [s.panel, ...panels.filter((p) => p !== s.panel)];
    s.stopping = false;
    setBusy(s, true);
    info(s, s.cached ? '正在准备素材…' : '正在连接官方素材源…');
    const progress = $('pickProgress');
    progress.removeAttribute('value');
    let polling = false,
      done = 0,
      active = '',
      errors = [];
    const timer = setInterval(async () => {
      if (polling || s.stopping) return;
      polling = true;
      try {
        const tick = await control('status');
        if (s !== current || !s.running || s.stopping || !tick?.label) return;
        if (tick.total > 0) progress.value = tick.done / tick.total;
        else progress.removeAttribute('value');
        info(
          s,
          active +
            tick.label +
            (tick.total > 0 ? ' · ' + Math.floor((tick.done * 100) / tick.total) + '%' : '…'),
        );
      } catch {
      } finally {
        polling = false;
      }
    }, 320);
    try {
      if (preview) {
        const r = await invoke('official_collect', { action: 'previews', panel: s.panel, ids: [] });
        if (current !== s) return;
        s.images = r.images;
        s.cached = true;
        info(s, '已载入官方预览图。勾选后点击下载，播放内容保持不变。');
      } else {
        for (const panel of order) {
          if (s.stopping || current !== s) break;
          const ids = [...s.checked[panel]];
          if (!ids.length) continue;
          active = screens[panel].name + ' · ';
          const r = await invoke('official_collect', { action: 'download', panel, ids });
          if (current !== s) return;
          s.catalog[panel] = r.listing;
          s.cached = r.listing.cached;
          state.items = r.items;
          state.gallery = r.gallery || {};
          s.changed = true;
          thumbCache.clear();
          dialState.cache.clear();
          for (const key of [...r.added, ...r.skipped]) s.checked[panel].delete(key);
          for (const err of r.failures) errors.push(err.title + ' · ' + err.error);
          done += r.added.length;
          if (r.cancelled) {
            s.stopping = true;
            break;
          }
        }
        const summary = s.stopping
          ? '已取消，保留 ' + done + ' 项。'
          : '已加入素材中心 ' + done + ' 项。当前播放不变。';
        info(s, summary + (errors.length ? ' ' + errors.join(' / ') : ''), !!errors.length);
      }
    } catch (e) {
      info(s, (done ? '已完成 ' + done + ' 项。' : '') + String(e?.message || e), !s.stopping);
    } finally {
      clearInterval(timer);
      if (s === current) {
        setBusy(s, false);
        draw(s);
      }
    }
  }
  function click(s, b) {
    if (current !== s || b.disabled) return;
    const cmd = b.dataset.pick;
    if (cmd === 'stop') {
      stop(s);
      return;
    }
    if (s.running) return;
    switch (cmd) {
      case 'target':
        s.panel = b.dataset.screen;
        s.query = '';
        draw(s);
        break;
      case 'type':
        s.kind = b.dataset.kind;
        s.query = '';
        draw(s);
        break;
      case 'reset':
        s.query = '';
        s.onlyNew = false;
        draw(s);
        break;
      case 'all': {
        const group = rows(s).filter((r) => !r.installed);
        const selected = s.checked[s.panel];
        const clear = group.every((r) => selected.has(r.key));
        for (const r of group) {
          if (clear) selected.delete(r.key);
          else selected.add(r.key);
        }
        tiles(s);
        break;
      }
      case 'clear':
        for (const p of panels) s.checked[p].clear();
        tiles(s);
        break;
      case 'preview':
        return run(s, true);
      case 'download':
        return run(s, false);
      case 'local':
        state.panel = s.panel;
        state.filter = s.kind === 'video' ? '视频' : '表盘';
        state.query = '';
        dialState.scope = s.kind === 'face' ? 'ready' : 'all';
        s.changed = false;
        dismiss(s);
        go('library');
        break;
      case 'close':
        dismiss(s);
        break;
    }
  }
  async function open(panel) {
    if (current) return;
    const pairs = await Promise.all(
      panels.map(async (p) => [p, await invoke('official_catalog', { panel: p })]),
    );
    if (current) return;
    const s = {
      catalog: Object.fromEntries(pairs),
      panel,
      kind: 'video',
      checked: { large: new Set(), small: new Set() },
      images: {},
      query: '',
      onlyNew: false,
      running: false,
      stopping: false,
      changed: false,
      cached: false,
    };
    current = s;
    const dialog = box();
    dialog.innerHTML = `<div class="pickHead"><div><h2 id="sourceHeading">官方素材</h2>
      <p id="pickNet"></p></div>${button('close', '', 'remove', 'class="icon" id="pickClose" aria-label="关闭"')}</div>
      <fieldset id="pickOptions">
        <div class="pickTargets">
        ${panels
          .map(
            (p) => `<button type="button" data-pick="target" id="target-${p}" data-screen="${p}">
          ${I(p)}<b>${screens[p].name}</b><span>${screens[p].size}</span><small>${screens[p].model}</small><strong id="count-${p}"></strong></button>`,
          )
          .join('')}</div>
        <div class="pickFilter"><div id="pickTypes"></div>
        <label class="pickSearch">${I('search')}<input id="pickQuery" type="search" placeholder="名称或表盘号" aria-label="搜索当前分类"></label>
        <label class="pickToggle"><input type="checkbox" id="pickNew">仅未下载</label></div>
        <div class="pickHint"><span id="pickTip"></span>${button('all', '全选当前结果', '', 'class="link" id="pickAll"')}</div>
      </fieldset>
      <div id="pickGrid"></div>
      <progress max="1" id="pickProgress" hidden aria-label="下载进度"></progress>
      <div id="pickInfo" role="status" aria-live="polite"></div>
      <div class="pickFoot">
       <strong id="pickSummary"></strong>${button('clear', '清空', '', 'class="link" id="pickClear"')}
       <div class="pickSpace"></div>
       ${button('stop', '取消任务', '', 'id="pickCancel" hidden')}
       ${button('local', '查看本屏', 'library', 'id="pickViewLocal" hidden')}
       ${button('close', '返回', '', 'id="pickReturn"')}
       ${button('preview', '联网预览', 'eye', 'id="pickPreview"')}
       ${button('download', '下载已选', 'download', 'class="primary" id="pickDownload" disabled')}
      </div>`;
    dialog.onclick = (e) => {
      const b = e.target.closest('[data-pick]');
      if (b) Promise.resolve(click(s, b)).catch((e) => info(s, String(e), true));
    };
    dialog.oncancel = (e) => {
      e.preventDefault();
      if (s.running) stop(s);
      else dismiss(s);
    };
    dialog.onchange = (e) => {
      if (s.running) return;
      const t = e.target;
      if (t.id === 'pickNew') {
        s.onlyNew = t.checked;
        draw(s);
      } else if (t.dataset.key) {
        const basket = s.checked[s.panel];
        if (t.checked) basket.add(t.dataset.key);
        else basket.delete(t.dataset.key);
        syncSelection(s);
      }
    };
    $('pickQuery').oninput = (e) => {
      s.query = e.target.value;
      tiles(s);
    };
    draw(s);
    dialog.showModal();
    $('target-' + s.panel).focus();
  }
  async function selfcheck() {
    await open('large');
    const s = current,
      buttons = box().querySelectorAll('[data-pick="type"]');
    const start = !!$('pickDownload').disabled && count(s) === 0;
    const choose = (q) => box().querySelector(q)?.click();
    const target = (p) => choose('[data-screen="' + p + '"]');
    const first = () => choose('#pickGrid input:not(:disabled)');
    const videoCount = rows(s).length;
    const choices = missing(s).length;
    first();
    const chosen = s.checked.large.size;
    target('small');
    const independent = s.panel === 'small' && !s.checked.small.size;
    choose('[data-kind="face"]');
    const faces = rows(s).length;
    choose('[data-kind="sample"]');
    const samples = rows(s).length;
    $('pickQuery').value = '31';
    $('pickQuery').dispatchEvent(new Event('input', { bubbles: true }));
    const filtered = rows(s).length === 1;
    target('large');
    const retained = s.checked.large.size === chosen;
    choose('[data-pick="clear"]');
    const empty = count(s) === 0 && $('pickDownload').disabled;
    const fits = box().scrollWidth <= box().clientWidth + 1 && box().scrollHeight <= box().clientHeight + 1;
    dismiss(s);
    return {
      ok:
        start &&
        buttons.length === 3 &&
        chosen === (choices ? 1 : 0) &&
        independent &&
        retained &&
        empty &&
        filtered &&
        fits &&
        videoCount === 6 &&
        faces === 10 &&
        samples === 32,
      videoCount,
      faces,
      samples,
      independent,
      retained,
      filtered,
      fits,
      empty,
    };
  }
  window.addEventListener('studio-parked', () => {
    if (current) {
      current = null;
      box().close();
      box().replaceChildren();
    }
  });
  return { open, selfcheck };
})();
