<script lang="ts" module>
 const drafts=new Map<number,string>();
</script>
<script lang="ts">
 import {onMount,onDestroy} from 'svelte';
 import {browser} from './bridge';
 import Icon from './Icon.svelte';
 import {searchUrl,type SearchEngine} from './preferences';
 import {fly} from 'svelte/transition';
 type Shortcut={id:string;name:string;url:string;color:string};
 let {tabId,engine,brandIcon,privateWindow,reduced=false}:{tabId:number;engine:SearchEngine;brandIcon:string;privateWindow:boolean;reduced?:boolean}=$props();
 const key='newtab.shortcuts';
 const seed:Shortcut[]=[
  {id:'bilibili',name:'哔哩哔哩',url:'https://www.bilibili.com/',color:'#e77198'},
  {id:'github',name:'GitHub',url:'https://github.com/',color:'#626b85'},
  {id:'baidu',name:'百度',url:'https://www.baidu.com/',color:'#5677e8'},
  {id:'zhihu',name:'知乎',url:'https://www.zhihu.com/',color:'#2388dc'},
  {id:'wikipedia',name:'维基百科',url:'https://www.wikipedia.org/',color:'#818181'},
  {id:'douban',name:'豆瓣',url:'https://www.douban.com/',color:'#43a36c'}
 ];
 let value=$state(''),shortcuts=$state<Shortcut[]>(seed),editing=$state(false),adding=$state(false);
 let name=$state(''),url=$state(''),message=$state(''),busy=$state(false),loaded=$state(false);
 const engineName=$derived(engine==='google'?'Google':engine==='duckduckgo'?'DuckDuckGo':'Bing');
 function safeUrl(text:string):string|null{if(text.length>2048||/[\u0000-\u001f\u007f]/.test(text))return null;try{const u=new URL(text.includes('://')?text:'https://'+text);return ['http:','https:'].includes(u.protocol)&&!!u.hostname&&!u.username&&!u.password?u.href:null;}catch{return null;}}
 function normalize(data:unknown):Shortcut[]{
  if(!Array.isArray(data))return seed;
  const ids=new Set<string>();return data.slice(0,12).flatMap(item=>{
   if(!item||typeof item.id!=='string'||item.id.length>80||ids.has(item.id)||typeof item.name!=='string'||!item.name.trim()||typeof item.url!=='string')return [];
   const normalized=safeUrl(item.url);if(!normalized)return [];ids.add(item.id);
   return [{id:item.id.slice(0,80),name:item.name.slice(0,24),url:normalized,color:typeof item.color==='string'&&/^#[\da-f]{6}$/i.test(item.color)?item.color:'#5677e8'}];
  });
 }
 onMount(()=>{value=drafts.get(tabId)??'';let active=true;void browser.request('storage.get',{key}).then(data=>{if(active){shortcuts=normalize(data);loaded=true;}}).catch(()=>{loaded=true;});return()=>active=false;});
 onDestroy(()=>{drafts.set(tabId,value);if(drafts.size>100)drafts.delete(drafts.keys().next().value!);});
 async function navigate(target:string){busy=true;message='';try{await browser.request('navigation.navigate',{url:target});}catch(e){message=(e as Error).message;}finally{busy=false;}}
 function search(){
  const query=value.trim();if(!query||busy)return;
  const looksLikeAddress=query.includes('://')||query.startsWith('localhost:')||(!/\s/.test(query)&&query.includes('.'));
  const target=looksLikeAddress?safeUrl(query):searchUrl(query,engine);if(!target){message='请输入有效的 HTTP(S) 网址。';return;}void navigate(target);
 }
 async function persist(next:Shortcut[]){
  busy=true;message='';try{await browser.request('storage.set',{key,value:next});shortcuts=next;return true;}catch(e){message=(e as Error).message;return false;}finally{busy=false;}
 }
 async function add(){
  const target=safeUrl(url.trim());if(!name.trim()||!target){message='请填写名称和有效的 HTTP(S) 网址。';return;}
  if(shortcuts.length>=12){message='最多保留 12 个快捷入口。';return;}
  if(await persist([...shortcuts,{id:crypto.randomUUID(),name:name.trim().slice(0,24),url:target,color:'#5677e8'}])){adding=false;name='';url='';}
 }
</script>
<section class="newtab-page" aria-label="新标签页" in:fly={{y:reduced?0:10,duration:reduced?0:220}}>
 <div class="newtab-content">
  <div class="newtab-brand"><img src={brandIcon} width="88" height="88" alt="LightWindow 浣熊徽标"/><h1>{privateWindow?'无痕浏览':'LightWindow'}</h1>{#if privateWindow}<p>浏览历史与标签会话不会保存。下载的文件会保留。</p>{/if}</div>
  <form class="newtab-search" onsubmit={e=>{e.preventDefault();search();}}>
   <span class="newtab-search-icon"><Icon name="search" size={21}/></span>
   <input aria-label="新标签页搜索" maxlength="512" bind:value onkeydown={e=>{if(e.key==='Enter'&&e.isComposing)e.preventDefault();}} placeholder={'用 '+engineName+' 搜索，或输入网址'} spellcheck="false" autocomplete="off"/>
   <button type="submit" aria-label="搜索或打开网址" title="搜索或打开网址 Enter" disabled={busy||!value.trim()}><Icon name="forward" size={21}/></button>
  </form>
  <div class="newtab-links-heading"><h2>常用网站</h2><button class="plain" disabled={!loaded||busy} onclick={()=>{editing=!editing;adding=false;message='';}}>{editing?'完成':'编辑'}</button></div>
  <div class="newtab-links">
   {#each shortcuts as site (site.id)}
    <div class="newtab-shortcut" in:fly={{y:reduced?0:6,duration:reduced?0:150}}>
     <button class="shortcut-open" title={site.url} disabled={busy} onclick={()=>{if(!editing)void navigate(site.url);}}>
      <span class="shortcut-symbol" style:--site-color={site.color}>{site.id==='wikipedia'?'W':site.name==='GitHub'?'G':site.name.slice(0,1)}</span><span class="shortcut-name">{site.name}</span>
     </button>
     {#if editing}<button class="shortcut-remove" aria-label={'移除 '+site.name} disabled={busy} onclick={()=>persist(shortcuts.filter(s=>s.id!==site.id))}><Icon name="close" size={12}/></button>{/if}
    </div>
   {/each}
   {#if editing&&shortcuts.length<12}<button class="shortcut-add" onclick={()=>{adding=!adding;message='';}}><span><Icon name="plus" size={22}/></span>添加网站</button>{/if}
  </div>
  {#if adding}
   <form class="shortcut-editor" onsubmit={e=>{e.preventDefault();void add();}} in:fly={{y:reduced?0:5,duration:reduced?0:140}}>
    <label>名称<input aria-label="快捷入口名称" bind:value={name} maxlength="24" placeholder="网站名称"/></label>
    <label>网址<input aria-label="快捷入口网址" bind:value={url} maxlength="2048" placeholder="https://example.com" spellcheck="false"/></label>
    <div><button type="button" onclick={()=>adding=false}>取消</button><button class="primary" disabled={busy}>保存</button></div>
   </form>
  {/if}
  <p class="newtab-message" role="status">{message}</p>
 </div>
</section>
