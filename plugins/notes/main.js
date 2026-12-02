import {browser} from './sdk.js';
const note=document.querySelector('textarea'),status=document.querySelector('pre');
async function run(fn){try{status.textContent=JSON.stringify(await fn(),null,2);}catch(e){status.textContent=e.code+': '+e.message;}}
note.value=await browser.request('storage.get',{key:'note'})??'';
document.querySelector('#save').onclick=()=>run(async()=>{await browser.request('storage.set',{key:'note',value:note.value});return '已保存';});
document.querySelector('#read').onclick=()=>run(()=>browser.request('tabs.list'));
document.querySelector('#grant').onclick=()=>run(()=>browser.request('permissions.request',{permission:'tabs.read'}));
await browser.request('ui.ready');