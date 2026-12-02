export function webUrl(value) {
  if (typeof value !== 'string' || value.length > 8192) return null;
  try {
    const url = new URL(value);
    if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password) return null;
    return url.href;
  } catch { return null; }
}
export function capture(tabs, active) {
  if (!Array.isArray(tabs)) throw new Error('无法读取当前标签。');
  const pages = tabs.map(tab => ({ url: webUrl(tab.url), title: String(tab.title ?? '').slice(0, 200) }))
    .filter(tab => tab.url);
  if (!pages.length) throw new Error('没有可保存的 HTTP(S) 网页。空白页和含账号信息的网址不会保存。');
  if (pages.length > 100) throw new Error('一组最多保存 100 个网页。');
  const value = { version: 1, activeUrl: webUrl(tabs.find(tab => tab.id === active)?.url), tabs: pages };
  const text = JSON.stringify(value);
  if (new TextEncoder().encode(JSON.stringify({ text })).length > 27 * 1024) throw new Error('这组网址超过单篇容量，请减少标签或缩短网址。');
  return { value, text, skipped: tabs.length - pages.length };
}
export function parseSession(text) {
  let value;
  try { value = JSON.parse(text); } catch { throw new Error('会话格式异常，原数据未改动。'); }
  if (value?.version !== 1 || !Array.isArray(value.tabs) || !value.tabs.length || value.tabs.length > 100
    || value.tabs.some(tab => typeof tab?.title !== 'string' || !webUrl(tab.url))) throw new Error('会话格式异常，原数据未改动。');
  return value;
}
export function restorePlan(session, openTabs, skipOpen) {
  const seen = new Set(skipOpen ? openTabs.map(tab => webUrl(tab.url)).filter(Boolean) : []);
  const plan = [];
  for (const tab of session.tabs) {
    const url = webUrl(tab.url);
    if (!url) throw new Error('会话含不支持的网址。');
    if (skipOpen && seen.has(url)) continue;
    plan.push({ ...tab, url });
    if (skipOpen) seen.add(url);
  }
  if (plan.length + openTabs.length > 100) throw new Error('恢复后会超过当前窗口 100 个标签的上限。请先整理标签。');
  return plan;
}
