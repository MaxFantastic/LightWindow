import { browser } from './sdk.js';

const $ = selector => document.querySelector(selector);
const status = $('#status');
const dateFormat = new Intl.DateTimeFormat('zh-CN', { dateStyle: 'short', timeStyle: 'short' });
const bytes = value => new TextEncoder().encode(value).length;
let edited = null;
let lastSaved = '';
let revision = 0;
let offset = 0;
let total = 0;
let listRequest = 0;
let searchTimer;
let composing = false;
let ready = false;
const pending = new Set();
let work = Promise.resolve();

function message(text, error = false) {
  status.textContent = text;
  status.dataset.error = String(error);
}
function showError(error) { message(error.message || '操作失败，请重试。', true); }
function queue(operation) { work = work.then(operation).catch(showError); }
function content() { return { id: edited.id, title: $('#title').value, text: $('#text').value }; }
function fingerprint(note) { return JSON.stringify([note.title, note.text]); }

async function saveCurrent() {
  if (!edited) return;
  const snapshot = content();
  const turn = ++revision;
  $('#length').textContent = `${(bytes(snapshot.text) / 1024).toFixed(1)} / 24 KiB`;
  if (bytes(snapshot.text) > 24 * 1024) throw new Error('正文超过 24 KiB。请缩短或拆分笔记，当前修改尚未保存。');
  message('正在保存…');
  const promise = browser.request('storage.documents.put', snapshot).then(saved => {
    if (edited?.id === saved.id && turn === revision) {
      edited = saved;
      lastSaved = fingerprint(snapshot);
      $('#edited-at').textContent = `更新于 ${dateFormat.format(saved.updated)}`;
      message('已保存');
    }
  });
  pending.add(promise);
  try { await promise; } finally { pending.delete(promise); }
}
async function flush() {
  if (edited && fingerprint(content()) !== lastSaved) await saveCurrent();
  await Promise.all([...pending]);
}
async function usage() {
  const info = await browser.request('storage.documents.info');
  $('#usage').textContent = `${info.count} / ${info.maxCount} 篇 · ${(info.usedBytes / 1024 / 1024).toFixed(2)} / 8 MiB`;
}
async function refresh() {
  const turn = ++listRequest;
  const result = await browser.request('storage.documents.list', { query: $('#search').value.trim(), offset });
  if (turn !== listRequest) return;
  total = result.total;
  if (offset && offset >= total) { offset = Math.max(0, Math.ceil(total / 20) * 20 - 20); return refresh(); }
  $('#notes').replaceChildren(...result.items.map(note => {
    const row = document.createElement('li');
    const open = document.createElement('button');
    open.className = 'note-card';
    open.dataset.noteId = note.id;
    const title = document.createElement('strong');
    title.textContent = note.title.trim() || '未命名笔记';
    const preview = document.createElement('p');
    preview.textContent = note.text || '暂无正文';
    const time = document.createElement('time');
    time.textContent = dateFormat.format(note.updated);
    open.append(title, preview, time);
    open.onclick = () => queue(async () => {
      await flush();
      const full = await browser.request('storage.documents.get', { id: note.id });
      if (full) openEditor(full);
    });
    row.append(open);
    return row;
  }));
  $('#empty').hidden = total > 0;
  $('#empty').textContent = $('#search').value.trim() ? '没有找到匹配的笔记。试试标题或正文中的其他词。' : '还没有笔记。点击「新建笔记」开始记录。';
  $('#page').textContent = total ? `${offset + 1}–${Math.min(offset + 20, total)} / ${total} 篇` : '0 篇';
  $('#previous').disabled = offset === 0;
  $('#next').disabled = offset + 20 >= total;
  await usage();
}
function openEditor(note) {
  edited = note;
  revision++;
  lastSaved = fingerprint(note);
  $('#title').value = note.title;
  $('#text').value = note.text;
  $('#length').textContent = `${(bytes(note.text) / 1024).toFixed(1)} / 24 KiB`;
  $('#edited-at').textContent = `更新于 ${dateFormat.format(note.updated)}`;
  $('#library').hidden = true;
  $('#editor').hidden = false;
  $('#delete-confirm').hidden = true;
  message('已保存');
  $('#title').focus();
}
async function returnToList() {
  await flush();
  edited = null;
  revision++;
  $('#editor').hidden = true;
  $('#library').hidden = false;
  await refresh();
}

