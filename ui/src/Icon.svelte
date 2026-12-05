<script lang="ts">
 let {name,size=22}:{name:string;size?:number}=$props();
 const paths:Record<string,string>={
 bookmark:'M6 3h12v18l-6-4-6 4V3Z',
 search:'M20 20l-4.5-4.5 M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13',
 extensions:'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z',
 download:'M12 3v12m-5-5 5 5 5-5 M4 16v5h16v-5',
 home:'m3 11 9-8 9 8 M5 10v11h5v-7h4v7h5V10',
 refresh:'M20 7v5h-5 M20 12a8 8 0 1 0-2 5 M20 7l-3-2',
 history:'M3 5v5h5 M3 10a9 9 0 1 1 1 8 M12 7v6l4 2',
 user:'M12 13a4 4 0 1 0 0-8 4 4 0 0 0 0 8 M5 21v-1a7 7 0 0 1 14 0v1 M12 23a11 11 0 1 0 0-22 11 11 0 0 0 0 22',
 settings:'m9 3 1-2h4l1 2 3 2 2-.2 2 3-1.2 1.8v4.8L22 16l-2 3-2-.2-3 2-1 2h-4l-1-2-3-2-2 .2-2-3 1.2-1.6V9.6L2 8l2-3 2 .2 3-2 M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8',
 back:'m14 6-6 6 6 6',forward:'m10 6 6 6-6 6',globe:'M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20 M2 12h20 M12 2a20 20 0 0 1 0 20 20 20 0 0 1 0-20',
 shield:'m12 2 8 3v6c0 6-8 11-8 11S4 17 4 11V5l8-3Z M8 11l3 3 5-5',
 close:'m6 6 12 12 M18 6 6 18',plus:'M12 5v14 M5 12h14',
 sun:'M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8 M12 2v2 M12 20v2 M2 12h2 M20 12h2 M5 5l1.5 1.5 M17.5 17.5 1.5 1.5 M5 19l1.5-1.5 M17.5 6.5 1.5-1.5',
 moon:'M20 14a9 9 0 0 1-10-12A10 10 0 1 0 22 14h-2',
 browser:'M3 4h18v16H3z M3 9h18 M6 6.5h.01 M9 6.5h.01',
 check:'m5 12 4 4L19 6',
 pin:'m16 3 5 5-3 1-2 2v4l-2 2-7-7 2-2h4l2-2 1-3ZM10 14l-6 6'
 ,more:'M5 12h.01 M12 12h.01 M19 12h.01 M5 11a1 1 0 1 0 0 2 1 1 0 0 0 0-2 M12 11a1 1 0 1 0 0 2 1 1 0 0 0 0-2 M19 11a1 1 0 1 0 0 2 1 1 0 0 0 0-2'
 ,vertical:'M3 4h18v16H3z M9 4v16 M5 8h2 M5 12h2 M5 16h2'
 ,tasks:'M3 4h18v16H3z M3 9h18 M7 17v-4 M12 17v-6 M17 17v-3'
 ,code:'m8 6-6 6 6 6 M16 6l6 6-6 6 M14 3l-4 18'
 ,performance:'M3 19a10 10 0 1 1 18 0 M12 13l5-5 M5 15h2 M7 7l2 2 M12 4v3 M17 15h2 M10 17h4'
 ,accessibility:'M12 6a2 2 0 1 0 0-4 2 2 0 0 0 0 4 M4 9l8 2 8-2 M12 11v5 M8 22l4-6 4 6'
 ,volume:'M11 5 6 9H2v6h4l5 4V5Z M15.5 8.5a5 5 0 0 1 0 7 M18.5 5.5a9 9 0 0 1 0 13'
 ,mute:'M11 5 6 9H2v6h4l5 4V5Z M22 9l-6 6 M16 9l6 6'
 ,folder:'M3 6h6l2 2h10v11H3V6Z'
 ,archive:'M4 4h16v4H4z M5 8v12h14V8 M10 12h4'
 ,command:'M18 3a3 3 0 0 0-3 3v12a3 3 0 0 0 3 3 3 3 0 0 0 3-3 3 3 0 0 0-3-3H6a3 3 0 0 0-3 3 3 3 0 0 0 3 3 3 3 0 0 0 3-3V6a3 3 0 0 0-3-3 3 3 0 0 0-3 3 3 3 0 0 0 3 3h12a3 3 0 0 0 3-3 3 3 0 0 0-3-3Z'
 ,update:'M21 12a9 9 0 0 0-15.5-6.3L3 8 M3 3v5h5 M3 12a9 9 0 0 0 15.5 6.3L21 16 M21 21v-5h-5'
 ,plugin:'M12 2v4 M8 6h8v5a4 4 0 0 1-8 0V6Z M12 15v7'
 };
</script>
<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={paths[name]??paths.globe}/></svg>
