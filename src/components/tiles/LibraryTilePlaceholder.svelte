<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '$lib/i18n/index.svelte';
  import { buildPaginationTokens, parseJumpPage } from '$lib/pagination/pages';

  type LibrarySection =
    | 'artists'
    | 'albums'
    | 'tracks'
    | 'genres'
    | 'years'
    | 'playlists'
    | 'folders';

  interface Props {
    settingsOpen: boolean;
    onToggleSettings: () => void;
    registerPageStepper?: (fn: (delta: -1 | 1) => void) => void;
  }

  let { settingsOpen, onToggleSettings, registerPageStepper }: Props = $props();

  let activeSection = $state<LibrarySection>('artists');
  let searchQuery = $state('');
  let currentPage = $state(0);

  let jumpOpen = $state(false);
  let jumpInput = $state('');
  let jumpInputEl = $state<HTMLInputElement | null>(null);

  let viewportEl = $state<HTMLElement | null>(null);
  let contentStageEl = $state<HTMLElement | null>(null);
  let headingEl = $state<HTMLElement | null>(null);
  let viewportWidth = $state(1100);
  let viewportHeight = $state(520);

  let activeContentAnim: Animation | null = null;
  let activeHeadingAnim: Animation | null = null;

  const navTabs: readonly {
    id: LibrarySection;
    labelKey:
      | 'nav.artists'
      | 'nav.albums'
      | 'nav.tracks'
      | 'nav.genres'
      | 'nav.years'
      | 'nav.playlists'
      | 'nav.folders';
  }[] = [
    { id: 'artists', labelKey: 'nav.artists' },
    { id: 'albums', labelKey: 'nav.albums' },
    { id: 'tracks', labelKey: 'nav.tracks' },
    { id: 'genres', labelKey: 'nav.genres' },
    { id: 'years', labelKey: 'nav.years' },
    { id: 'playlists', labelKey: 'nav.playlists' },
    { id: 'folders', labelKey: 'nav.folders' },
  ];

  // Precomputed static colors (zero per-frame color-mix gradient recomputation on hover)
  const largeDemoItems = Array.from({ length: 220 }, (_, i) => {
    const hue = (i * 29 + 205) % 360;
    const hue2 = (hue + 44) % 360;
    return {
      index: i + 1,
      albums: ((i * 3) % 7) + 2,
      tracks: ((i * 11) % 48) + 12,
      gradient: `linear-gradient(135deg, hsl(${hue} 70% 50%), hsl(${hue2} 62% 38%))`,
    };
  });

  const folderDemoItems = largeDemoItems.slice(0, 18);

  const baseItems = $derived(activeSection === 'folders' ? folderDemoItems : largeDemoItems);
  const normalizedQuery = $derived(searchQuery.trim().toLocaleLowerCase());
  const isSearchActive = $derived(normalizedQuery.length > 0);

  const activeItems = $derived.by(() => {
    if (!isSearchActive) {
      return baseItems;
    }
    const tokens = normalizedQuery.split(/\s+/).filter((token) => token.length > 0);
    return baseItems.filter((item) => {
      // Match strictly against entity title/tags, never item counts (albums/tracks numbers).
      const title = itemTitle(item.index).toLocaleLowerCase();
      return tokens.every((token) => title.includes(token));
    });
  });

  const isListLayout = $derived(activeSection === 'folders' || activeSection === 'tracks');

  const gridColumns = $derived.by(() => {
    if (viewportWidth >= 1120) return 6;
    if (viewportWidth >= 900) return 5;
    if (viewportWidth >= 700) return 4;
    if (viewportWidth >= 520) return 3;
    return 2;
  });

  const gridRows = $derived(Math.max(1, Math.floor((viewportHeight + 12) / 168)));
  const listRows = $derived(Math.max(3, Math.floor((viewportHeight + 8) / 64)));

  const itemsPerPage = $derived(isListLayout ? listRows : gridColumns * gridRows);
  const totalPages = $derived(Math.max(1, Math.ceil(activeItems.length / itemsPerPage)));
  const useDotPagination = $derived(totalPages < 6);
  const canJump = $derived(totalPages > 10);

  const pageTokens = $derived(buildPaginationTokens(currentPage + 1, totalPages));

  // Render strictly the single active page (8–18 DOM nodes max; zero 15,000px flex layers!)
  const visibleItems = $derived.by(() => {
    const clampedPage = Math.max(0, Math.min(totalPages - 1, currentPage));
    const start = clampedPage * itemsPerPage;
    return activeItems.slice(start, start + itemsPerPage);
  });

  const dotIndices = $derived(Array.from({ length: totalPages }, (_, i) => i));

  $effect(() => {
    void normalizedQuery;
    currentPage = 0;
  });

  $effect(() => {
    if (currentPage >= totalPages) {
      currentPage = Math.max(0, totalPages - 1);
    }
  });

  $effect(() => {
    if (jumpOpen && jumpInputEl) {
      jumpInputEl.focus();
      jumpInputEl.select();
    }
  });

  function prefersReducedMotion(): boolean {
    return (
      typeof window !== 'undefined' &&
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    );
  }

  /**
   * Pure 100% invisible (opacity: 0) -> 100% visible (opacity: 1) reveal over 200ms
   * using Web Animations API without destroying/rebuilding the container DOM.
   */
  function playTabFadeIn(): void {
    if (prefersReducedMotion()) return;

    activeContentAnim?.cancel();
    activeHeadingAnim?.cancel();

    const timing: KeyframeAnimationOptions = {
      duration: 200,
      easing: 'cubic-bezier(0.25, 0.1, 0.25, 1)',
    };

    if (contentStageEl) {
      const anim = contentStageEl.animate([{ opacity: 0 }, { opacity: 1 }], timing);
      activeContentAnim = anim;
      anim.onfinish = () => {
        if (activeContentAnim === anim) activeContentAnim = null;
      };
    }
    if (headingEl) {
      const anim = headingEl.animate([{ opacity: 0 }, { opacity: 1 }], timing);
      activeHeadingAnim = anim;
      anim.onfinish = () => {
        if (activeHeadingAnim === anim) activeHeadingAnim = null;
      };
    }
  }

  function playPageSlide(direction: -1 | 1): void {
    if (prefersReducedMotion() || !contentStageEl) return;

    activeContentAnim?.cancel();
    const offsetPx = direction > 0 ? 22 : -22;
    const anim = contentStageEl.animate(
      [
        { opacity: 0.35, transform: `translate3d(${offsetPx}px, 0, 0)` },
        { opacity: 1, transform: 'translate3d(0, 0, 0)' },
      ],
      {
        duration: 185,
        easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
      },
    );
    activeContentAnim = anim;
    anim.onfinish = () => {
      if (activeContentAnim === anim) activeContentAnim = null;
    };
  }

  function stepPage(delta: -1 | 1): void {
    const next = Math.max(0, Math.min(totalPages - 1, currentPage + delta));
    if (next === currentPage) return;
    currentPage = next;
    void tick().then(() => playPageSlide(delta));
  }

  function goToPageOneBased(pageNumber: number): void {
    const next = Math.max(0, Math.min(totalPages - 1, pageNumber - 1));
    if (next === currentPage) return;
    const dir: -1 | 1 = next > currentPage ? 1 : -1;
    currentPage = next;
    void tick().then(() => playPageSlide(dir));
  }

  function selectSection(section: LibrarySection): void {
    if (section === activeSection) return;
    activeSection = section;
    currentPage = 0;
    jumpOpen = false;
    void tick().then(playTabFadeIn);
  }

  function openJumpBox(): void {
    if (!canJump) return;
    jumpInput = String(currentPage + 1);
    jumpOpen = true;
  }

  function submitJump(event: SubmitEvent): void {
    event.preventDefault();
    const target = parseJumpPage(jumpInput, totalPages);
    if (target !== null) {
      goToPageOneBased(target);
      jumpOpen = false;
    }
  }

  function handleJumpKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      event.stopPropagation();
      jumpOpen = false;
    }
  }

  $effect(() => {
    registerPageStepper?.(stepPage);
  });

  $effect(() => {
    const el = viewportEl;
    if (!el || typeof ResizeObserver === 'undefined') return;

    const updateSize = (): void => {
      viewportWidth = el.clientWidth;
      viewportHeight = el.clientHeight;
    };

    updateSize();
    const observer = new ResizeObserver(updateSize);
    observer.observe(el);
    return () => {
      observer.disconnect();
      activeContentAnim?.cancel();
      activeHeadingAnim?.cancel();
    };
  });

  function clearSearch(): void {
    searchQuery = '';
    currentPage = 0;
  }

  function handleSearchKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape' && searchQuery.length > 0) {
      event.stopPropagation();
      clearSearch();
    }
  }

  function itemTitle(index: number): string {
    switch (activeSection) {
      case 'folders':
        return t('tile.library.demoFolder', { index });
      case 'albums':
        return t('tile.library.demoAlbum', { index });
      case 'tracks':
        return t('tile.library.demoTrack', { index });
      default:
        return t('tile.library.demoArtist', { index });
    }
  }
