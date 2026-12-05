<script lang="ts">
 import {onMount} from 'svelte';
 import Icon from './Icon.svelte';
 import {browser,send} from './bridge';
 import {defaults,loadPreferences,updatePreferences,applyPreferences,validHomepage,browserInfo,type Preferences,type Theme,type BrowserInfo} from './preferences';
 let {mode,brandIcon,privateWindow}:{mode:'settings'|'profile';brandIcon:string;privateWindow:boolean}=$props();
 let config=$state(defaults()),homepage=$state(''),engine=$state('bing'),name=$state('');
 let status=$state(''),busy=$state(true),category=$state(''),query=$state(''),resetPending=$state(false),info=$state<BrowserInfo|null>(null);
 let updateResult=$state<{currentVersion:string;latestVersion:string;hasUpdate:boolean;releaseName:string;url:string}|null>(null);
 const categories=[
  {id:'profile',icon:'user',title:'本地用户',description:'显示名称与本机资料'},
  {id:'appearance',icon:'sun',title:'外观',description:'浅色 / 深色主题、网页缩放、侧栏宽度'},
  {id:'search',icon:'search',title:'搜索引擎',description:'地址栏与快捷搜索'},
  {id:'startup',icon:'home',title:'启动与主页',description:'恢复标签、新标签页、主页地址'},
  {id:'privacy',icon:'shield',title:'隐私与安全',description:'浏览历史记录与数据管理'},
  {id:'performance',icon:'performance',title:'性能',description:'后台标签与内存占用'},
  {id:'downloads',icon:'download',title:'下载内容',description:'保存位置与下载管理'},
  {id:'accessibility',icon:'accessibility',title:'无障碍',description:'减少界面动画与键盘操作'},
  {id:'reset',icon:'refresh',title:'重置设置',description:'恢复浏览器偏好'},
  {id:'about',icon:'browser',title:'关于浏览器',description:'版本与运行引擎'}
 ];
 const visible=$derived(categories.filter(c=>(c.title+c.description).includes(query.trim())));
 const heading=$derived(categories.find(c=>c.id===category));
 function drafts(){homepage=config.homepage;engine=config.searchEngine;name=config.displayName;}
 onMount(()=>{
  let disposed=false;
  void Promise.all([loadPreferences(),browserInfo()]).then(([value,details])=>{if(disposed)return;config=value;info=details;drafts();applyPreferences(value);busy=false;}).catch(e=>{status=e.message;busy=false;});
  const off=browser.on('settings.changed',()=>{void Promise.all([loadPreferences(),browserInfo()]).then(([value,details])=>{if(!disposed){config=value;info=details;applyPreferences(value);}}).catch(e=>status=e.message);});
  return()=>{disposed=true;off();};
 });
 async function save(patch:Partial<Preferences>,message='已保存'){
  busy=true;status='';try{config=await updatePreferences(patch);info=await browserInfo();applyPreferences(config);status=message;}catch(e){status=(e as Error).message;}finally{busy=false;}
 }
 function theme(value:Theme){void save({theme:value},'已切换为'+(value==='light'?'浅色':'深色')+'主题');}
 function saveHome(){if(!validHomepage(homepage.trim())){status='请输入 HTTP(S) 网址，或使用 about:blank。';return;}void save({homepage:homepage.trim()||'about:blank'});}
 function saveName(){if(!name.trim()){status='请填写显示名称。';return;}void save({displayName:name.trim()});}
 function choose(id:string){if(id==='profile'){send('library',{panel:'profile'});return;}category=id;resetPending=false;status='';window.scrollTo(0,0);}
 async function reset(){await save({...defaults(),displayName:config.displayName},'已恢复默认设置');drafts();resetPending=false;}
 async function chooseFolder(){
  busy=true;status='';try{const selected=await browser.request<BrowserInfo|null>('host.settings.chooseDownloadFolder');if(selected){info=selected;config=await loadPreferences();status='下载位置已保存';}else{status='保存位置未更改';}}catch(e){status=(e as Error).message;}finally{busy=false;}
 }
 async function clearSiteData(){
  busy=true;status='';try{const res=await browser.request<{cleared:boolean}>('host.privacy.clearSiteData');status=res?.cleared?'网站 Cookie、缓存和站点存储已清除':'已取消清除网站数据';}catch(e){status=(e as Error).message;}finally{busy=false;}
 }
 async function checkUpdates(){
  busy=true;status='';updateResult=null;try{const res=await browser.request<{currentVersion:string;latestVersion:string;hasUpdate:boolean;releaseName:string;url:string}>('host.app.checkUpdates');updateResult=res;status=res.hasUpdate?`发现新版本 v${res.latestVersion}`:`当前 v${res.currentVersion} 已是最新版本`;}catch(e){status='检查更新失败：'+(e as Error).message;}finally{busy=false;}
 }