// Commit each legacy item before removing the old key. ifAbsent makes retries
// preserve edits if the app was interrupted midway through migration.
async function migrate() {
  const legacy = await browser.request('storage.get', { key: 'notes' });
  if (legacy == null) return;
  if (!Array.isArray(legacy) || legacy.some(n => typeof n?.id !== 'string' || typeof n?.text !== 'string' || !Number.isFinite(n?.created))) {
    throw new Error('旧笔记格式异常，原始数据已保留。请备份资料后检查。');
  }
  for (let i = 0; i < legacy.length; i++) {
    const note = legacy[i];
    await browser.request('storage.documents.put', { id: note.id,
      title: Array.from(note.text.split('\n')[0].replace(/\p{Cc}/gu, '')).slice(0, 80).join(''),
      text: note.text, created: note.created, ifAbsent: true });
    if (i % 12 === 11) await new Promise(resolve => setTimeout(resolve, 250));
  }
  await browser.request('storage.remove', { key: 'notes' });
  message(`已迁移 ${legacy.length} 篇旧笔记`);
}
async function collect(command) {
  if (command?.id !== 'save-selection') return;
  const text = command.selection;
  await browser.request('storage.documents.put', { id: crypto.randomUUID(),
    title: Array.from(text.split('\n')[0].replace(/\p{Cc}/gu, '')).slice(0, 80).join(''), text });
  if (!edited) { offset = 0; await refresh(); }
  message(edited && fingerprint(content()) !== lastSaved ? '选区已保存，当前笔记仍有未保存的修改' : '已保存选区');
}
async function takeCommand() {
  try {
    const command = await browser.takeCommand();
    if (command) queue(() => collect(command));
  } catch (error) { showError(error); }
}
$('#new').onclick = () => queue(async () => {
  await flush();
  const note = await browser.request('storage.documents.put', { id: crypto.randomUUID(), title: '', text: '' });
  openEditor(note);
  await usage();
});
for (const field of [$('#title'), $('#text')]) {
  // Submit while alive. Accepted writes commit on the existing DB queue even
  // when the panel is closed. Never replace editor values on acknowledgement.
  field.addEventListener('input', () => { if (ready) void saveCurrent().catch(showError); });
}
$('#save').onclick = () => queue(async () => { await saveCurrent(); await usage(); });
$('#back').onclick = () => queue(returnToList);
$('#close').onclick = () => queue(async () => { await flush(); await browser.request('ui.closeLibrary'); });
$('#previous').onclick = () => queue(async () => { offset = Math.max(0, offset - 20); await refresh(); });
$('#next').onclick = () => queue(async () => { offset += 20; await refresh(); });
function search() {
  clearTimeout(searchTimer);
  if (!composing) searchTimer = setTimeout(() => queue(async () => { offset = 0; await refresh(); }), 150);
}
$('#search').oninput = search;
$('#search').oncompositionstart = () => { composing = true; clearTimeout(searchTimer); };
$('#search').oncompositionend = () => { composing = false; search(); };
$('#delete').onclick = () => { $('#delete-confirm').hidden = false; $('#cancel-delete').focus(); };
$('#cancel-delete').onclick = () => { $('#delete-confirm').hidden = true; };
$('#confirm-delete').onclick = () => queue(async () => {
  await flush();
  await browser.request('storage.documents.remove', { id: edited.id });
  edited = null;
  await returnToList();
  message('已删除笔记');
});
for (const button of document.querySelectorAll('[data-export]')) button.onclick = () => queue(async () => {
  $('#export-menu').open = false;
  if (!ready) throw new Error('请等待笔记读取完成。');
  await flush();
  if (button.dataset.scope === 'one' && !edited) throw new Error('请先打开一篇笔记。');
  const info = await browser.request('storage.documents.info');
  if (!info.count) throw new Error('目前没有笔记可导出。');
  const params = { format: button.dataset.export };
  if (button.dataset.scope === 'one') params.id = edited.id;
  message('请选择导出位置…');
  const result = await browser.request('storage.documents.export', params);
  message(result ? `已导出 ${result.count} 篇笔记` : '已取消导出');
});
document.addEventListener('keydown', event => {
  if (event.ctrlKey && event.key.toLowerCase() === 's') {
    event.preventDefault();
    if (edited && !event.isComposing) queue(saveCurrent);
  }
});

queue(async () => {
  await browser.subscribe(state => {
    document.documentElement.dataset.theme = state.theme;
    document.documentElement.dataset.reducedMotion = String(state.reducedMotion);
    $('.badge').textContent = state.privateWindow ? '无痕窗口 · 关闭后清除' : '仅保存在本机';
    $('.storage-footer p').textContent = state.privateWindow
      ? '无痕笔记会在关闭窗口后清除。需要保留的内容请先导出。'
      : '网页选区每次都需确认；搜索与编辑不读取网页。';
  });
  browser.on('commands.available', takeCommand);
  await browser.request('ui.ready');
  await takeCommand();
  let migrationError;
  try { await migrate(); } catch (error) { migrationError = error; }
  await refresh();
  ready = true;
  $('main').setAttribute('aria-busy', 'false');
  $('#new').disabled = false;
  $('#search').disabled = false;
  if (migrationError) showError(migrationError); else message('笔记已就绪');
});

