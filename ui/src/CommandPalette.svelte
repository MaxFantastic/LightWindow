<script lang="ts">
 import {browser, send, type HostState} from './bridge';
 import {searchUrl, updatePreferences, type Preferences} from './preferences';
 import Icon from './Icon.svelte';

 type PaletteItem = {
  id: string;
  group: string;
  title: string;
  detail: string;
  icon: string;
  shortcut?: string;
  run: () => void | Promise<void>;
 };

 let {host, preferences}: {host: HostState; preferences: Preferences} = $props();
 let query = $state('');
 let selected = $state(0);
 let status = $state('');

 function focusInput(node: HTMLInputElement) {
  node.focus();
  node.select();
 }

 function navigateInput(raw: string) {
  const value = raw.trim();
  if (!value) return;
  const isSearch = !value.includes('://') && !value.split(/\s/)[0].includes(':') && !/^[^\s]+\.[^\s]+$/.test(value);
  const url = isSearch ? searchUrl(value, preferences.searchEngine) : value;
  send('open_link', {url});
 }

 const items = $derived.by(() => {
  const q = query.trim().toLowerCase();
  const out: PaletteItem[] = [];
  const match = (a: string, b = '') => !q || (a + ' ' + b).toLowerCase().includes(q);

  for (const tab of host.tabs ?? []) {
   const title = tab.title || '新标签页';
   const url = tab.url === 'about:blank' ? '新标签页' : (tab.url ?? '');
   if (match(title, url)) {
    out.push({
     id: `tab:${tab.id}`,
     group: '已打开标签页',
     title,
     detail: tab.id === host.active ? `${url} · 当前标签` : url,
     icon: 'browser',
     run: () => {
      send('activate_tab', {id: tab.id});
      send('close_library');
     }
    });
   }
  }

  for (const plugin of host.panelPlugins ?? []) {
   if (match(plugin.name, `${plugin.id} ${plugin.description}`)) {
    out.push({
     id: `plugin:${plugin.id}`,
     group: '工具插件',
     title: plugin.name,
     detail: plugin.description || plugin.id,
     icon: 'plugin',
     run: () => {
      void browser.request('host.plugins.togglePanel', {id: plugin.id}).catch(e => {
       status = (e as Error).message;
      });
     }
    });
   }
  }

  const actions: PaletteItem[] = [
   {
    id: 'cmd:theme',
    group: '快捷命令',
    title: host.theme === 'dark' ? '切换为浅色主题' : '切换为深色主题',
    detail: '即时切换浏览器外观配色',
    icon: host.theme === 'dark' ? 'sun' : 'moon',
    run: async () => {
     await updatePreferences({theme: host.theme === 'dark' ? 'light' : 'dark'});
     send('close_library');
    }
   },
   {
    id: 'cmd:vertical-tabs',
    group: '快捷命令',
    title: host.verticalTabs ? '切换为横向标签栏' : '切换为垂直标签栏',
    detail: '保留已打开网页切换标签布局',
    icon: 'vertical',
    run: async () => {
     await browser.request('host.tools.setVerticalTabs', {enabled: !host.verticalTabs});
     send('close_library');
    }
   },
   {
    id: 'cmd:new-tab',
    group: '快捷命令',
    title: '新建标签页',
    detail: '打开空白新标签页',
    icon: 'plus',
    shortcut: 'Ctrl+T',
    run: () => {
     send('new_tab');
     send('close_library');
    }
   },
   {
    id: 'cmd:private',
    group: '快捷命令',
    title: '新建无痕窗口',
    detail: '不记录浏览历史和会话',
    icon: 'shield',
    shortcut: 'Ctrl+Shift+N',
    run: async () => {
     await browser.request('host.tools.openPrivateWindow');
     send('close_library');
    }
   },
   {
    id: 'cmd:plugins',
    group: '快捷命令',
    title: '打开扩展管理中心',
    detail: '安装、启用、固定或卸载插件',
    icon: 'extensions',
    shortcut: 'Ctrl+Shift+X',
    run: () => send('plugins')
   },
   {
    id: 'cmd:settings',
    group: '快捷命令',
    title: '打开浏览器设置',
    detail: '外观、搜索、隐私、性能与更新',
    icon: 'settings',
    run: () => send('library', {panel: 'settings'})
   },
   {
    id: 'cmd:clear-history',
    group: '快捷命令',
    title: '清除浏览历史',
    detail: '清空本地浏览记录，保留书签',
    icon: 'history',
    run: () => send('clear_history')
   },
   {
    id: 'cmd:clear-site',
    group: '快捷命令',
    title: '清除网站数据（Cookie 与缓存）',
    detail: '清理站点登录态与缓存',
    icon: 'shield',
    run: async () => {
     const res = await browser.request<{cleared: boolean}>('host.privacy.clearSiteData');
     status = res?.cleared ? '网站 Cookie 与缓存已清除' : '已取消清除';
    }
   },
   {
    id: 'cmd:devtools',
    group: '快捷命令',
    title: '打开网页开发者工具',
    detail: '检查当前网页元素、网络与控制台',
    icon: 'code',
    shortcut: 'Ctrl+Shift+I',
    run: async () => {
     await browser.request('host.tools.openDevTools');
     send('close_library');
    }
   },
   {
    id: 'cmd:tasks',
    group: '快捷命令',
    title: '打开任务管理器',
    detail: '查看 WebView2 进程 CPU 与内存',
    icon: 'tasks',
    shortcut: 'Shift+Esc',
    run: async () => {
     await browser.request('host.tools.openTaskManager');
     send('close_library');
    }
   }
  ];

  for (const act of actions) {
   if (match(act.title, `${act.detail} ${act.shortcut ?? ''}`)) out.push(act);
  }

  let bmCount = 0;
  for (const bm of host.bookmarks ?? []) {
   if (bmCount >= 8) break;
   if (match(bm.title, bm.url)) {
    bmCount++;
    out.push({
     id: `bm:${bm.id}`,
     group: '书签',
     title: bm.title || bm.url,
     detail: bm.url,
     icon: 'bookmark',
     run: () => send('open_link', {url: bm.url})
    });
   }
  }

  let histCount = 0;
  for (const h of host.history ?? []) {
   if (histCount >= 8) break;
   if (match(h.title, h.url)) {
    histCount++;
    out.push({
     id: `hist:${h.id}`,
     group: '历史记录',
     title: h.title || h.url,
     detail: h.url,
     icon: 'history',
     run: () => send('open_link', {url: h.url})
    });
   }
  }

  if (query.trim()) {
   out.push({
    id: 'nav:query',
    group: '导航与搜索',
    title: `前往或搜索 “${query.trim()}”`,
    detail: '在新标签页打开网址或使用默认搜索引擎',
    icon: 'search',
    run: () => navigateInput(query)
   });
  }

  return out;
 });

 $effect(() => {
  if (selected >= items.length) {
   selected = Math.max(0, items.length - 1);
  }
 });

 async function trigger(item: PaletteItem | undefined) {
  if (!item) return;
  status = '';
  try {
   await item.run();
  } catch (e) {
   status = (e as Error).message;
  }
 }

 function onKeyDown(event: KeyboardEvent) {
  if (event.key === 'ArrowDown') {
   event.preventDefault();
   if (items.length) selected = (selected + 1) % items.length;
  } else if (event.key === 'ArrowUp') {
   event.preventDefault();
   if (items.length) selected = (selected - 1 + items.length) % items.length;
  } else if (event.key === 'Enter') {
   event.preventDefault();
   void trigger(items[selected]);
  }
 }
</script>

<div class="command-palette">
 <input use:focusInput class="search" aria-label="命令与快捷跳转"
  bind:value={query} onkeydown={onKeyDown}
  placeholder="搜索标签页、插件、命令、书签、历史或输入网址…"/>
 <p class="hint command-hint">↑↓ 选择 · Enter 执行 · Esc 收起</p>
 <div class="command-list" role="listbox" aria-label="匹配结果">
  {#each items as item, idx (item.id)}
   {#if idx === 0 || items[idx - 1].group !== item.group}
    <div class="command-group">{item.group}</div>
   {/if}
   <button type="button" class="command-row" class:chosen={idx === selected}
    role="option" aria-selected={idx === selected}
    onmouseenter={() => { selected = idx; }}
    onclick={() => void trigger(item)}>
    <Icon name={item.icon} size={17}/>
    <span class="command-main">
     <strong>{item.title}</strong>
     <small>{item.detail}</small>
    </span>
    {#if item.shortcut}<kbd>{item.shortcut}</kbd>{/if}
   </button>
  {:else}
   <p class="empty">没有匹配的命令或记录</p>
  {/each}
 </div>
 {#if status}<p class="notice" role="status">{status}</p>{/if}
</div>
