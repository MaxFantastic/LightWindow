import { $, browser, status, action, start, element } from './panel.js';
import { webUrl, capture, parseSession, restorePlan } from './model.mjs';

let live = { tabs: [], active: null };
let offset = 0;
let composing = false;
let searchTimer;
let deleting = null;
let stop = false;
let restoring = false;
const date = new Intl.DateTimeFormat('zh-CN', { dateStyle: 'short', timeStyle: 'short' });

async function refresh() {
  const result = await browser.request('storage.documents.list', { query: $('#search').value.trim(), offset });
  if (offset && offset >= result.total) { offset = Math.max(0, Math.ceil(result.total / 20) * 20 - 20); return refresh(); }
  $('#sessions').replaceChildren(...result.items.map(note => {
    const row = element('li'); row.dataset.id = note.id;
    const title = element('h3', note.title || '未命名会话');
    const time = element('p', date.format(note.updated), 'small');
    const buttons = element('div', undefined, 'actions');
    const restore = element('button', '打开这组网页', 'primary');
    restore.disabled = restoring;
    restore.onclick = () => action(() => restoreSession(note.id));
    const details = element('button', '查看网址');
    details.onclick = () => action(async () => {
      const full = await browser.request('storage.documents.get', { id: note.id });
      if (!full) throw new Error('会话已不存在。');
      const saved = parseSession(full.text);
      row.querySelector('.session-details')?.remove();
      const preview = element('div', undefined, 'session-details');
      for (const tab of saved.tabs) {
        const link = element('button', tab.title || tab.url, 'quiet');
        link.title = tab.url;
        link.onclick = () => action(async () => {
          const opened = await browser.request('tabs.list');
          const match = opened.find(item => webUrl(item.url) === webUrl(tab.url));
          if (match) await browser.request('tabs.activate', { id: match.id });
          else {
            if (opened.length >= 100) throw new Error('标签已达上限。');
            await browser.request('tabs.create', { url: tab.url });
          }
        });
        preview.append(link, element('p', tab.url, 'small'));
      }
      row.append(preview);
    });
    const remove = element('button', '删除', 'danger');
    remove.onclick = () => { deleting = note.id; $('#delete-confirm').hidden = false; $('#cancel-delete').focus(); };
    buttons.append(restore, details, remove); row.append(title, time, buttons); return row;
  }));
  $('#empty').hidden = result.total > 0;
  $('#previous').disabled = offset === 0;
  $('#next').disabled = offset + 20 >= result.total;
  $('#page').textContent = result.total ? `${offset + 1}–${Math.min(offset + 20, result.total)} / ${result.total} 组` : '0 组';
  const info = await browser.request('storage.documents.info');
  $('#usage').textContent = `${info.count} / ${info.maxCount} 组 · ${(info.usedBytes / 1024 / 1024).toFixed(2)} / 8 MiB`;
}
async function restoreSession(id) {
  const note = await browser.request('storage.documents.get', { id });
  if (!note) throw new Error('会话已不存在。');
  const saved = parseSession(note.text);
  const opened = await browser.request('tabs.list');
  const plan = restorePlan(saved, opened, $('#skip-open').checked);
  if (!plan.length) { status('这组网页已经全部打开。'); return; }
  stop = false; restoring = true; $('#restore-controls').hidden = false;
  for (const button of document.querySelectorAll('#sessions button')) button.disabled = true;
  let restored = 0;
  try {
    for (const tab of plan) {
      if (stop) break;
      const before = await browser.request('tabs.list');
      if (before.length >= 100) throw new Error('标签已达上限，已停止继续打开。');
      await browser.request('tabs.create', { url: tab.url });
      const after = await browser.request('tabs.list');
      if (after.length <= before.length) throw new Error('未能新建标签，已停止继续打开。');
      restored++;
      status(`已打开 ${restored} / ${plan.length} 个网页`);
      await new Promise(resolve => setTimeout(resolve, 100));
    }
    status(stop ? `已停止，打开了 ${restored} 个网页` : `已打开 ${restored} 个网页，原有标签已保留`);
  } finally { restoring = false; $('#restore-controls').hidden = true; await refresh(); }
}
$('#stop-restore').onclick = () => { stop = true; };
$('#name').addEventListener('compositionstart', () => { composing = true; });
$('#name').addEventListener('compositionend', () => { composing = false; });
$('#name').onkeydown = event => { if (event.key === 'Enter' && (event.isComposing || composing)) event.preventDefault(); };
$('#save-form').onsubmit = event => {
  event.preventDefault(); if (composing) return;
  const name = $('#name').value.trim();
  action(async () => {
    if (!name || Array.from(name).length > 128 || /\p{Cc}/u.test(name)) throw new Error('请输入有效的会话名。');
    const tabs = await browser.request('tabs.list');
    const snapshot = capture(tabs, live.active);
    await browser.request('storage.documents.put', { id: crypto.randomUUID(), title: name, text: snapshot.text });
    $('#name').value = ''; offset = 0; await refresh();
    status(`已保存 ${snapshot.value.tabs.length} 个网页${snapshot.skipped ? `，跳过 ${snapshot.skipped} 个空白或不支持的标签` : ''}`);
  });
};
function search() { clearTimeout(searchTimer); if (!composing) searchTimer = setTimeout(() => action(async () => { offset = 0; await refresh(); }), 180); }
$('#search').oninput = search;
$('#search').addEventListener('compositionstart', () => { composing = true; clearTimeout(searchTimer); });
$('#search').addEventListener('compositionend', () => { composing = false; search(); });
$('#previous').onclick = () => action(async () => { offset = Math.max(0, offset - 20); await refresh(); });
$('#next').onclick = () => action(async () => { offset += 20; await refresh(); });
$('#cancel-delete').onclick = () => { deleting = null; $('#delete-confirm').hidden = true; };
$('#confirm-delete').onclick = () => action(async () => {
  await browser.request('storage.documents.remove', { id: deleting });
  deleting = null; $('#delete-confirm').hidden = true; await refresh(); status('已删除保存的会话，当前网页未关闭');
});
await start(async () => {
  await browser.subscribe(state => { live = state; $('#open-count').textContent = `${state.tabs?.length ?? 0} 个已开标签`; });
  await refresh(); status('会话管家已就绪');
});
