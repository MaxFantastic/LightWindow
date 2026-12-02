import { browser } from './sdk.js';

export { browser };
export const $ = selector => document.querySelector(selector);
export const byteLength = value => new TextEncoder().encode(value).length;
let work = Promise.resolve();

export function status(text, failed = false) {
  $('#status').textContent = text;
  $('#status').dataset.error = String(failed);
}
export function action(operation) {
  work = work.then(operation).catch(error => status(error.message || '操作失败，请重试。', true));
  return work;
}
export async function start(initialize) {
  $('#close').onclick = () => action(() => browser.request('ui.closeLibrary'));
  try {
    await browser.subscribe(state => {
      document.documentElement.dataset.theme = state.theme;
      document.documentElement.dataset.reducedMotion = String(state.reducedMotion);
      document.documentElement.dataset.private = String(state.privateWindow);
      $('#privacy').textContent = state.privateWindow ? '无痕资料 · 关闭窗口后清除' : '本机工具 · 按需运行';
    });
    await browser.request('ui.ready');
    await initialize();
    document.querySelector('main').setAttribute('aria-busy', 'false');
    document.querySelector('fieldset').disabled = false;
  } catch (error) { status(error.message || '工具初始化失败，请重新打开。', true); }
}
export function element(tag, text, className) {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  if (className) node.className = className;
  return node;
}