</script>

<div
  class="flex h-full w-full flex-col overflow-hidden px-6"
  style="padding-top: calc(var(--titlebar-h) + 12px); padding-bottom: calc(var(--bar-h) + 10px);"
>
  <div class="mx-auto flex h-full min-h-0 w-full max-w-6xl flex-col gap-3.5">
    <!-- Top Header: Smooth Cross-Fading Navigation Tabs + Search + Settings Gear -->
    <div class="flex shrink-0 flex-wrap items-center justify-between gap-2.5">
      <nav
        class="flex flex-wrap items-center gap-1 rounded-2xl p-1"
        style="background: var(--surface-glass); border: 1px solid var(--border-glass);"
        aria-label={t('tile.library.title')}
      >
        {#each navTabs as tab (tab.id)}
          <button
            type="button"
            class={[
              'nav-tab cursor-pointer rounded-xl px-3.5 py-1.5 text-xs font-medium',
              activeSection === tab.id && 'is-active',
            ]}
            onclick={() => selectSection(tab.id)}
          >
            {t(tab.labelKey)}
          </button>
        {/each}
      </nav>

      <div class="flex items-center gap-2">
        <div
          class="flex items-center gap-2 rounded-xl px-3 py-1.5"
          style="background: var(--surface-glass); border: 1px solid var(--border-glass);"
        >
          <svg
            viewBox="0 0 24 24"
            class="h-3.5 w-3.5 shrink-0 stroke-current"
            style="color: var(--text-muted);"
            stroke-width="2"
            fill="none"
            aria-hidden="true"
          >
            <circle cx="11" cy="11" r="7" />
            <path d="m20 20-3.5-3.5" stroke-linecap="round" />
          </svg>
          <input
            type="text"
            bind:value={searchQuery}
            placeholder={t('tile.library.searchPlaceholder')}
            aria-label={t('tile.library.searchPlaceholder')}
            onkeydown={handleSearchKeydown}
            class="w-36 bg-transparent text-xs outline-none select-text sm:w-48"
            style="color: var(--text-primary);"
          />
          {#if isSearchActive}
            <button
              type="button"
              class="btn-ghost flex h-4.5 w-4.5 shrink-0 cursor-pointer items-center justify-center rounded-full"
              aria-label={t('tile.library.clearSearch')}
              title={t('tile.library.clearSearch')}
              onclick={clearSearch}
            >
              <svg viewBox="0 0 24 24" class="h-3 w-3 stroke-current" stroke-width="2.2" fill="none">
                <path d="M18 6 6 18M6 6l12 12" stroke-linecap="round" />
              </svg>
            </button>
          {/if}
        </div>

        <button
          type="button"
          class={[
            'btn-glass flex h-9 w-9 shrink-0 cursor-pointer items-center justify-center rounded-xl',
            settingsOpen && 'is-active',
          ]}
          aria-label={t('tile.library.openSettings')}
          title={t('tile.library.openSettings')}
          onclick={onToggleSettings}
        >
          <svg
            viewBox="0 0 24 24"
            class="h-4.5 w-4.5 stroke-current"
            stroke-width="1.8"
            fill="none"
            aria-hidden="true"
          >
            <circle cx="12" cy="12" r="3" />
            <path
              d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z"
              stroke-linecap="round"
              stroke-linejoin="round"
            />
          </svg>
        </button>
      </div>
    </div>

    <!-- Clean Section Heading -->
    <div bind:this={headingEl} class="flex shrink-0 items-baseline justify-between gap-2">
      <h1 class="text-xl font-semibold tracking-tight" style="color: var(--text-primary);">
        {t(`nav.${activeSection}`)}
      </h1>
      {#if isSearchActive}
        <span class="text-xs font-medium tabular-nums" style="color: var(--text-secondary);">
          {t('tile.library.searchCount', { count: activeItems.length })}
        </span>
      {/if}
    </div>

    <!-- Lightweight Single-Page Viewport (no 15,000px composited layer, pure 0.2s opacity fade-in) -->
    <div bind:this={viewportEl} class="relative min-h-0 flex-1 overflow-hidden">
      <div bind:this={contentStageEl} class="h-full w-full overflow-hidden">
        {#if activeItems.length === 0}
          <div class="flex h-full flex-col items-center justify-center gap-3 text-center">
            <p class="text-sm font-medium" style="color: var(--text-secondary);">
              {t('tile.library.searchEmpty', { query: searchQuery.trim() })}
            </p>
            <button
              type="button"
              class="btn-pill cursor-pointer rounded-full px-4 py-1.5 text-xs font-medium"
              onclick={clearSearch}
            >
              {t('tile.library.clearSearch')}
            </button>
          </div>
        {:else if isListLayout}
          <div class="flex h-full flex-col gap-2">
            {#each visibleItems as item (item.index)}
              <button
                type="button"
                class="card-glass flex h-14 w-full shrink-0 cursor-pointer items-center justify-between rounded-2xl px-4 text-left"
              >
                <div class="flex min-w-0 items-center gap-3">
                  <div
                    class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl text-xs font-semibold text-white/90"
                    style={`background: ${item.gradient};`}
                  >
                    {#if activeSection === 'folders'}
                      <svg viewBox="0 0 24 24" class="h-4 w-4 fill-current" aria-hidden="true">
                        <path
                          d="M3 6a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6Z"
                        />
                      </svg>
                    {:else}
                      {item.index}
                    {/if}
                  </div>
                  <div class="min-w-0">
                    <div
                      class="truncate text-xs font-semibold"
                      style="color: var(--text-primary);"
                    >
                      {itemTitle(item.index)}
                    </div>
                    <div class="truncate text-[11px]" style="color: var(--text-muted);">
                      {t('tile.library.demoMeta', {
                        albums: item.albums,
                        tracks: item.tracks,
                      })}
                    </div>
                  </div>
                </div>
                <span class="text-[11px] font-mono" style="color: var(--text-muted);">
                  {item.tracks}
                </span>
              </button>
            {/each}
          </div>
        {:else}
          <div
            class="grid h-full content-start gap-3"
            style={`grid-template-columns: repeat(${gridColumns}, minmax(0, 1fr));`}
          >
            {#each visibleItems as item (item.index)}
              <button
                type="button"
                class="card-glass flex h-39 cursor-pointer flex-col items-center justify-center gap-2.5 rounded-2xl p-3 text-center"
              >
                <div
                  class={[
                    'flex h-19 w-19 shrink-0 items-center justify-center text-base font-semibold text-white/90',
                    activeSection === 'artists' ? 'rounded-full' : 'rounded-2xl',
                  ]}
                  style={`background: ${item.gradient};`}
                >
                  {item.index}
                </div>
                <div class="min-w-0 w-full">
                  <div
                    class="truncate text-xs font-semibold"
                    style="color: var(--text-primary);"
                  >
                    {itemTitle(item.index)}
                  </div>
                  <div class="mt-0.5 truncate text-[11px]" style="color: var(--text-muted);">
                    {t('tile.library.demoMeta', {
                      albums: item.albums,
                      tracks: item.tracks,
                    })}
                  </div>
                </div>
              </button>
            {/each}
          </div>
        {/if}
      </div>
    </div>

    <!-- Centered Pagination: simple dots when < 6 pages, smart numbered + jump when >= 6 pages -->
    <div class="flex shrink-0 items-center justify-center gap-2 pt-1">
      <button
        type="button"
        class="btn-glass flex h-8 w-8 cursor-pointer items-center justify-center rounded-full"
        disabled={currentPage === 0}
        aria-label={t('tile.library.prevPage')}
        title={t('tile.library.prevPage')}
        onclick={() => stepPage(-1)}
      >
        <svg viewBox="0 0 24 24" class="h-4 w-4 stroke-current" stroke-width="2" fill="none">
          <path d="m15 18-6-6 6-6" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>

      {#if useDotPagination}
        <div
          class="flex h-8 items-center gap-2 rounded-full px-3.5"
          style="background: var(--surface-glass); border: 1px solid var(--border-glass);"
        >
          {#each dotIndices as idx (idx)}
            <button
              type="button"
              class={['page-dot cursor-pointer rounded-full', idx === currentPage && 'is-active']}
              aria-label={t('tile.library.pageDot', { page: idx + 1 })}
              aria-current={idx === currentPage ? 'page' : undefined}
              onclick={() => goToPageOneBased(idx + 1)}
            ></button>
          {/each}
        </div>
      {:else}
        <div
          class="flex items-center gap-1 rounded-full px-1.5 py-1"
          style="background: var(--surface-glass); border: 1px solid var(--border-glass);"
        >
          {#each pageTokens as token (token.kind === 'page' ? `p-${token.page}` : `e-${token.id}`)}
            {#if token.kind === 'page'}
              <button
                type="button"
                class={[
                  'btn-ghost flex h-7 min-w-7 cursor-pointer items-center justify-center rounded-full px-2 text-xs font-medium tabular-nums',
                  token.page === currentPage + 1 && 'is-active',
                ]}
                aria-label={t('tile.library.pageDot', { page: token.page })}
                aria-current={token.page === currentPage + 1 ? 'page' : undefined}
                onclick={() => goToPageOneBased(token.page)}
              >
                {token.page}
              </button>
            {:else if canJump}
              <button
                type="button"
                class="btn-ghost flex h-7 cursor-pointer items-center justify-center rounded-full px-2 text-xs font-semibold tracking-widest"
                title={t('tile.library.jumpToPage')}
                aria-label={t('tile.library.jumpToPage')}
                onclick={openJumpBox}
              >
                ..
              </button>
            {:else}
              <span
                class="flex h-7 items-center justify-center px-1.5 text-xs font-semibold tracking-widest"
                style="color: var(--text-muted);"
              >
                ..
              </span>
            {/if}
          {/each}
        </div>
      {/if}

      <button
        type="button"
        class="btn-glass flex h-8 w-8 cursor-pointer items-center justify-center rounded-full"
        disabled={currentPage >= totalPages - 1}
        aria-label={t('tile.library.nextPage')}
        title={t('tile.library.nextPage')}
        onclick={() => stepPage(1)}
      >
        <svg viewBox="0 0 24 24" class="h-4 w-4 stroke-current" stroke-width="2" fill="none">
          <path d="m9 18 6-6-6-6" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>

      <!-- Page Counter & Jump-to-Page Trigger (only shown for numbered pagination >= 6 pages) -->
      {#if !useDotPagination}
        {#if jumpOpen && canJump}
          <form class="ml-1 flex items-center gap-1" onsubmit={submitJump}>
            <input
              bind:this={jumpInputEl}
              type="text"
              inputmode="numeric"
              bind:value={jumpInput}
              placeholder={t('tile.library.jumpPlaceholder')}
              aria-label={t('tile.library.jumpToPage')}
              class="h-8 w-16 rounded-full px-2.5 text-center text-xs font-medium tabular-nums outline-none select-text"
              style="background: var(--surface-pill); color: var(--text-primary); border: 1px solid var(--accent-border);"
              onkeydown={handleJumpKeydown}
              onblur={() => (jumpOpen = false)}
            />
          </form>
        {:else if canJump}
          <button
            type="button"
            class="btn-glass ml-1 h-8 cursor-pointer rounded-full px-2.5 text-[11px] font-medium tabular-nums"
            title={t('tile.library.jumpToPage')}
            onclick={openJumpBox}
          >
            {t('tile.library.pageIndicator', { current: currentPage + 1, total: totalPages })}
          </button>
        {:else}
          <span
            class="ml-1 text-[11px] font-medium tabular-nums"
            style="color: var(--text-muted);"
          >
            {t('tile.library.pageIndicator', { current: currentPage + 1, total: totalPages })}
          </span>
        {/if}
      {/if}
    </div>
  </div>
</div>

<style>
  .page-dot {
    width: 7px;
    height: 7px;
    border: none;
    padding: 0;
    background-color: var(--border-glass-strong);
    transition:
      width 220ms cubic-bezier(0.22, 1, 0.36, 1),
      background-color 180ms ease-out;
  }

  .page-dot:hover {
    background-color: var(--text-secondary);
  }

  .page-dot.is-active {
    width: 22px;
    background-color: var(--accent);
  }
</style>
