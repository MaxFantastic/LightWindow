export const MAX_TASKS = 200;
export const MAX_BYTES = 56 * 1024;
export function validDate(value) {
  if (value === '') return true;
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const date = new Date(value + 'T12:00:00Z');
  return Number.isFinite(date.getTime()) && date.toISOString().slice(0, 10) === value;
}
export function normalizeTask(input) {
  const title = typeof input.title === 'string' ? input.title.trim() : '';
  if (!title || Array.from(title).length > 200) throw new Error('待办内容需要 1–200 个字符。');
  if (typeof input.due !== 'string' || !validDate(input.due)) throw new Error('日期格式无效。');
  if (!['normal', 'high'].includes(input.priority)) throw new Error('优先级无效。');
  return { title, due: input.due, priority: input.priority };
}
export function validateState(value) {
  if (value == null) return { version: 1, tasks: [] };
  if (value.version !== 1 || !Array.isArray(value.tasks) || value.tasks.length > MAX_TASKS) throw new Error('待办数据格式无效，原数据未改动。');
  const ids = new Set();
  for (const task of value.tasks) {
    normalizeTask(task);
    if (typeof task.id !== 'string' || !task.id || ids.has(task.id) || typeof task.done !== 'boolean'
      || !Number.isFinite(task.created) || task.created < 0 || task.created > 8640000000000000) throw new Error('待办数据格式无效，原数据未改动。');
    ids.add(task.id);
  }
  if (new TextEncoder().encode(JSON.stringify({ 'tasks.v1': value })).length > MAX_BYTES) throw new Error('清单容量已满，请先整理已有待办。');
  return value;
}
export function filterTasks(tasks, query, mode) {
  const keyword = query.trim().toLocaleLowerCase();
  return tasks.filter(task => (mode === 'all' || task.done === (mode === 'done')) && task.title.toLocaleLowerCase().includes(keyword))
    .sort((a, b) => Number(a.done) - Number(b.done) || Number(b.priority === 'high') - Number(a.priority === 'high') || b.created - a.created);
}
