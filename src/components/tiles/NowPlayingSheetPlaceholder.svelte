<script lang="ts">
  import { t } from '$lib/i18n/index.svelte';
  import type { TileIndex } from '$lib/motion/spring';

  export type RepeatMode = 'off' | 'all' | 'one';
  type LayoutTier = 'wide' | 'medium' | 'compact';

  interface Props {
    activeTile: TileIndex;
    isPlaying: boolean;
    isShuffled: boolean;
    repeatMode: RepeatMode;
    onTogglePlay: () => void;
    onToggleShuffle: () => void;
    onCycleRepeat: () => void;
    onExpand: () => void;
    onCollapse: () => void;
    onDragStart: (event: PointerEvent) => void;
    registerHorizontalStepper?: (fn: (delta: -1 | 1) => void) => void;
  }

  let {
    activeTile,
    isPlaying,
    isShuffled,
    repeatMode,
    onTogglePlay,
    onToggleShuffle,
    onCycleRepeat,
    onExpand,
    onCollapse,
    onDragStart,
    registerHorizontalStepper,
  }: Props = $props();

  let lyricsOpen = $state(false);
  let queueOpen = $state(false);
  let demoPosition = $state(38);

  let bodyEl = $state<HTMLElement | null>(null);
  let bodyWidth = $state(1140);

  const layoutTier = $derived<LayoutTier>(
    bodyWidth >= 1020 ? 'wide' : bodyWidth >= 680 ? 'medium' : 'compact',
  );

  const repeatLabel = $derived(
    repeatMode === 'one'
      ? t('player.repeatOne')
      : repeatMode === 'all'
        ? t('player.repeatAll')
        : t('player.repeatOff'),
  );

  $effect(() => {
    if (layoutTier !== 'wide' && lyricsOpen && queueOpen) {
      queueOpen = false;
    }
  });

  $effect(() => {
    const el = bodyEl;
    if (!el || typeof ResizeObserver === 'undefined') return;

    const update = (): void => {
      bodyWidth = el.clientWidth;
    };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(el);
    return () => observer.disconnect();
  });

  function toggleLyrics(): void {
    if (layoutTier === 'wide') {
      lyricsOpen = !lyricsOpen;
    } else if (lyricsOpen) {
      lyricsOpen = false;
    } else {
      lyricsOpen = true;
      queueOpen = false;
    }
  }

  function toggleQueue(): void {
    if (layoutTier === 'wide') {
      queueOpen = !queueOpen;
    } else if (queueOpen) {
      queueOpen = false;
    } else {
      queueOpen = true;
      lyricsOpen = false;
    }
  }

  function stepHorizontalPanel(direction: -1 | 1): void {
    if (direction === -1) {
      if (queueOpen && !lyricsOpen) {
        queueOpen = false;
      } else {
        lyricsOpen = true;
        if (layoutTier !== 'wide') {
          queueOpen = false;
        }
      }
      return;
    }

    if (lyricsOpen && !queueOpen) {
      lyricsOpen = false;
    } else {
      queueOpen = true;
      if (layoutTier !== 'wide') {
        lyricsOpen = false;
      }
    }
  }

  $effect(() => {
    registerHorizontalStepper?.(stepHorizontalPanel);
  });

  const activeSinglePanel = $derived<'lyrics' | 'queue' | null>(
    lyricsOpen ? 'lyrics' : queueOpen ? 'queue' : null,
  );

  const demoQueueItems = Array.from({ length: 16 }, (_, idx) => idx + 1);

  function handleBarClick(event: MouseEvent): void {
    const target = event.target as HTMLElement | null;
    if (target?.closest('[data-no-expand]')) {
      return;
    }
    if (activeTile === 0) {
      onExpand();
    }
  }

  function handleBarKeydown(event: KeyboardEvent): void {
    if (event.target !== event.currentTarget) {
      return;
    }
    if (activeTile === 0 && (event.key === 'Enter' || event.key === ' ')) {
      event.preventDefault();
      onExpand();
    }
  }
</script>

<section
  class="morph-sheet fixed inset-0 z-30 flex flex-col overflow-hidden"
  aria-label={activeTile === 1 ? t('nowPlaying.title') : t('player.expand')}
