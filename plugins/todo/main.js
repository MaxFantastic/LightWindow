import { $, browser, status, action, start, element, byteLength } from './panel.js';
import { MAX_TASKS, MAX_BYTES, normalizeTask, validateState, filterTasks } from './model.mjs';

let state;
let editing = null;
let deleting = null;
let composing = false;
function resetForm() {
  editing = null;
  $('#task-form').reset();
  $('#save').textContent = '添加待办';
  $('#cancel-edit').hidden = true;
}
async function store(tasks) {
  const next = validateState({ version: 1, tasks });
  await browser.request('storage.set', { key: 'tasks.v1', value: next });
  state = next;
  render();
}
function render() {
  const rows = filterTasks(state.tasks, $('#search').value, $('#filter').value);
  const today = new Date().toLocaleDateString('sv-SE');
  $('#tasks').replaceChildren(...rows.map(task => {
    const row = element('li', undefined, task.done ? 'done' : '');
    row.dataset.id = task.id;
    const heading = element('div', undefined, 'task-heading');
    const check = element('input');
    check.type = 'checkbox'; check.checked = task.done;
    check.setAttribute('aria-label', `标记「${task.title}」${task.done ? '未完成' : '完成'}`);
    check.onchange = () => { const done = check.checked; action(async () => {
      try { await store(state.tasks.map(t => t.id === task.id ? { ...t, done } : t)); }
      catch (error) { render(); throw error; }
      status('已保存');
    }); };
    heading.append(check, element('span', task.title, 'task-title'));
    const details = [];
    if (task.priority === 'high') details.push('重要');
    if (task.due) details.push(`${task.due}${!task.done && task.due < today ? ' · 已到期' : ''}`);
    const meta = element('p', details.join(' · '), !task.done && task.due && task.due < today ? 'small overdue' : 'small');
    const controls = element('div', undefined, 'actions');
    const edit = element('button', '编辑');
    edit.onclick = () => {
      editing = task.id; $('#title').value = task.title; $('#due').value = task.due; $('#priority').value = task.priority;
      $('#save').textContent = '保存修改'; $('#cancel-edit').hidden = false; $('#title').focus();
    };
    const remove = element('button', '删除', 'danger');
    remove.onclick = () => { deleting = task.id; $('#delete-confirm').hidden = false; $('#cancel-delete').focus(); };
    controls.append(edit, remove); row.append(heading, meta, controls);
    return row;
  }));
  $('#empty').hidden = rows.length > 0;
  $('#count').textContent = `${state.tasks.filter(t => !t.done).length} 项未完成`;
  $('#usage').textContent = `${state.tasks.length} / ${MAX_TASKS} 项 · ${(byteLength(JSON.stringify({ 'tasks.v1': state })) / 1024).toFixed(1)} / ${MAX_BYTES / 1024} KiB`;
}
$('#title').addEventListener('compositionstart', () => { composing = true; });
$('#title').addEventListener('compositionend', () => { composing = false; });
$('#title').onkeydown = event => { if (event.key === 'Enter' && (composing || event.isComposing)) event.preventDefault(); };
$('#task-form').onsubmit = event => {
  event.preventDefault(); if (composing) return;
  const fields = { title: $('#title').value, due: $('#due').value, priority: $('#priority').value };
  const id = editing;
  action(async () => {
    const values = normalizeTask(fields);
    if (id && !state.tasks.some(t => t.id === id)) throw new Error('这条待办已不存在，请重新添加。');
    const tasks = id ? state.tasks.map(t => t.id === id ? { ...t, ...values } : t)
      : [{ id: crypto.randomUUID(), ...values, done: false, created: Date.now() }, ...state.tasks];
    await store(tasks); resetForm(); status(id ? '修改已保存' : '已添加待办');
  });
};
$('#cancel-edit').onclick = resetForm;
$('#search').oninput = render; $('#filter').onchange = render;
$('#cancel-delete').onclick = () => { deleting = null; $('#delete-confirm').hidden = true; };
$('#confirm-delete').onclick = () => action(async () => {
  const id = deleting;
  await store(state.tasks.filter(t => t.id !== id));
  if (editing === id) resetForm();
  deleting = null; $('#delete-confirm').hidden = true; status('已删除待办');
});
await start(async () => { state = validateState(await browser.request('storage.get', { key: 'tasks.v1' })); render(); status('清单已就绪'); });
