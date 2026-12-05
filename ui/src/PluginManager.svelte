<script lang="ts">
 import {onMount} from 'svelte';
 import Icon from './Icon.svelte';
 type Row={manifest:{id:string;name:string;description:string;version:string;kind:string;permissions:{required:string[];optional:string[]};allowedHosts?:string[]};enabled:boolean;builtin:boolean;grants:string[]};
 type Manager={records:Row[];activeShell:string;activeTabBar:string;tabBarsAvailable:boolean;pinnedPlugins?:string[];installing:boolean;pendingShell:string|null;permissions:[string,string][];samples:string[];message:string};
 let data=$state<Manager|null>(null), path=$state(''), filter=$state('');
 const rows=$derived(data?.records.filter(p=>(p.manifest.name+' '+p.manifest.id).toLowerCase().includes(filter.toLowerCase()))??[]);
 const kinds:Record<string,string>={shell:'界面',panel:'工具','tab-bar':'标签栏'};
 function send(action:string,params:Record<string,unknown>={}){window.chrome?.webview?.postMessage({action,...params});}
 function label(p:string){return data?.permissions.find(([id])=>id===p)?.[1]??p;}
 function isPinned(id:string){return !!data?.pinnedPlugins?.includes(id);}
 onMount(()=>{const fn=(e:MessageEvent)=>{if(e.data?.type==='plugin-manager'){data=e.data;document.documentElement.dataset.theme=e.data.theme??'light';}};window.chrome?.webview?.addEventListener('message',fn);send('ready');return()=>window.chrome?.webview?.removeEventListener('message',fn);});
</script>
<main class="manager">
 <header><div><p class="eyebrow">EXTENSIONS</p><h1>扩展管理</h1></div><button class="panel-close" aria-label="收起扩展面板" title="收起扩展面板 Esc" onclick={()=>send('close')}><Icon name="close" size={16}/></button></header>
 <p class="intro">添加工具、切换标签栏，或替换整套界面。</p>
 <form class="install" onsubmit={e=>{e.preventDefault();send('install',{path});}}>
  <label for="plugin-path">从本地文件夹或 ZIP 包安装（同名 ID 自动覆盖更新）</label>
  <div><input id="plugin-path" bind:value={path} placeholder="包含 manifest.json 的文件夹或 .zip 压缩包绝对路径" spellcheck="false"/><button class="primary" disabled={data?.installing||!path.trim()}>{data?.installing?'正在校验…':'安装插件'}</button></div>
  <div class="install-pickers"><button type="button" disabled={data?.installing} onclick={()=>send('pick_folder')}>选择文件夹…</button><button type="button" disabled={data?.installing} onclick={()=>send('pick_zip')}>导入 ZIP…</button></div>
 </form>
 <div class="samples"><span>开发示例</span>{#each data?.samples??[] as sample}<button class="plain" onclick={()=>path=sample}>{sample.split(/[\\/]/).at(-1)}</button>{/each}<span>先填入路径，再安装</span></div>
 <input class="search" aria-label="搜索已安装插件" bind:value={filter} placeholder="搜索已安装插件…"/>
 <div class="plugin-list">
 {#each rows as row (row.manifest.id)}
  <article class="plugin-card" data-plugin-id={row.manifest.id}>
   <div class="plugin-heading"><span class="plugin-symbol">{row.manifest.kind==='shell'?'◇':'⊞'}</span><div><h2>{row.manifest.name}</h2><code>{row.manifest.id}</code> <small>v{row.manifest.version}</small></div><span class="badge">{kinds[row.manifest.kind]}</span></div>
   <p>{row.manifest.description||'暂无说明'}</p>
   <div class="plugin-actions">
    {#if row.builtin}<span class="hint">{row.manifest.kind==='shell'?'内置恢复包':'内置组件'}</span>{:else}<button onclick={()=>send(row.enabled?'disable':'enable',{id:row.manifest.id})}>{row.enabled?'停用':'启用'}</button>{/if}
    {#if row.enabled&&row.manifest.kind==='shell'}<button class:primary={data?.activeShell!==row.manifest.id} disabled={data?.activeShell===row.manifest.id||!!data?.pendingShell} onclick={()=>send('select',{id:row.manifest.id})}>{data?.activeShell===row.manifest.id?'当前界面':data?.pendingShell===row.manifest.id?'正在验证…':'应用界面'}</button>{/if}
    {#if row.enabled&&row.manifest.kind==='panel'}<button class="primary" onclick={()=>send('open',{id:row.manifest.id})}>打开工具</button><button onclick={()=>send('pin',{id:row.manifest.id,pinned:!isPinned(row.manifest.id)})}>{isPinned(row.manifest.id)?'取消固定':'固定到侧栏'}</button>{/if}
    {#if row.enabled&&row.manifest.kind==='tab-bar'}<button class:primary={data?.tabBarsAvailable&&data.activeTabBar!==row.manifest.id} disabled={!data?.tabBarsAvailable||data.activeTabBar===row.manifest.id} onclick={()=>send('select_tab_bar',{id:row.manifest.id})}>{!data?.tabBarsAvailable?'默认界面可用':data.activeTabBar===row.manifest.id?'当前标签栏':'应用标签栏'}</button>{/if}
    <span class="enabled-state">{row.enabled?'已启用':'已停用 · 无运行视图'}</span>
    {#if !row.builtin}<div class="remove-actions"><button class="plain remove" onclick={()=>send('remove',{id:row.manifest.id})}>卸载</button><button class="plain remove" onclick={()=>send('remove',{id:row.manifest.id,purge_data:true})}>卸载并清除数据</button></div>{/if}
   </div>
   <details><summary>权限与访问范围 · 已授予 {row.grants.length} 项</summary><ul>{#each [...row.manifest.permissions.required,...row.manifest.permissions.optional] as p}<li><div><span>{label(p)}</span><code>{p}</code></div><small>{row.manifest.permissions.required.includes(p)?'必需':'可选'} · {row.grants.includes(p)?'已授予':'未授予'}</small>{#if row.grants.includes(p)&&!row.builtin}<button class="plain" onclick={()=>send('revoke',{id:row.manifest.id,permission:p})}>撤销</button>{/if}</li>{/each}{#if row.manifest.allowedHosts?.length}<li><div><span>允许访问的 HTTPS 域名</span><code>{row.manifest.allowedHosts.join(', ')}</code></div><small>网络白名单</small></li>{/if}</ul></details>
  </article>
 {:else}<p class="empty">没有匹配的插件</p>{/each}
 </div>
 {#if data?.message}<p class="notice" role="status">{data.message}</p>{/if}
 <p class="hint">M3 开发者预览。仅安装你信任的本地插件，包大小上限 8 MiB。卸载保留插件本地数据，撤销权限会关闭该插件的运行视图。</p>
</main>
