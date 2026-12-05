<script lang="ts">
  import { onMount } from 'svelte';
  import { send, browser, type HostState, type Link } from './bridge';
  import PluginManager from './PluginManager.svelte';
  import Icon from './Icon.svelte';
  import Preferences from './Preferences.svelte';
  import NewTab from './NewTab.svelte';
  import Tools from './Tools.svelte';
  import TabStrip from './TabStrip.svelte';
  import CommandPalette from './CommandPalette.svelte';
  import {fly} from 'svelte/transition';
  import {cubicOut} from 'svelte/easing';
  import {defaults,loadPreferences,applyPreferences,preferenceKey,searchUrl} from './preferences';
  const management = new URLSearchParams(location.search).get('mode') === 'plugins';
  let rpcError = $state('');
  let preferences=$state(defaults());let searchOnly=$state(false);
  const library = new URLSearchParams(location.search).get('mode') === 'library';
  let host = $state<HostState | null>(null);
  const privateWindow=$derived(!!host?.privateWindow);
  const brandIcon=$derived(privateWindow?'/lightwindow-private.png':'/lightwindow.png');
  $effect(()=>{
    const favicon=document.querySelector<HTMLLinkElement>('link[rel="icon"]');
    if(favicon)favicon.href=brandIcon;
  });
  const reduced=$derived(!!host?.reducedMotion||preferences.reducedMotion);
  let address = $state(''); let lastAddress = ''; let lastTab = 0;
  let addressInput = $state<HTMLInputElement>();
  let lastPanel='';let query = $state(''); let editId = $state<number | null>(null); let titleDraft = $state('');
  const headings: Record<string,string> = { bookmarks:'收藏夹', history:'历史记录', downloads:'下载管理',settings:'设置',profile:'用户管理',tools:'更多工具',command:'命令与快捷跳转' };
  const labels: Record<string,string> = { running:'正在下载', paused:'已暂停', completed:'已完成', interrupted:'已中断', cancelled:'已取消' };
  const links = $derived((host?.panel === 'history' ? host?.history : host?.bookmarks)?.filter(x => (x.title+' '+x.url).toLowerCase().includes(query.toLowerCase())) ?? []);
  const downloads = $derived(host?.downloads.filter(d => (d.name+' '+d.url).toLowerCase().includes(query.toLowerCase())) ?? []);
  const addressSuggestions = $derived.by(() => {
    const q = address.trim().toLowerCase();
    if (!q || q === 'about:blank') return [] as { url: string; label: string }[];
    const seen = new Set<string>();
    const out: { url: string; label: string }[] = [];
    for (const item of [...(host?.bookmarks ?? []), ...(host?.history ?? [])]) {
      if (out.length >= 8) break;
      if (seen.has(item.url)) continue;
      if ((item.title + ' ' + item.url).toLowerCase().includes(q)) {
        seen.add(item.url);
        out.push({ url: item.url, label: item.title || item.url });
      }
    }
    return out;
  });
  function bytes(n:number) { return n < 0 ? '未知大小' : n < 1024 ? n+' B' : n < 1048576 ? (n/1024).toFixed(1)+' KB' : (n/1048576).toFixed(1)+' MB'; }
  function time(n:number) { return new Date(n).toLocaleString('zh-CN',{month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit'}); }
  function openLink(item:Link) { send('open_link',{url:item.url}); }
  function focusField(node:HTMLInputElement) { node.focus(); node.select(); }
  function submitAddress(){
    const value=address.trim();if(!value)return;
    if(value==='about:blank'){send('home');searchOnly=false;return;}
    const isSearch=searchOnly||(!value.includes('://')&&!value.split(/\s/)[0].includes(':')&&!/^[^\s]+\.[^\s]+$/.test(value));
    send('navigate',{url:isSearch?searchUrl(value,preferences.searchEngine):value});searchOnly=false;
  }
  onMount(() => {
    if(management)return;
    let disposed=false;let unsubscribe:()=>void=()=>{};
    let motionFrame=0;let layoutMoving=false;
    const stopMotion=()=>{cancelAnimationFrame(motionFrame);motionFrame=0;layoutMoving=false;};
    const apply=(state:HostState)=>{
      if(state.reducedMotion||state.surface==null)stopMotion();
      host=layoutMoving&&host?{...state,sidebarWidth:host.sidebarWidth}:state;
      if(library&&state.panel!==lastPanel){lastPanel=state.panel;query='';editId=null;}
      if(host&&(host.active!==lastTab||host.url!==lastAddress)){lastTab=host.active;lastAddress=host.url;address=host.url==='about:blank'?'':host.url;searchOnly=false;}
    };
    const syncPreferences=async()=>{
      const next=await loadPreferences();if(disposed)return;preferences=next;applyPreferences(next);
      if(!library)await browser.request('ui.setTheme',{theme:next.theme});
    };
    const offStorage=browser.on('storage.changed',event=>{if(event.key===preferenceKey)void syncPreferences().catch(e=>rpcError=e.message);});
    const offLayout=browser.on('layout.changed',layout=>{if(host&&!layoutMoving)host={...host,...layout};});
    const offTransition=browser.on('layout.transition',event=>{
      stopMotion();
      const {from,to,startedAt,duration,closing}=event;
      if(![from,to,startedAt,duration].every(Number.isFinite)||!host)return;
      if(reduced||duration<=0){host={...host,sidebarWidth:to,sidebarClosing:closing};return;}
      // Predict the same native timeline instead of displaying delayed per-frame messages.
      const started=performance.now()-Math.max(0,Date.now()-startedAt);
      layoutMoving=true;
      const frame=(now:number)=>{
        const t=Math.min(1,Math.max(0,(now-started)/duration));
        const width=Math.round(from+(to-from)*cubicOut(t));
        if(host)host={...host,sidebarWidth:Math.min(width,Math.max(0,innerWidth-48-(host.verticalTabsWidth??0)-240)),sidebarClosing:closing};
        if(t<1&&!disposed)motionFrame=requestAnimationFrame(frame);
        else{motionFrame=0;layoutMoving=false;}
      };
      motionFrame=requestAnimationFrame(frame);
    });
    const offSettings=browser.on('settings.changed',()=>{void syncPreferences().catch(e=>rpcError=e.message);});
    void (async()=>{
      preferences=await loadPreferences();if(disposed)return;applyPreferences(preferences);
      const off=await browser.subscribe<HostState>(apply);if(disposed){off();return;}unsubscribe=off;
      await browser.request('ui.ready');
      if(!library)await browser.request('ui.setTheme',{theme:preferences.theme});
    })().catch(e=>rpcError=e.message);
    const offFocus=browser.on('focus-address',()=>{searchOnly=false;addressInput?.focus();addressInput?.select();});
    const error=(event:Event)=>rpcError=(event as CustomEvent).detail;window.addEventListener('browser-error',error);
    return()=>{disposed=true;stopMotion();unsubscribe();offFocus();offStorage();offSettings();offLayout();offTransition();window.removeEventListener('browser-error',error);};
  });

</script>

{#if management}
  <PluginManager/>
{:else if library && !host}
  <main class="library loading" aria-busy={!rpcError}>{rpcError || '正在载入…'}</main>
{:else if library}
  <main class="library">
    <header class="library-top"><h1>{headings[host?.panel ?? 'bookmarks']}</h1><button class="panel-close" aria-label="收起侧边面板" title="收起侧边面板 Esc" onclick={()=>send('close_library')}><Icon name="close" size={16}/></button></header>
    {#key host?.panel}<section class="library-body" in:fly={{x:reduced?0:8,duration:reduced?0:160}}>
    {#if host?.panel==='tools'}
      <Tools {host}/>
    {:else if host?.panel==='command'}
      <CommandPalette {host} {preferences}/>
    {:else if host?.panel==='settings'||host?.panel==='profile'}
      <Preferences mode={host.panel==='profile'?'profile':'settings'} {brandIcon} {privateWindow}/>
    {:else}
    <nav class="sections" aria-label="浏览资料分类">
      {#each ['bookmarks','history','downloads'] as panel}<button class:chosen={host?.panel===panel} onclick={()=>{query='';editId=null;send('library',{panel});}}>{headings[panel]}</button>{/each}
    </nav>
    <input use:focusField class="search" aria-label="筛选记录" bind:value={query} placeholder="按名称或网址筛选…" />
    {#if host?.panel==='downloads'}
      <div class="list-tools"><span>{downloads.length} 项下载</span><button class="plain" onclick={()=>send('open_downloads_folder')}>打开下载文件夹</button><button class="plain" onclick={()=>send('clear_downloads')}>清除已结束记录</button></div>
      <p class="folder">保存位置：{host.downloadsFolder}</p>
      <div class="records">
        {#each downloads as d (d.id)}
          <article class="download">
            <div class="download-head"><strong>{d.name}</strong><span class:failed={d.status==='interrupted'}>{labels[d.status] ?? d.status}</span></div>
            <div class="url">{d.url}</div>
            <progress value={d.received} max={d.total>0?d.total:Math.max(d.received,1)}></progress>
            <div class="download-bottom"><small>{bytes(d.received)}{d.total>0?' / '+bytes(d.total):''} · {time(d.time)}</small><div>
              {#if d.status==='running'||d.status==='paused'||(d.status==='interrupted'&&d.canResume)}<button onclick={()=>send('download_action',{id:d.id,kind:d.status==='running'?'pause':'resume'})}>{d.status==='running'?'暂停':'继续'}</button><button onclick={()=>send('download_action',{id:d.id,kind:'cancel'})}>取消</button>
              {:else if d.status==='interrupted'||d.status==='cancelled'}<button onclick={()=>send('download_action',{id:d.id,kind:'retry'})}>重新下载</button>{/if}
            </div></div>
          </article>
        {:else}<p class="empty">还没有下载记录</p>{/each}
      </div>
    {:else}
      <div class="list-tools"><span>{links.length} 条{host?.panel==='history'?'最近记录':'书签'}</span>{#if host?.panel==='history'}<button class="plain" onclick={()=>send('clear_history')}>清除全部历史</button>{/if}</div>
      <div class="records">
        {#each links as item (item.id)}
          <article class="link-row">
            <div class="link-main">
              {#if editId===item.id}<form class="rename" onsubmit={e=>{e.preventDefault();send('rename_bookmark',{id:item.id,title:titleDraft});editId=null;}}><input use:focusField aria-label="书签名称" bind:value={titleDraft}/><button type="submit">保存</button><button type="button" onclick={()=>editId=null}>取消</button></form>
              {:else}<button class="link-title" onclick={()=>openLink(item)}>{item.title || item.url}</button>{/if}
              <div class="url" title={item.url}>{item.url}</div><small>{time(item.time)}</small>
            </div>
            {#if host?.panel==='bookmarks'}<button class="plain" aria-label={'重命名 '+item.title} onclick={()=>{editId=item.id;titleDraft=item.title;}}>编辑</button>{/if}
            <button class="plain remove" aria-label={'删除 '+item.title} onclick={()=>send(host?.panel==='history'?'remove_history':'remove_bookmark',{id:item.id})}>删除</button>
          </article>
        {:else}<p class="empty">{query?'没有匹配的记录':host?.panel==='history'?'还没有浏览历史':'点击地址栏右侧的星标收藏网页'}</p>{/each}
      </div>
      {#if host?.panel==='history'}<p class="hint">{privateWindow?'无痕窗口不会记录浏览历史。':'显示最近 300 条，本地保留最多 5000 条浏览记录。'}</p>{/if}
    {/if}
    {#if host?.message}<p class="notice">{host.message}</p>{/if}
    {/if}
    </section>{/key}
  </main>
{:else}
  <main class="shell" class:vertical-tabs={host?.verticalTabs} style:--vertical-tabs-width={(host?.verticalTabsWidth??0)+'px'} style:--sidebar-width={(host?.sidebarWidth??0)+'px'}>
    <header class="titlebar">
      <div class="app-mark" title={privateWindow?'LightWindow · 无痕':'LightWindow'}><img src={brandIcon} alt="LightWindow" width="24" height="24"/></div>
      <div class="command-center">
        <div class="navigation-arrows">
          <button type="button" class="icon-button" aria-label="后退" title="后退 Alt+←" disabled={!host?.canBack} onclick={()=>send('back')}><Icon name="back" size={18}/></button>
          <button type="button" class="icon-button" aria-label="前进" title="前进 Alt+→" disabled={!host?.canForward} onclick={()=>send('forward')}><Icon name="forward" size={18}/></button>
        </div>
        <form class="address" onsubmit={e=>{e.preventDefault();submitAddress();}}>
          <span class="address-mark"><Icon name={searchOnly?'search':address.startsWith('https:')?'shield':'globe'} size={15}/></span>
          <input bind:this={addressInput} bind:value={address} list="address-suggestions" aria-label="地址栏" placeholder={searchOnly?'搜索网页…':'搜索或输入网址'} spellcheck="false"/>
          <datalist id="address-suggestions">
            {#each addressSuggestions as s (s.url)}
              <option value={s.url}>{s.label}</option>
            {/each}
          </datalist>
          {#if privateWindow}<span class="private-badge">无痕</span>{:else}<span class="address-shortcut">Ctrl+L</span>{/if}
          <button type="button" class:bookmarked={host?.bookmarked} class="address-bookmark" aria-label={host?.bookmarked?'取消书签':'添加书签'} disabled={!host||host.url==='about:blank'} title="收藏当前网页 Ctrl+D" onclick={()=>send('bookmark')}><Icon name="bookmark" size={15}/></button>
        </form>
      </div>
      <div class="window-reserved" aria-hidden="true"></div>
    </header>
    <aside class="activity-bar" aria-label="浏览器工具">
      <nav class="activity-primary" aria-label="常用功能">
        <button class="activity" class:chosen={host?.surface==='bookmarks'} title="收藏夹 Ctrl+Shift+B" aria-label="收藏夹" onclick={()=>send('toggle_library',{panel:'bookmarks'})}><Icon name="bookmark"/></button>
        <button class="activity" class:chosen={host?.surface==='command'} title="命令与快捷跳转 Ctrl+K" aria-label="命令与快捷跳转" onclick={()=>send('toggle_library',{panel:'command'})}><Icon name="search"/></button>
        <button class="activity" class:chosen={host?.surface==='plugins'} title="扩展管理中心 Ctrl+Shift+X" aria-label="扩展管理中心" onclick={()=>send('plugins')}><Icon name="extensions"/></button>
        <button class="activity" class:chosen={host?.surface==='downloads'} title="下载管理 Ctrl+J" aria-label="下载管理" onclick={()=>send('toggle_library',{panel:'downloads'})}><Icon name="download"/></button>
        <div class="activity-divider"></div>
        <button class="activity" title="主页" aria-label="主页" onclick={()=>send('home',{url:preferences.homepage})}><Icon name="home"/></button>
        <button class="activity" title={host?.loading?'停止加载':'刷新 F5'} aria-label={host?.loading?'停止加载':'刷新'} onclick={()=>send(host?.loading?'stop':'reload')}><Icon name={host?.loading?'close':'refresh'}/></button>
        <button class="activity" class:chosen={host?.surface==='history'} title="历史记录 Ctrl+H" aria-label="历史记录" onclick={()=>send('toggle_library',{panel:'history'})}><Icon name="history"/></button>
        <button class="activity" class:chosen={host?.surface==='tools'} title="更多工具" aria-label="更多工具" aria-expanded={host?.surface==='tools'} onclick={()=>send('toggle_library',{panel:'tools'})}><Icon name="more"/></button>
      </nav>
      {#if (host?.panelPlugins?.filter(p=>p.pinned).length??0)>0}
        <div class="activity-divider"></div>
        <nav class="activity-pinned" aria-label="已固定插件">
          {#each host?.panelPlugins?.filter(p=>p.pinned)??[] as p (p.id)}
            <button class="activity activity-plugin" class:chosen={host?.surface==='plugin:'+p.id} title={p.name} aria-label={p.name} onclick={()=>browser.request('host.plugins.togglePanel',{id:p.id}).catch(e=>rpcError=e.message)}>
              <span class="plugin-badge-glyph">{p.name.slice(0,1).toUpperCase()}</span>
            </button>
          {/each}
        </nav>
      {/if}
      <div class="activity-spacer"></div>
      <nav class="activity-bottom" aria-label="用户与设置">
        <button class="activity" class:chosen={host?.surface==='profile'} title={'用户 · '+preferences.displayName} aria-label="用户管理" onclick={()=>send('toggle_library',{panel:'profile'})}><Icon name="user"/></button>
        <button class="activity" class:chosen={host?.surface==='settings'} title="设置" aria-label="设置" onclick={()=>send('toggle_library',{panel:'settings'})}><Icon name="settings"/></button>
      </nav>
    </aside>
    {#if host?.tabBarPlugin}
      {#key host.tabBarPlugin}
        <TabStrip plugin={host.tabBarPlugin} tabs={host.tabs} active={host.active} vertical={!!host.verticalTabs} {brandIcon} {reduced}/>
      {/key}
    {/if}
    {#if host?.newTabVisible}{#key host.active}<NewTab tabId={host.active} engine={preferences.searchEngine} {brandIcon} {privateWindow} {reduced}/>{/key}{/if}
    <div class="status" aria-live="polite">{rpcError || host?.error || host?.message || ''}</div>
  </main>
{/if}
