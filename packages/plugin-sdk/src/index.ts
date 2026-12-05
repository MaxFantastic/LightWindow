
export interface Transport {
 postMessage(value:unknown):void;
 addEventListener(type:'message',fn:(event:MessageEvent)=>void):void;
 removeEventListener(type:'message',fn:(event:MessageEvent)=>void):void;
}
declare global { interface Window { chrome?:{webview?:Transport} } }
export class BrowserError extends Error {
 constructor(public code:string,message:string){super(message);this.name='BrowserError';}
}
export interface SelectionCommand {
 id:string;
 selection:string;
}
export class BrowserClient {
 private seq=0;
 private pending=new Map<string,{resolve:(v:any)=>void;reject:(e:Error)=>void;timer:ReturnType<typeof setTimeout>}>();
 private listeners=new Map<string,Set<(value:any)=>void>>();
 constructor(private transport:Transport|undefined=window.chrome?.webview) {
  transport?.addEventListener('message',this.receive);
 }
 private receive=(event:MessageEvent)=>{
  const m=event.data;
  if(m?.protocolVersion!==1)return;
  if(typeof m.event==='string'){for(const fn of this.listeners.get(m.event)??[])fn(m.data);return;}
  const p=this.pending.get(m.requestId);if(!p)return;
  clearTimeout(p.timer);this.pending.delete(m.requestId);
  if(m.ok)p.resolve(m.result);else p.reject(new BrowserError(m.error?.code??'E_HOST',m.error?.message??'Host rejected request'));
 };
 request<T=unknown>(method:string,params:Record<string,unknown>={}):Promise<T>{
  if(!this.transport)return Promise.reject(new BrowserError('E_NO_HOST','请在浏览器插件环境中运行'));
  if(this.pending.size>=32)return Promise.reject(new BrowserError('E_QUOTA','最多 32 个在途请求'));
  const requestId='r'+(++this.seq).toString(36);
  return new Promise<T>((resolve,reject)=>{
   const timer=setTimeout(()=>{this.pending.delete(requestId);reject(new BrowserError('E_TIMEOUT','宿主请求超时'));},method==='host.settings.chooseDownloadFolder'||method==='storage.documents.export'||method==='host.privacy.clearSiteData'?0x7fffffff:method==='permissions.request'||method==='page.selection'?120000:method==='net.fetch'||method==='host.app.checkUpdates'?20000:5000);
   this.pending.set(requestId,{resolve,reject,timer});
   this.transport!.postMessage({protocolVersion:1,requestId,method,params});
  });
 }
 on(event:string,fn:(value:any)=>void):()=>void{
  const set=this.listeners.get(event)??new Set();set.add(fn);this.listeners.set(event,set);
  return()=>{set.delete(fn);};
 }
 async subscribe<T>(fn:(state:T)=>void):Promise<()=>void>{
  const off=this.on('state.changed',fn);
  try{fn(await this.request<T>('state.subscribe'));return off;}catch(error){off();throw error;}
 }
 takeCommand():Promise<SelectionCommand|null>{
  return this.request<SelectionCommand|null>('commands.take');
 }
 dispose(){this.transport?.removeEventListener('message',this.receive);for(const p of this.pending.values()){clearTimeout(p.timer);p.reject(new BrowserError('E_DISPOSED','实例已销毁'));}this.pending.clear();this.listeners.clear();}
}
export const browser=new BrowserClient();
