
import { browser } from '../../packages/plugin-sdk/src/index';
export { browser };
export interface Tab { id:number; url?:string; title:string; pinned?:boolean; favicon?:string; audible?:boolean; muted?:boolean; loading:boolean; sleeping:boolean; protected:boolean }
export interface Link { id:number; url:string; title:string; time:number }
export interface PanelPlugin { id:string; name:string; description:string; pinned:boolean }
export interface Download { id:number; url:string; name:string; received:number; total:number; status:string; time:number; canResume:boolean; reason:number }
export interface HostState {
 newTabVisible?:boolean;privateWindow?:boolean;reducedMotion?:boolean;sidebarClosing?:boolean;
 tabBarPlugin?:string|null;verticalTabs?:boolean;verticalTabsWidth?:number;
 sidebarWidth?:number;surface?:string;theme?:string; active:number; tabs:Tab[]; url:string; canBack:boolean; canForward:boolean; loading:boolean; error:string|null;
 bookmarked:boolean; panel:string; bookmarks:Link[]; history:Link[]; downloads:Download[]; downloadsFolder:string;
 panelPlugins?:PanelPlugin[];
 message:string; loadedTabs:number; liveTabBudget:number; revision:number;
}
const methods:Record<string,string>={
 open_link:'tabs.create',ready:'ui.ready',new_tab:'tabs.create',activate_tab:'tabs.activate',close_tab:'tabs.close',reopen_tab:'tabs.reopen',
 home:'navigation.home',navigate:'navigation.navigate',back:'navigation.back',forward:'navigation.forward',reload:'navigation.reload',stop:'navigation.stop',
 bookmark:'bookmarks.toggle',toggle_library:'ui.toggleLibrary',library:'ui.openLibrary',close_library:'ui.closeLibrary',remove_bookmark:'bookmarks.remove',
 rename_bookmark:'bookmarks.rename',remove_history:'history.remove',clear_history:'history.clear',download_action:'downloads.action',
 clear_downloads:'downloads.clear',open_downloads_folder:'downloads.openFolder',recovery:'host.recovery',plugins:'host.togglePlugins'
};
export function send(action:string,params:Record<string,unknown>={}){
 const method=methods[action];if(!method)return;
 void browser.request(method,params).catch(error=>window.dispatchEvent(new CustomEvent('browser-error',{detail:error.message})));
}
