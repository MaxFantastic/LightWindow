<script lang="ts">
  import { cubicOut } from 'svelte/easing';
  import { browser, send, type Tab } from './bridge';
  import Icon from './Icon.svelte';

  let { plugin, tabs, active, vertical, brandIcon, reduced }: {
    plugin: string; tabs: Tab[]; active?: number; vertical: boolean; brandIcon: string; reduced: boolean;
  } = $props();

  let list: HTMLDivElement;
  let press: { id: number; pointer: number; x: number; y: number } | undefined;
  let suppressClick = false;
  let dragging = $state<number>();
  let placement = $state<{ target: number; after: boolean }>();
  let brokenFavicons = $state<Record<number, string>>({});

  function request(method: string, params: Record<string, unknown>) {
    void browser.request(method, params).catch(error => {
      window.dispatchEvent(new CustomEvent('browser-error', { detail: error.message }));
    });
  }

  function revealActive(node: HTMLElement, selected: boolean) {
    const reveal = (selected: boolean) => {
      if (selected) node.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    };
    reveal(selected);
    return { update: reveal };
  }

  function tabReveal(node: HTMLElement, { disabled }: { disabled: boolean }) {
    const width = node.offsetWidth;
    return {
      duration: disabled ? 0 : 160,
      easing: cubicOut,
      css: (t: number) => vertical
        ? `opacity:${t};transform:translateX(${(1-t)*8}px)`
        : `width:${width*t}px;min-width:0;max-width:${width}px;opacity:${t};overflow:hidden;transform:translateX(${(1-t)*8}px)`
    };
  }

  function pressTab(event: PointerEvent, tab: Tab) {
    if (event.button !== 0 || !event.isPrimary || event.pointerType === 'touch') return;
    press = { id: tab.id, pointer: event.pointerId, x: event.clientX, y: event.clientY };
    suppressClick = false;
    if (event.isTrusted) (event.currentTarget as HTMLButtonElement).setPointerCapture(event.pointerId);
  }

  function clearDrag() {
    press = undefined;
    dragging = undefined;
    placement = undefined;
  }

  function dropPosition(x: number, y: number) {
    const element = document.elementFromPoint(x, y)?.closest<HTMLElement>('.tab[data-tab-id]');
    if (!element || !list.contains(element)) return undefined;
    const source = tabs.find(tab => tab.id === dragging);
    const target = tabs.find(tab => tab.id === Number(element.dataset.tabId));
    if (!source || !target || source.id === target.id || !!source.pinned !== !!target.pinned) return undefined;
    const rect = element.getBoundingClientRect();
    return {
      target: target.id,
      after: vertical ? y >= rect.top + rect.height / 2 : x >= rect.left + rect.width / 2
    };
  }

  function moveTab(event: PointerEvent) {
    if (!press || event.pointerId !== press.pointer) return;
    const { clientX, clientY } = event;
    if (dragging === undefined) {
      if (Math.hypot(clientX - press.x, clientY - press.y) < 6) return;
      dragging = press.id;
      suppressClick = true;
    }
    event.preventDefault();
    const rect = list.getBoundingClientRect();
    if (clientX >= rect.left && clientX <= rect.right && clientY >= rect.top && clientY <= rect.bottom) {
      const offset = vertical ? clientY - rect.top : clientX - rect.left;
      const span = vertical ? rect.height : rect.width;
      const step = offset < 24 ? -16 : offset > span - 24 ? 16 : 0;
      if (step) list.scrollBy(vertical ? { top: step } : { left: step });
    }
    placement = dropPosition(clientX, clientY);
  }

  function releaseTab(event: PointerEvent) {
    if (!press || event.pointerId !== press.pointer) return;
    if (dragging !== undefined) {
      const position = dropPosition(event.clientX, event.clientY);
      if (position) request('host.tabs.move', { id: dragging, ...position });
    }
    clearDrag();
  }
</script>

