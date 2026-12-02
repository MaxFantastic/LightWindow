import {browser} from './bridge';
export type Theme='light'|'dark';
export type SearchEngine='bing'|'google'|'duckduckgo';
export interface NativePreferences {
 sidebarWidth:number;sidebarWidths:Record<string,number>;startupMode:'restore'|'blank'|'homepage';startupUrl:string;liveTabBudget:number;
 zoomPercent:number;recordHistory:boolean;downloadDirectory:string;reducedMotion:boolean;verticalTabs:boolean;
}
export interface Preferences extends NativePreferences {theme:Theme;homepage:string;searchEngine:SearchEngine;displayName:string}
export interface BrowserInfo {config:NativePreferences;runtime:string;version:string;downloadsFolder:string}
const nativeKeys=['sidebarWidth','sidebarWidths','startupMode','startupUrl','liveTabBudget','zoomPercent','recordHistory','downloadDirectory','reducedMotion','verticalTabs'] as const;
export const preferenceKey='browser.preferences';
export function defaults():Preferences{return {theme:'light',homepage:'about:blank',searchEngine:'bing',displayName:'本地用户',
 sidebarWidth:320,sidebarWidths:{},startupMode:'restore',startupUrl:'about:blank',liveTabBudget:3,zoomPercent:100,recordHistory:true,downloadDirectory:'',reducedMotion:false,verticalTabs:false};}
export function normalize(value:unknown):Preferences{
 const data=value&&typeof value==='object'?value as Record<string,unknown>:{};
 return {...defaults(),...Object.fromEntries(nativeKeys.filter(k=>k in data).map(k=>[k,data[k]])),theme:data.theme==='dark'?'dark':'light',
 homepage:typeof data.homepage==='string'&&validHomepage(data.homepage)?data.homepage:'about:blank',
 searchEngine:data.searchEngine==='google'||data.searchEngine==='duckduckgo'?data.searchEngine:'bing',
 displayName:typeof data.displayName==='string'&&data.displayName.trim()?data.displayName.trim().slice(0,40):'本地用户'};
}
export function validHomepage(value:string):boolean{
 if(!value.trim()||value==='about:blank')return true;
 try{const url=new URL(value);return ['https:','http:'].includes(url.protocol)&&!!url.hostname&&!url.username&&!url.password;}catch{return false;}
}
export async function browserInfo():Promise<BrowserInfo>{return browser.request<BrowserInfo>('host.settings.get');}
export async function loadPreferences():Promise<Preferences>{
 const [personal,native]=await Promise.all([browser.request('storage.get',{key:preferenceKey}).catch(()=>null),browserInfo()]);
 return normalize({...normalize(personal),...native.config});
}
export async function updatePreferences(patch:Partial<Preferences>):Promise<Preferences>{
 const next=normalize({...await loadPreferences(),...patch});
 const nativePatch:Record<string,unknown>={};
 for(const key of nativeKeys)if(key in patch)nativePatch[key]=next[key];
 if('homepage' in patch||'startupMode' in patch)nativePatch.startupUrl=next.homepage;
 if(Object.keys(nativePatch).length)await browser.request('host.settings.update',nativePatch);
 if(['theme','homepage','searchEngine','displayName'].some(key=>key in patch)){
  const {theme,homepage,searchEngine,displayName}=next;
  await browser.request('storage.set',{key:preferenceKey,value:{theme,homepage,searchEngine,displayName}});
 }
 return loadPreferences();
}
export function applyTheme(theme:Theme){document.documentElement.dataset.theme=theme;}
export function applyPreferences(config:Preferences){applyTheme(config.theme);document.documentElement.dataset.reducedMotion=String(config.reducedMotion);}
export function searchUrl(query:string,engine:SearchEngine):string{
 const base=engine==='google'?'https://www.google.com/search':engine==='duckduckgo'?'https://duckduckgo.com/':'https://www.bing.com/search';
 const url=new URL(base);url.searchParams.set('q',query);return url.href;
}
