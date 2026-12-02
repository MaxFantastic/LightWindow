import {browser} from './sdk.js';
const input=document.querySelector('input'),tabs=document.querySelector('#tabs');
let current='';
const call=(method,params={})=>browser.request(method,params).catch(e=>{input.placeholder=e.message;});
document.querySelector('#plugins').onclick=()=>call('host.togglePlugins');
document.querySelector('#new').onclick=()=>call('tabs.create');
document.querySelector('#back').onclick=()=>call('navigation.back');
document.querySelector('#reload').onclick=()=>call('navigation.reload');
document.querySelector('form').onsubmit=e=>{e.preventDefault();call('navigation.navigate',{url:input.value});};
browser.on('focus-address',()=>{input.focus();input.select();});
await browser.subscribe(state=>{
 if(current!==state.url){current=state.url;input.value=current==='about:blank'?'':current;}
 tabs.replaceChildren(...state.tabs.map(tab=>{
  const span=document.createElement('span');span.classList.toggle('selected',tab.id===state.active);
  const select=document.createElement('button');select.className='select';select.textContent=tab.title||'新标签页';select.onclick=()=>call('tabs.activate',{id:tab.id});
  const close=document.createElement('button');close.className='close';close.textContent='×';close.ariaLabel='关闭标签 '+tab.title;close.onclick=()=>call('tabs.close',{id:tab.id});
  span.append(select,close);return span;
 }));
});
await browser.request('ui.ready');
await browser.request('ui.setTheme',{theme:'dark'});