<div class="tab-strip" data-tab-bar-plugin={plugin}>
  {#if vertical}
    <div class="vertical-tabs-heading">
      <span>标签页</span>
      <button class="plain" aria-label="恢复水平标签页" title="恢复水平标签页"
        onclick={() => request('host.tools.setVerticalTabs', { enabled: false })}><Icon name="vertical" size={17}/></button>
    </div>
  {/if}
  <div class="tabs" bind:this={list} role="tablist" aria-label="浏览标签" aria-orientation={vertical ? 'vertical' : 'horizontal'}>
    {#each tabs as tab (tab.id)}
      {@const title = tab.title || '新标签页'}
      <div use:revealActive={tab.id === active} class:active={tab.id === active}
        class:pinned={tab.pinned} class:dragging={tab.id === dragging}
        class:insert-before={placement?.target === tab.id && !placement.after}
        class:insert-after={placement?.target === tab.id && placement.after}
        class="tab" role="presentation" data-tab-id={tab.id}
        transition:tabReveal={{ disabled: reduced }}
        oncontextmenu={event => {
          event.preventDefault();
          request('host.tabs.showMenu', { id: tab.id });
        }}>
        <button role="tab" aria-label={title} aria-selected={tab.id === active}
          title={tab.url === 'about:blank' ? '新标签页' : tab.url ?? title} class="tab-select"
          onpointerdown={event => pressTab(event, tab)} onpointermove={moveTab}
          onpointerup={releaseTab} onpointercancel={clearDrag} onlostpointercapture={clearDrag}
          onmousedown={event => { if (event.button === 1) event.preventDefault(); }}
          onauxclick={event => {
            if (event.button === 1) {
              event.preventDefault();
              send('close_tab', { id: tab.id });
            }
          }}
          onclick={event => {
            if (!suppressClick || event.detail === 0) send('activate_tab', { id: tab.id });
            suppressClick = false;
          }}>
          <span class:spinning={tab.loading} class:asleep={tab.sleeping} class="tab-icon">
            {#if tab.url === 'about:blank' && !tab.loading}
              <img src={brandIcon} alt="" width="15" height="15"/>
            {:else if !tab.loading && tab.favicon && brokenFavicons[tab.id] !== tab.favicon}
              <img class="tab-favicon" src={tab.favicon} alt="" width="15" height="15"
                onerror={() => { brokenFavicons = { ...brokenFavicons, [tab.id]: tab.favicon ?? '' }; }}/>
            {:else}
              <Icon name={tab.loading ? 'refresh' : 'globe'} size={15}/>
            {/if}
          </span>
          <span class="tab-title">{title}</span>
        </button>
        {#if tab.audible || tab.muted}
          <button type="button" class="tab-audio" class:muted={tab.muted}
            aria-label={tab.muted ? `取消静音 ${title}` : `静音 ${title}`}
            title={tab.muted ? '取消静音' : '静音标签'}
            onclick={event => {
              event.stopPropagation();
              request('host.tabs.setMuted', { id: tab.id, muted: !tab.muted });
            }}><Icon name={tab.muted ? 'mute' : 'volume'} size={13}/></button>
        {/if}
        <button class="tab-pin" aria-pressed={!!tab.pinned} aria-label={`固定标签 ${title}`}
          title={tab.pinned ? '取消固定' : '固定标签'}
          onclick={() => request('host.tabs.setPinned', { id: tab.id, pinned: !tab.pinned })}><Icon name="pin" size={13}/></button>
        <button class="tab-close" aria-label={`关闭标签 ${title}`}
          onclick={() => send('close_tab', { id: tab.id })}><Icon name="close" size={14}/></button>
      </div>
    {/each}
  </div>
  <button class="new-tab" aria-label="新建标签" title="新建标签 Ctrl+T" onclick={() => send('new_tab')}>
    <Icon name="plus" size={18}/>{#if vertical}<span>新建标签</span>{/if}
  </button>
</div>
