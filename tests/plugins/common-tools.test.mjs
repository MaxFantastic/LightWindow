import test from 'node:test';
import assert from 'node:assert/strict';
import { validDate, validateState, filterTasks, normalizeTask } from '../../plugins/todo/model.mjs';
import { capture, parseSession, restorePlan, webUrl } from '../../plugins/tab-sessions/model.mjs';
import { statistics, transform, MAX_INPUT_BYTES } from '../../plugins/text-tools/model.mjs';

test('待办严格校验日期、版本与重复 ID，保留存储错误', () => {
  assert.equal(validDate('2028-02-29'), true); assert.equal(validDate('2026-02-29'), false);
  assert.equal(validDate('2026-13-01'), false); assert.equal(validDate(''), true);
  const task = { id: 'a', title: '中文待办', due: '2026-12-03', priority: 'high', done: false, created: 1 };
  assert.equal(validateState({ version: 1, tasks: [task] }).tasks.length, 1);
  assert.throws(() => validateState({ version: 2, tasks: [] }));
  assert.throws(() => validateState({ version: 1, tasks: [task, task] }));
  assert.throws(() => normalizeTask({ title: ' ', due: '', priority: 'normal' }));
});
test('待办按状态和 Unicode 标题搜索，原数组不被排序改写', () => {
  const a = { id: 'a', title: '资料 Alpha', done: false, priority: 'normal', created: 1 };
  const b = { id: 'b', title: '资料 Beta', done: true, priority: 'high', created: 2 };
  const tasks = [b, a];
  assert.deepEqual(filterTasks(tasks, 'ALPHA', 'open'), [a]);
  assert.deepEqual(filterTasks(tasks, '资料', 'done'), [b]);
  assert.deepEqual(tasks, [b, a]);
});
test('待办容量超限时不修改传入状态', () => {
  const tasks = Array.from({ length: 200 }, (_, i) => ({ id: String(i), title: '中'.repeat(200), due: '', priority: 'normal', done: false, created: i }));
  const before = JSON.stringify(tasks);
  assert.throws(() => validateState({ version: 1, tasks }), /容量/);
  assert.equal(JSON.stringify(tasks), before);
});
test('会话只保存合法网页，不捕获空白页、脚本和含账号信息的网址', () => {
  const saved = capture([{ id: 1, url: 'https://example.com', title: '中文' }, { id: 2, url: 'about:blank' }, { id: 3, url: 'javascript:alert(1)' }, { id: 4, url: 'https://user:secret@example.com/' }], 1);
  assert.equal(saved.skipped, 3); assert.equal(saved.value.tabs[0].url, 'https://example.com/');
  assert.deepEqual(parseSession(saved.text), saved.value);
  assert.equal(webUrl('file:///C:/test'), null);
  assert.throws(() => parseSession('{bad'));
  assert.throws(() => parseSession('{"version":1,"tabs":[{"url":"javascript:1","title":"bad"}]}'));
});
test('会话去重、容量预检并保留查询参数与锚点', () => {
  const saved = capture([{ id: 1, url: 'https://example.com/?q=中文#one', title: 'A' }, { id: 2, url: 'https://example.com/?q=中文#one', title: 'B' }, { id: 3, url: 'https://other.test/' }], 1).value;
  assert.equal(restorePlan(saved, [], true).length, 2);
  assert.equal(restorePlan(saved, [{ url: saved.tabs[0].url }], true).length, 1);
  assert.equal(restorePlan(saved, [], false).length, 3);
  assert.throws(() => restorePlan(saved, Array(100).fill({ url: 'about:blank' }), false), /上限/);
});
test('文本统计按 Unicode 字符计数并支持 CRLF', () => {
  const info = statistics('中文 😀\r\nHello world');
  assert.equal(info.han, 2); assert.equal(info.words, 2); assert.equal(info.lines, 2);
  assert.equal(statistics('').lines, 0); assert.equal(statistics('😀').characters, 1);
});
test('JSON、逐行去重与空白处理保持纯文本', () => {
  assert.equal(transform('json-pretty', '{"中文":1}'), '{\n  "中文": 1\n}');
  assert.equal(transform('json-minify', '{ "__proto__": { "x": 1 } }'), '{"__proto__":{"x":1}}');
  assert.equal(transform('unique-lines', 'A\r\nA\r\na'), 'A\na');
  assert.equal(transform('remove-empty', 'a\n \nb'), 'a\nb');
  assert.equal(transform('trim-lines', ' a  \n b  '), 'a\n b');
  assert.throws(() => transform('json-pretty', '{broken'), /原输入/);
  assert.throws(() => transform('json-pretty', '{"id":9007199254740993}'), /安全精度/);
  assert.throws(() => transform('json-minify', '1e400'), /安全精度/);
  assert.equal(transform('unique-lines', '<script>1</script>'), '<script>1</script>');
});
test('UTF-8 Base64 与 URL 编解码往返，拒绝无效输入和过大文本', () => {
  const text = '中文 😀 & + =';
  assert.equal(transform('base64-decode', transform('base64-encode', text)), text);
  assert.equal(transform('url-decode', transform('url-encode', text)), text);
  assert.throws(() => transform('url-decode', '%bad'), /无效/);
  assert.throws(() => transform('base64-decode', '//8='), /UTF-8/);
  assert.throws(() => transform('unique-lines', 'x'.repeat(MAX_INPUT_BYTES + 1)), /128 KiB/);
});