</script>
<div class="preferences settings-workbench">
 {#if mode==='profile'}
  <section class="identity"><div class="avatar"><Icon name="user" size={36}/></div><div><h2>{config.displayName}</h2><span>此设备上的本地浏览资料</span></div></section>
  <form onsubmit={e=>{e.preventDefault();saveName();}}><label for="profile-name">显示名称</label><input id="profile-name" bind:value={name} maxlength="40" autocomplete="off"/><p class="setting-note">书签、历史记录和下载资料保存在本机。此名称用于浏览器界面。</p><button class="primary" disabled={busy}>保存名称</button></form>
 {:else if !category}
  <input class="search settings-search" aria-label="搜索设置" bind:value={query} placeholder="搜索设置…"/>
  <nav class="settings-categories" aria-label="设置分类">
   {#each visible as item}<button class="settings-category" onclick={()=>choose(item.id)}><Icon name={item.icon} size={19}/><span><strong>{item.title}</strong><small>{item.description}</small></span><Icon name="forward" size={15}/></button>{/each}
   {#if !visible.length}<p class="empty">没有匹配的设置</p>{/if}
  </nav>
  {#if !query}<button class="settings-category settings-extension" onclick={()=>send('plugins')}><Icon name="extensions" size={19}/><span><strong>扩展程序</strong><small>通过插件添加更多能力</small></span><Icon name="forward" size={15}/></button>{/if}
 {:else}
  <button class="settings-back plain" onclick={()=>{category='';status='';resetPending=false;}}><Icon name="back" size={16}/>全部设置</button>
  <div class="setting-heading settings-detail-title"><Icon name={heading?.icon??'settings'} size={20}/><h2>{heading?.title}</h2></div>
  {#if category==='appearance'}
   <section class="setting-section"><h3>界面主题</h3><div class="theme-options">
    <button class:selected={config.theme==='light'} aria-pressed={config.theme==='light'} disabled={busy} onclick={()=>theme('light')}><div class="theme-preview light-preview"><span></span><i></i><b></b></div><span><Icon name="sun" size={17}/>浅色{#if config.theme==='light'}<Icon name="check" size={16}/>{/if}</span></button>
    <button class:selected={config.theme==='dark'} aria-pressed={config.theme==='dark'} disabled={busy} onclick={()=>theme('dark')}><div class="theme-preview dark-preview"><span></span><i></i><b></b></div><span><Icon name="moon" size={17}/>深色{#if config.theme==='dark'}<Icon name="check" size={16}/>{/if}</span></button>
   </div><label for="page-zoom">默认网页缩放</label><select id="page-zoom" value={config.zoomPercent} disabled={busy} onchange={e=>save({zoomPercent:Number(e.currentTarget.value)})}>{#each [50,67,75,80,90,100,110,125,150,175,200] as zoom}<option value={zoom}>{zoom}%</option>{/each}</select><p class="setting-note">立即应用到已加载和后续打开的网页。</p></section>
   <section class="setting-section"><h3>侧栏宽度</h3><p>拖动右边缘可单独调整当前分区。双击边缘后，该分区使用默认宽度。</p><p class="setting-note">设置分区 {config.sidebarWidths.settings ?? config.sidebarWidth} px，默认 {config.sidebarWidth} px。小窗口会自动缩窄。</p><button disabled={busy} onclick={()=>save({sidebarWidth:320},'默认宽度已恢复为 320 px')}>默认宽度恢复为 320 px</button></section>
  {:else if category==='search'}
   <form class="setting-section" onsubmit={e=>{e.preventDefault();void save({searchEngine:engine as Preferences['searchEngine']});}}><label for="search-engine">默认搜索引擎</label><select id="search-engine" bind:value={engine}><option value="bing">Bing</option><option value="google">Google</option><option value="duckduckgo">DuckDuckGo</option></select><p class="setting-note">地址栏和快捷搜索使用此选项。搜索词仅在你提交时发送。</p><button class="primary" disabled={busy}>保存搜索设置</button></form>
  {:else if category==='startup'}
   <section class="setting-section"><label for="startup-mode">启动浏览器时</label><select id="startup-mode" value={config.startupMode} disabled={busy} onchange={e=>save({startupMode:e.currentTarget.value as Preferences['startupMode']})}><option value="restore">继续上次的标签</option><option value="blank">打开新标签页</option><option value="homepage">打开主页</option></select><p class="setting-note">下次启动生效。恢复上次标签时，仅加载当前标签，其他标签按需加载。</p></section>
   <form class="setting-section" onsubmit={e=>{e.preventDefault();saveHome();}}><label for="homepage">主页地址</label><input id="homepage" bind:value={homepage} spellcheck="false" placeholder="about:blank 或 https://example.com"/><p class="setting-note">主页按钮在当前标签打开此地址；选择“打开主页”时也使用此地址。</p><button class="primary" disabled={busy}>保存主页</button></form>
  {:else if category==='privacy'}
   <section class="setting-section">{#if privateWindow}<p class="setting-note">无痕窗口不会记录浏览历史。</p>{:else}<label class="setting-toggle"><span><strong>记录浏览历史</strong><small>关闭后停止新增记录，已有历史保持不变。</small></span><input type="checkbox" checked={config.recordHistory} disabled={busy} onchange={e=>save({recordHistory:e.currentTarget.checked})}/></label><div class="setting-actions"><button onclick={()=>send('library',{panel:'history'})}>查看历史记录</button><button onclick={()=>send('clear_history')}>清除浏览历史</button></div>{/if}</section>
   <section class="setting-section"><h3>清除网站数据</h3><p>清除网站 Cookie、缓存、本地存储和 Service Worker；书签、历史记录和插件设置保留。</p><button disabled={busy} onclick={clearSiteData}>清除网站数据…</button></section>
   <section class="setting-section"><h3>网站与扩展权限</h3><p>网站的相机、麦克风等请求由浏览引擎提示。自有插件的权限可在扩展管理中查看和撤销。</p><button onclick={()=>send('plugins')}>管理扩展权限</button></section>
  {:else if category==='performance'}
   <section class="setting-section"><label for="tab-budget">保留的网页视图数量</label><select id="tab-budget" value={config.liveTabBudget} disabled={busy} onchange={e=>save({liveTabBudget:Number(e.currentTarget.value)})}>{#each [1,2,3,4,5,6] as n}<option value={n}>{n} 个{n===3?'（默认）':''}</option>{/each}</select><p class="setting-note">数量越少，内存占用通常越低；再次切换到已卸载标签时需要重新加载。这是软限制，会优先保留有未提交输入、正在播放媒体或下载的页面。</p></section>
  {:else if category==='downloads'}
   <section class="setting-section"><h3>下载保存位置</h3><p class="setting-path download-location">{info?.downloadsFolder??'正在读取…'}</p><p class="setting-note">选择文件夹后自动保存，下次启动继续使用。仅影响新下载。</p><div class="setting-actions"><button class="primary" disabled={busy} onclick={chooseFolder}>选择文件夹…</button><button disabled={busy} onclick={()=>send('open_downloads_folder')}>打开文件夹</button></div><button class="plain reset-download-folder" disabled={busy||!config.downloadDirectory} onclick={()=>save({downloadDirectory:''},'已恢复默认下载位置')}>使用默认下载位置</button></section><section class="setting-section"><button onclick={()=>send('library',{panel:'downloads'})}>打开下载管理</button></section>
  {:else if category==='accessibility'}
   <section class="setting-section"><label class="setting-toggle"><span><strong>减少界面动画</strong><small>停用浏览器界面中的加载旋转等动画。</small></span><input type="checkbox" checked={config.reducedMotion} disabled={busy} onchange={e=>save({reducedMotion:e.currentTarget.checked})}/></label></section>
   <section class="setting-section"><h3>键盘操作</h3><dl class="setting-shortcuts"><dt>地址栏</dt><dd>Ctrl+L</dd><dt>命令与快捷跳转</dt><dd>Ctrl+K</dd><dt>新建标签</dt><dd>Ctrl+T</dd><dt>切换第 1–9 个标签</dt><dd>Ctrl+1~9</dd><dt>网页缩放 / 重置</dt><dd>Ctrl+± / Ctrl+0</dd><dt>收起当前面板</dt><dd>Esc</dd><dt>原生恢复</dt><dd>F12</dd></dl><button onclick={()=>choose('appearance')}>调整网页缩放</button></section>
  {:else if category==='reset'}
   <section class="setting-section"><h3>恢复默认偏好</h3><p>恢复主题、主页、搜索引擎、启动方式、侧栏宽度、网页缩放、历史记录开关、内存和下载位置。</p><p class="setting-note">保留书签、已有历史、下载文件、打开的标签、用户名称及插件授权。</p>{#if resetPending}<p>确定恢复这些设置？</p><div class="setting-actions"><button class="primary" disabled={busy} onclick={reset}>确认恢复</button><button onclick={()=>resetPending=false}>取消</button></div>{:else}<button disabled={busy} onclick={()=>resetPending=true}>恢复默认设置…</button>{/if}</section>
  {:else if category==='about'}
   <section class="setting-section"><div class="about-mark"><img src={brandIcon} alt="LightWindow" width="46" height="46"/><div><h3>LightWindow</h3><p>版本 {info?.version??'…'} · Windows</p></div></div><dl class="about-details"><dt>网页引擎</dt><dd>Microsoft Edge WebView2</dd><dt>运行时版本</dt><dd>{info?.runtime??'正在读取…'}</dd><dt>界面语言</dt><dd>简体中文</dd></dl><p class="setting-note">Rust 宿主 · 自有插件体系</p><div class="setting-actions"><button class="primary" disabled={busy} onclick={checkUpdates}>{busy?'正在检查…':'检查 GitHub 更新'}</button>{#if updateResult?.hasUpdate}<button onclick={()=>send('open_link',{url:updateResult!.url})}>查看 v{updateResult.latestVersion} 发布页</button>{/if}</div></section>
  {/if}
 {/if}
 <p class="preference-status" role="status">{status}</p>
</div>