>
  <!-- Compact Full-Width Docked Glass Bar (visible at --p = 0) -->
  <div
    class={[
      'compact-bar absolute inset-x-0 top-0 z-20 flex cursor-grab items-center justify-between gap-4 px-5 active:cursor-grabbing',
      activeTile === 1 && 'pointer-events-none',
    ]}
    role="button"
    tabindex={activeTile === 0 ? 0 : -1}
    inert={activeTile === 1}
    aria-label={t('player.expand')}
    onclick={handleBarClick}
    onkeydown={handleBarKeydown}
    onpointerdown={onDragStart}
  >
    <!-- Track info & mini cover -->
    <div class="flex min-w-0 flex-1 items-center gap-3.5">
      <div
        class="relative flex h-12 w-12 shrink-0 items-center justify-center overflow-hidden rounded-xl shadow-md"
        style="background: linear-gradient(135deg, var(--accent), color-mix(in srgb, var(--accent) 40%, #1e1b4b)); border: 1px solid var(--border-glass-strong);"
      >
        <svg viewBox="0 0 24 24" class="h-5 w-5 fill-white/90" aria-hidden="true">
          <path
            d="M9 18V5l12-2v13"
            stroke="currentColor"
            stroke-width="1.8"
            fill="none"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
          <circle cx="6" cy="18" r="3" />
          <circle cx="18" cy="16" r="3" />
        </svg>
      </div>

      <div class="min-w-0">
        <div class="truncate text-sm font-semibold" style="color: var(--text-primary);">
          {t('player.demoTitle')}
        </div>
        <div class="truncate text-xs" style="color: var(--text-secondary);">
          {t('player.demoArtist')}
        </div>
      </div>
    </div>

    <!-- Center transport controls (Shuffle · Prev · Play/Pause · Next · Repeat) -->
    <div class="flex items-center gap-1.5" data-no-expand data-no-drag>
      <button
        type="button"
        class={[
          'transport-toggle flex h-9 w-9 cursor-pointer items-center justify-center rounded-full',
          isShuffled && 'is-active',
        ]}
        aria-label={t('player.shuffle')}
        aria-pressed={isShuffled}
        title={t('player.shuffle')}
        onclick={onToggleShuffle}
      >
        {@render shuffleIcon('h-4 w-4')}
      </button>

      <button
        type="button"
        class="btn-ghost flex h-9 w-9 cursor-pointer items-center justify-center rounded-full"
        aria-label={t('player.previous')}
        title={t('player.previous')}
      >
        <svg viewBox="0 0 24 24" class="h-4.5 w-4.5 fill-current" aria-hidden="true">
          <path d="M6 6h2v12H6zm3.5 6 8.5 6V6z" />
        </svg>
      </button>

      <button
        type="button"
        class="btn-accent flex h-10 w-10 cursor-pointer items-center justify-center rounded-full"
        aria-label={isPlaying ? t('player.pause') : t('player.play')}
        title={isPlaying ? t('player.pause') : t('player.play')}
        onclick={onTogglePlay}
      >
        {#if isPlaying}
          <svg viewBox="0 0 24 24" class="h-4.5 w-4.5 fill-current" aria-hidden="true">
            <rect x="6.5" y="5" width="3.8" height="14" rx="1.2" />
            <rect x="13.7" y="5" width="3.8" height="14" rx="1.2" />
          </svg>
        {:else}
          <svg viewBox="0 0 24 24" class="h-4.5 w-4.5 translate-x-0.5 fill-current" aria-hidden="true">
            <path d="M7 5.2 19.2 12 7 18.8V5.2Z" />
          </svg>
        {/if}
      </button>

      <button
        type="button"
        class="btn-ghost flex h-9 w-9 cursor-pointer items-center justify-center rounded-full"
        aria-label={t('player.next')}
        title={t('player.next')}
      >
        <svg viewBox="0 0 24 24" class="h-4.5 w-4.5 fill-current" aria-hidden="true">
          <path d="M16 6h2v12h-2zM6 18l8.5-6L6 6z" />
        </svg>
      </button>

      <button
        type="button"
        class={[
          'transport-toggle flex h-9 w-9 cursor-pointer items-center justify-center rounded-full',
          repeatMode !== 'off' && 'is-active',
        ]}
        aria-label={repeatLabel}
        aria-pressed={repeatMode !== 'off'}
        title={repeatLabel}
        onclick={onCycleRepeat}
      >
        {@render repeatIcon(repeatMode, 'h-4 w-4')}
      </button>
    </div>

    <!-- Right side: clean expand arrow only (no hint text) -->
    <div class="flex flex-1 items-center justify-end" data-no-expand data-no-drag>
      <button
        type="button"
        class="btn-pill flex h-8 w-8 cursor-pointer items-center justify-center rounded-full"
        aria-label={t('player.expand')}
        title={t('player.expand')}
        onclick={onExpand}
      >
        <svg viewBox="0 0 24 24" class="h-4 w-4 stroke-current" stroke-width="2" fill="none">
          <path d="m18 15-6-6-6 6" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>
    </div>
  </div>

  <!-- Full-Screen Now Playing Surface -->
  <div
    class={[
      'expanded-surface relative flex h-full w-full cursor-grab flex-col px-6 pb-6 active:cursor-grabbing',
      activeTile === 0 && 'pointer-events-none',
    ]}
    inert={activeTile === 0}
    onpointerdown={onDragStart}
    role="presentation"
  >
    <!-- Soft static ambient accent glow -->
    <div
      class="pointer-events-none absolute left-1/2 top-1/3 h-96 w-96 -translate-x-1/2 -translate-y-1/2 rounded-full"
      style="background: radial-gradient(circle, var(--accent-soft) 0%, transparent 68%);"
    ></div>

    <!-- Top Drag / Collapse Zone -->
    <div class="relative z-10 flex shrink-0 items-center justify-between py-2">
      <div class="w-12"></div>

      <button
        type="button"
        data-drag-handle
        class="btn-ghost group flex cursor-grab flex-col items-center gap-1.5 rounded-2xl px-10 py-2 active:cursor-grabbing"
        aria-label={t('player.collapse')}
        title={t('player.collapse')}
        onclick={onCollapse}
      >
        <span
          class="h-1.5 w-14 rounded-full transition-all duration-200 group-hover:w-18"
          style="background: var(--border-glass-strong);"
        ></span>
      </button>

      <div class="flex w-12 justify-end" data-no-drag>
        <button
          type="button"
          class="btn-pill flex h-8 w-8 cursor-pointer items-center justify-center rounded-full"
          aria-label={t('player.collapse')}
          title={t('player.collapse')}
          onclick={onCollapse}
        >
          <svg viewBox="0 0 24 24" class="h-4 w-4 stroke-current" stroke-width="2" fill="none">
            <path d="m6 9 6 6 6-6" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
      </div>
    </div>

    <!-- 3-Tier Adaptive Now Playing Body -->
    <div bind:this={bodyEl} class="relative z-10 mx-auto min-h-0 w-full max-w-7xl flex-1">
      {#if layoutTier === 'wide'}
        <div
          class="grid h-full w-full items-center gap-6"
          style="grid-template-columns: minmax(250px, 1fr) minmax(320px, 400px) minmax(250px, 1fr);"
        >
          <!-- Left Column: Lyrics -->
          <div class="flex h-full min-h-0 items-center justify-end">
            <aside
              data-no-drag
              data-panel-scroll
              class={[
                'side-panel side-panel-left glass-scroll flex h-[78%] w-full max-w-md cursor-default flex-col gap-4 overflow-y-auto rounded-[22px] p-6',
                lyricsOpen && 'is-visible',
              ]}
              aria-hidden={!lyricsOpen}
              inert={!lyricsOpen}
            >
              {@render lyricsPanelContent(false)}
            </aside>
          </div>

          <!-- Center Column: Always Centered Artwork + Controls -->
          <div class="flex w-full flex-col items-center">
            {@render artworkBlock()}
            {@render playerControlsBlock()}
          </div>

          <!-- Right Column: Queue -->
          <div class="flex h-full min-h-0 items-center justify-start">
            <aside
              data-no-drag
              data-panel-scroll
              class={[
                'side-panel side-panel-right glass-scroll flex h-[78%] w-full max-w-md cursor-default flex-col gap-4 overflow-y-auto rounded-[22px] p-6',
                queueOpen && 'is-visible',
              ]}
              aria-hidden={!queueOpen}
              inert={!queueOpen}
            >
              {@render queuePanelContent(false)}
            </aside>
          </div>
        </div>
      {:else if layoutTier === 'medium'}
        <div class="flex h-full w-full items-center justify-center gap-8">
          <div class="flex w-full max-w-sm shrink-0 flex-col items-center">
            {@render artworkBlock()}
            {@render playerControlsBlock()}
          </div>

          {#if activeSinglePanel}
            <aside
              data-no-drag
              data-panel-scroll
              class="glass-scroll flex h-[78%] w-full max-w-md cursor-default flex-col gap-4 overflow-y-auto rounded-[22px] p-6"
              style="background: var(--surface-glass); border: 1px solid var(--border-glass); box-shadow: var(--shadow-card);"
            >
              {#if activeSinglePanel === 'lyrics'}
                {@render lyricsPanelContent(false)}
              {:else}
                {@render queuePanelContent(false)}
              {/if}
            </aside>
          {/if}
        </div>
      {:else}
        <div class="mx-auto flex h-full w-full max-w-md flex-col items-center justify-between gap-4">
          <div class="flex min-h-0 w-full flex-1 items-center justify-center">
            {#if activeSinglePanel}
              <aside
                data-no-drag
                data-panel-scroll
                class="glass-scroll flex h-full w-full cursor-default flex-col gap-4 overflow-y-auto rounded-[22px] p-5"
                style="background: var(--surface-glass); border: 1px solid var(--border-glass); box-shadow: var(--shadow-card);"
              >
                {#if activeSinglePanel === 'lyrics'}
                  {@render lyricsPanelContent(true)}
                {:else}
                  {@render queuePanelContent(true)}
                {/if}
              </aside>
            {:else}
              {@render artworkBlock()}
            {/if}
          </div>

          <div class="w-full shrink-0">
            {@render playerControlsBlock()}
          </div>
        </div>
      {/if}
    </div>
  </div>
</section>

{#snippet lyricsPanelContent(compact: boolean)}
  <div>
    <h3 class="text-sm font-semibold" style="color: var(--text-primary);">
      {t('nowPlaying.lyricsPlaceholderTitle')}
    </h3>
    <p class="mt-1 text-xs leading-relaxed" style="color: var(--text-secondary);">
      {t('nowPlaying.lyricsPlaceholderBody')}
    </p>
  </div>
  <div
    class={[
      'flex flex-col font-semibold leading-snug',
      compact ? 'mt-1 gap-3.5 text-base' : 'mt-2 gap-4 text-lg',
    ]}
  >
    <p style="color: var(--text-muted);">{t('nowPlaying.demoLyric1')}</p>
    <p style="color: var(--text-primary);">{t('nowPlaying.demoLyric2')}</p>
    <p style="color: var(--text-muted);">{t('nowPlaying.demoLyric3')}</p>
    <p style="color: var(--text-muted);">{t('nowPlaying.demoLyric1')}</p>
    <p style="color: var(--text-muted);">{t('nowPlaying.demoLyric3')}</p>
  </div>
{/snippet}

{#snippet queuePanelContent(compact: boolean)}
  <div>
    <h3 class="text-sm font-semibold" style="color: var(--text-primary);">
      {t('nowPlaying.queuePlaceholderTitle')}
    </h3>
    <p class="mt-1 text-xs leading-relaxed" style="color: var(--text-secondary);">
      {t('nowPlaying.queuePlaceholderBody')}
    </p>
  </div>
  <ul class="m-0 flex list-none flex-col gap-2 p-0">
    {#each demoQueueItems as idx (idx)}
      <li>
        <button
          type="button"
          class={[
            'btn-pill flex w-full cursor-pointer items-center justify-between rounded-xl px-3.5 text-xs',
            compact ? 'py-2' : 'py-2.5',
          ]}
        >
          <span>{t('nowPlaying.queueItem', { index: idx })}</span>
          <span class="font-mono" style="color: var(--text-muted);">3:{10 + idx}</span>
        </button>
      </li>
    {/each}
  </ul>
{/snippet}

{#snippet shuffleIcon(sizeClass: string)}
  <svg
    viewBox="0 0 24 24"
    class={`${sizeClass} stroke-current`}
    stroke-width="1.9"
    fill="none"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <polyline points="16 3 21 3 21 8" />
    <line x1="4" y1="20" x2="21" y2="3" />
    <polyline points="21 16 21 21 16 21" />
    <line x1="15" y1="15" x2="21" y2="21" />
    <line x1="4" y1="4" x2="9" y2="9" />
  </svg>
{/snippet}

{#snippet repeatIcon(mode: RepeatMode, sizeClass: string)}
  <svg
    viewBox="0 0 24 24"
    class={`${sizeClass} stroke-current`}
    stroke-width="1.9"
    fill="none"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <polyline points="17 2 21 6 17 10" />
    <path d="M3 11V9a4 4 0 0 1 4-4h14" />
    <polyline points="7 22 3 18 7 14" />
    <path d="M21 13v2a4 4 0 0 1-4 4H3" />
    {#if mode === 'one'}
      <path d="M11 10.5 12.4 9.5v5" stroke-width="2.1" />
    {/if}
  </svg>
{/snippet}

{#snippet artworkBlock()}
  <div
    class="artwork-card relative flex aspect-square w-56 items-center justify-center overflow-hidden rounded-[26px] shadow-2xl sm:w-68"
    style="background: linear-gradient(145deg, var(--accent), color-mix(in srgb, var(--accent) 32%, #0f172a)); border: 1px solid var(--border-glass-strong);"
  >
    <div
      class="absolute inset-0 opacity-30"
      style="background: radial-gradient(circle at 25% 20%, rgba(255,255,255,0.65), transparent 55%);"
    ></div>
    <svg viewBox="0 0 24 24" class="relative h-18 w-18 text-white/90" aria-hidden="true">
      <path
        d="M9 18V5l12-2v13"
        stroke="currentColor"
        stroke-width="1.5"
        fill="none"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <circle cx="6" cy="18" r="3" fill="currentColor" />
      <circle cx="18" cy="16" r="3" fill="currentColor" />
    </svg>
  </div>
{/snippet}

{#snippet playerControlsBlock()}
  <div class="mt-5 w-full text-center">
    <h2 class="truncate text-xl font-semibold tracking-tight" style="color: var(--text-primary);">
      {t('player.demoTitle')}
    </h2>
    <p class="mt-1 truncate text-sm" style="color: var(--text-secondary);">
      {t('player.demoArtist')}
    </p>
  </div>

  <!-- Scrubber preview -->
  <div class="mt-4 w-full cursor-default" data-no-drag>
    <input
      type="range"
      min="0"
      max="100"
      bind:value={demoPosition}
      aria-label={t('nowPlaying.title')}
      class="w-full cursor-pointer accent-[var(--accent)]"
    />
    <div
      class="mt-1 flex justify-between text-[11px] font-mono"
      style="color: var(--text-muted);"
    >
      <span>1:24</span>
      <span>3:42</span>
    </div>
  </div>

  <!-- Primary Transport: Shuffle · Prev · Play/Pause · Next · Repeat -->
  <div class="mt-3 flex cursor-default items-center justify-center gap-3.5" data-no-drag>
    <button
      type="button"
      class={[
        'transport-toggle flex h-10 w-10 cursor-pointer items-center justify-center rounded-full',
        isShuffled && 'is-active',
      ]}
      aria-label={t('player.shuffle')}
      aria-pressed={isShuffled}
      title={t('player.shuffle')}
      onclick={onToggleShuffle}
    >
      {@render shuffleIcon('h-4.5 w-4.5')}
    </button>

    <button
      type="button"
      class="btn-pill flex h-11 w-11 cursor-pointer items-center justify-center rounded-full"
      aria-label={t('player.previous')}
      title={t('player.previous')}
    >
      <svg viewBox="0 0 24 24" class="h-5 w-5 fill-current" aria-hidden="true">
        <path d="M6 6h2v12H6zm3.5 6 8.5 6V6z" />
      </svg>
    </button>

    <button
      type="button"
      class="btn-accent flex h-14 w-14 cursor-pointer items-center justify-center rounded-full shadow-lg"
      aria-label={isPlaying ? t('player.pause') : t('player.play')}
      title={isPlaying ? t('player.pause') : t('player.play')}
      onclick={onTogglePlay}
    >
      {#if isPlaying}
        <svg viewBox="0 0 24 24" class="h-6 w-6 fill-current" aria-hidden="true">
          <rect x="6.5" y="5" width="3.8" height="14" rx="1.2" />
          <rect x="13.7" y="5" width="3.8" height="14" rx="1.2" />
        </svg>
      {:else}
        <svg viewBox="0 0 24 24" class="h-6 w-6 translate-x-0.5 fill-current" aria-hidden="true">
          <path d="M7 5.2 19.2 12 7 18.8V5.2Z" />
        </svg>
      {/if}
    </button>

    <button
      type="button"
      class="btn-pill flex h-11 w-11 cursor-pointer items-center justify-center rounded-full"
      aria-label={t('player.next')}
      title={t('player.next')}
    >
      <svg viewBox="0 0 24 24" class="h-5 w-5 fill-current" aria-hidden="true">
        <path d="M16 6h2v12h-2zM6 18l8.5-6L6 6z" />
      </svg>
    </button>

    <button
      type="button"
      class={[
        'transport-toggle flex h-10 w-10 cursor-pointer items-center justify-center rounded-full',
        repeatMode !== 'off' && 'is-active',
      ]}
      aria-label={repeatLabel}
      aria-pressed={repeatMode !== 'off'}
      title={repeatLabel}
      onclick={onCycleRepeat}
    >
      {@render repeatIcon(repeatMode, 'h-4.5 w-4.5')}
    </button>
  </div>

  <!-- Lyrics (Left) & Queue (Right) Toggles (clean, no hint text) -->
  <div class="mt-5 flex cursor-default items-center justify-center gap-2.5" data-no-drag>
    <button
      type="button"
      class={[
        'btn-pill flex cursor-pointer items-center gap-1.5 rounded-full px-4 py-1.5 text-xs font-medium',
        lyricsOpen && 'is-active',
      ]}
      aria-pressed={lyricsOpen}
      onclick={toggleLyrics}
    >
      <svg viewBox="0 0 24 24" class="h-3.5 w-3.5 stroke-current" stroke-width="2" fill="none">
        <path d="m15 18-6-6 6-6" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
      {t('nowPlaying.lyrics')}
    </button>

    <button
      type="button"
      class={[
        'btn-pill flex cursor-pointer items-center gap-1.5 rounded-full px-4 py-1.5 text-xs font-medium',
        queueOpen && 'is-active',
      ]}
      aria-pressed={queueOpen}
      onclick={toggleQueue}
    >
      {t('nowPlaying.queue')}
      <svg viewBox="0 0 24 24" class="h-3.5 w-3.5 stroke-current" stroke-width="2" fill="none">
        <path d="m9 18 6-6-6-6" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </button>
  </div>
{/snippet}

<style>
  .morph-sheet {
    transform: translate3d(0, calc((1 - var(--p, 0)) * (100% - var(--bar-h))), 0);
    background: var(--surface-sheet);
    border-top: 1px solid var(--border-top-highlight);
    box-shadow: var(--shadow-sheet);
    contain: layout style paint;
  }

  .compact-bar {
    height: var(--bar-h);
    opacity: clamp(0, calc(1 - var(--p-clamped, 0) * 3.8), 1);
  }

  .expanded-surface {
    padding-top: calc(var(--titlebar-h) + 4px);
    opacity: clamp(0, calc((var(--p-clamped, 0) - 0.14) / 0.62), 1);
  }

  .artwork-card {
    transform: scale(calc(0.78 + var(--p-clamped, 0) * 0.22));
  }

  :global(.tile-shell.is-animating) .morph-sheet {
    will-change: transform;
  }

  :global(.tile-shell.is-animating) .compact-bar,
  :global(.tile-shell.is-animating) .expanded-surface {
    will-change: opacity;
  }

  :global(.tile-shell.is-animating) .artwork-card {
    will-change: transform;
  }

  .side-panel {
    background: var(--surface-glass);
    border: 1px solid var(--border-glass);
    box-shadow: var(--shadow-card);
    opacity: 0;
    pointer-events: none;
    transition:
      opacity 240ms cubic-bezier(0.22, 1, 0.36, 1),
      transform 260ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .side-panel-left {
    transform: translate3d(-22px, 0, 0);
  }

  .side-panel-right {
    transform: translate3d(22px, 0, 0);
  }

  .side-panel.is-visible {
    opacity: 1;
    pointer-events: auto;
    transform: translate3d(0, 0, 0);
  }
</style>
