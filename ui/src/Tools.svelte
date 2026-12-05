<script lang="ts">
 import {browser,type HostState} from './bridge';
 import Icon from './Icon.svelte';
 import {fly} from 'svelte/transition';
 let {host}:{host:HostState}=$props();
 let performance=$state(false),busy=$state(false),message=$state('');
 const reduced=$derived(!!host.reducedMotion);
 const protectedCount=$derived(host.tabs.filter(t=>t.protected&&!t.sleeping&&t.url!=='about:blank').length);
 async function request(method:string,params:Record<string,unknown>={}){
  busy=true;message='';try{await browser.request(method,params);}catch(e){message=(e as Error).message;}finally{busy=false;}
 }
</script>
<div class="tools-workbench">
 {#if performance}
  <section class="tool-performance" in:fly={{x:reduced?0:8,duration:reduced?0:150}}>
   <button class="settings-back plain" onclick={()=>{performance=false;message='';}}><Icon name="back" size={16}/>全部工具</button>
   <div class="setting-heading settings-detail-title"><Icon name="performance" size={20}/><h2>性能</h2></div>
   <div class="performance-stats"><div><strong>{host.tabs.length}</strong><span>打开的标签</span></div><div><strong>{host.loadedTabs}</strong><span>已加载网页</span></div></div>
   <section class="setting-section"><label for="tools-tab-budget">保留的网页视图数量</label><select id="tools-tab-budget" value={host.liveTabBudget} disabled={busy} onchange={e=>request('host.tools.setTabBudget',{value:Number(e.currentTarget.value)})}>{#each [1,2,3,4,5,6] as n}<option value={n}>{n} 个{n===3?'（默认）':''}</option>{/each}</select><p class="setting-note">数量越少，内存占用通常越低。切回已卸载标签时，网页会重新加载。</p><p class="setting-note">这是软限制。含未提交输入、播放媒体或下载的网页会优先保留。新标签页复用界面，不计入网页视图。</p></section>
   <section class="setting-section"><h3>当前状态</h3><p class="setting-note">{protectedCount} 个已加载网页有内容保护标记。后台页面会尽量降低资源使用；保护标记可能在下一次检查后更新。</p><button disabled={busy} onclick={()=>request('host.tools.openTaskManager')}>查看进程资源占用</button></section>
  </section>
 {:else}
  <nav class="tools-list" aria-label="更多工具列表">
   <button class="tool-item" aria-pressed={!!host.verticalTabs} disabled={busy} onclick={()=>request('host.tools.setVerticalTabs',{enabled:!host.verticalTabs})}><Icon name="vertical" size={21}/><span><strong>垂直显示标签页</strong><small>将标签放在左侧，并记住此布局</small></span><span class="tool-switch" class:on={host.verticalTabs} aria-hidden="true"></span></button>
   <button class="tool-item" onclick={()=>{performance=true;message='';}}><Icon name="performance" size={21}/><span><strong>性能</strong><small>查看标签状态，控制后台视图数量</small></span><Icon name="forward" size={15}/></button>
   <button class="tool-item" disabled={busy} onclick={()=>request('host.tools.openTaskManager')}><Icon name="tasks" size={21}/><span><strong>任务管理器</strong><small>查看引擎进程的 CPU 与内存</small><kbd>Shift+Esc</kbd></span><Icon name="forward" size={15}/></button>
   <button class="tool-item" disabled={busy||host.newTabVisible||host.url==='about:blank'} onclick={()=>request('host.tools.openDevTools')}><Icon name="code" size={21}/><span><strong>开发者工具</strong><small>检查当前网页的元素、网络和控制台</small><kbd>Ctrl+Shift+I</kbd></span><Icon name="forward" size={15}/></button>
   <button class="tool-item" disabled={busy} onclick={()=>request('host.tools.openPrivateWindow')}><Icon name="shield" size={21}/><span><strong>新建无痕窗口</strong><small>独立浏览，关闭后清除这次会话</small><kbd>Ctrl+Shift+N</kbd></span><Icon name="forward" size={15}/></button>
  </nav>
  {#if host.newTabVisible||host.url==='about:blank'}<p class="setting-note tools-note">打开网页后即可使用开发者工具。</p>{/if}
  {#if (host.panelPlugins?.length ?? 0) > 0}
   <div class="tools-plugins-heading">已启用工具插件</div>
   <nav class="tools-list" aria-label="已启用工具插件">
    {#each host.panelPlugins ?? [] as p (p.id)}
     <button class="tool-plugin-item" disabled={busy} onclick={()=>request('host.plugins.togglePanel',{id:p.id})}><Icon name="plugin" size={20}/><span><strong>{p.name}</strong><small>{p.description || p.id}</small></span><Icon name="forward" size={15}/></button>
    {/each}
   </nav>
  {/if}
  <p class="setting-note tools-note">任务管理器显示网页引擎的进程；尚未加载网页时，显示界面引擎的进程。F12 仍为原生恢复入口。</p>
 {/if}
 <p class="preference-status" role="status">{message}</p>
</div>
