<script lang="ts">
  import {
    APPLE_TILE_SPRING,
    DEFAULT_OVERSCROLL_CONFIG,
    accumulateOverscroll,
    applyProgressRubberBand,
    resolveSnapTarget,
    stepSpring,
    type SpringState,
    type TileIndex,
  } from '$lib/motion/spring';
  import { HorizontalGestureTracker } from '$lib/motion/touchpad';
  import LibraryTilePlaceholder from '../tiles/LibraryTilePlaceholder.svelte';
  import NowPlayingSheetPlaceholder, {
    type RepeatMode,
  } from '../tiles/NowPlayingSheetPlaceholder.svelte';
  import SettingsDrawer from '../settings/SettingsDrawer.svelte';

  const VERTICAL_COMMIT_COOLDOWN_MS = 320;

  let activeTile = $state<TileIndex>(0);
  let isPlaying = $state(false);
  let isShuffled = $state(false);
  let repeatMode = $state<RepeatMode>('off');
  let settingsOpen = $state(false);
  let isTileAnimating = $state(false);

  let shellEl = $state<HTMLElement | null>(null);

  let stepLibraryPage: ((delta: -1 | 1) => void) | null = null;
  let stepNowPlayingPanel: ((delta: -1 | 1) => void) | null = null;

  // Non-reactive animation state updated directly on CSS custom properties (zero per-frame re-renders)
  let currentProgress = 0;
  let overscrollAccumulatedPx = 0;
  const horizontalGesture = new HorizontalGestureTracker();
  let verticalCooldownUntil = 0;
  let springState: SpringState = { position: 0, velocity: 0 };
  let springTarget: TileIndex = 0;
  let rafId: number | null = null;
  let lastFrameTime = 0;
  let overscrollResetTimer: ReturnType<typeof setTimeout> | null = null;

  // Pointer drag tracking
  let isDragging = false;
  let dragStartY = 0;
  let dragStartProgress = 0;
  let dragStartTile: TileIndex = 0;
  let dragMoved = false;
  let suppressClickUntil = 0;
  let lastPointerY = 0;
  let lastPointerTime = 0;
  let pointerVelocity = 0;

  function applyProgressToDom(value: number): void {
    currentProgress = value;
    if (!shellEl) return;
    const clamped = Math.max(0, Math.min(1, value));
    shellEl.style.setProperty('--p', value.toFixed(5));
    shellEl.style.setProperty('--p-clamped', clamped.toFixed(5));
  }

  function prefersReducedMotion(): boolean {
    return (
      typeof window !== 'undefined' &&
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    );
  }

  function stopSpring(): void {
    if (rafId !== null) {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
  }

  function clearOverscrollTimer(): void {
    if (overscrollResetTimer !== null) {
      clearTimeout(overscrollResetTimer);
      overscrollResetTimer = null;
    }
  }

  function animateToTile(target: TileIndex, initialVelocity = springState.velocity): void {
    stopSpring();
    clearOverscrollTimer();
    overscrollAccumulatedPx = 0;
    activeTile = target;
    springTarget = target;

    if (prefersReducedMotion()) {
      isTileAnimating = false;
      applyProgressToDom(target);
      springState = { position: target, velocity: 0 };
      return;
    }

    isTileAnimating = true;
    springState = { position: currentProgress, velocity: initialVelocity };
    lastFrameTime = performance.now();
    let isFirstFrame = true;

    const tick = (now: number): void => {
      const rawDt = Math.max(0, (now - lastFrameTime) / 1000);
      const dt = isFirstFrame ? Math.min(rawDt, 1 / 60) : rawDt;
      isFirstFrame = false;
      lastFrameTime = now;

      const step = stepSpring(springState, springTarget, APPLE_TILE_SPRING, dt);
      springState = step.state;
      applyProgressToDom(step.state.position);

      if (step.settled) {
        rafId = null;
        isTileAnimating = false;
      } else {
        rafId = requestAnimationFrame(tick);
      }
    };

    rafId = requestAnimationFrame(tick);
  }

  function getTravelDistancePx(): number {
    const shellHeight = shellEl?.clientHeight ?? window.innerHeight;
    return Math.max(240, shellHeight - 78);
  }

  function handleDragStart(event: PointerEvent): void {
    if (event.button !== 0 || settingsOpen) return;
    const target = event.target as HTMLElement | null;
    if (
      target?.closest('[data-no-drag], input, a') ||
      (target?.closest('button') && !target.closest('[data-drag-handle]'))
    ) {
      return;
    }

    stopSpring();
    clearOverscrollTimer();
    overscrollAccumulatedPx = 0;

    isDragging = true;
    dragMoved = false;
    dragStartY = event.clientY;
    dragStartProgress = currentProgress;
    dragStartTile = activeTile;
    lastPointerY = event.clientY;
    lastPointerTime = performance.now();
    pointerVelocity = 0;

    window.addEventListener('pointermove', handleDragMove);
    window.addEventListener('pointerup', handleDragEnd);
    window.addEventListener('pointercancel', handleDragEnd);
    window.addEventListener('blur', handleDragEnd);
  }

  function handleDragMove(event: PointerEvent): void {
    if (!isDragging) return;

    const travel = getTravelDistancePx();
    const deltaFromStart = dragStartY - event.clientY;
    if (!dragMoved && Math.abs(deltaFromStart) > 4) {
      dragMoved = true;
      isTileAnimating = true;
      document.body.classList.add('is-dragging-sheet');
    }

    if (!dragMoved) {
      return;
    }

    const now = performance.now();
    const dt = Math.max((now - lastPointerTime) / 1000, 0.004);
    const instantVelocity = (lastPointerY - event.clientY) / travel / dt;
    pointerVelocity = pointerVelocity * 0.45 + instantVelocity * 0.55;
    lastPointerY = event.clientY;
    lastPointerTime = now;

    const raw = dragStartProgress + deltaFromStart / travel;
    const next = applyProgressRubberBand(raw);
    applyProgressToDom(next);
    springState = { position: next, velocity: pointerVelocity };
  }

  function handleDragEnd(): void {
    if (!isDragging) return;
    isDragging = false;
    document.body.classList.remove('is-dragging-sheet');

    window.removeEventListener('pointermove', handleDragMove);
    window.removeEventListener('pointerup', handleDragEnd);
    window.removeEventListener('pointercancel', handleDragEnd);
    window.removeEventListener('blur', handleDragEnd);

    if (!dragMoved) {
      // If pointerdown interrupted a mid-flight spring without dragging, snap cleanly to a valid tile
      if (Math.abs(currentProgress - activeTile) > 0.001) {
        const target = resolveSnapTarget(currentProgress, 0, dragStartTile);
        animateToTile(target, 0);
      } else {
        isTileAnimating = false;
      }
      return;
    }

    suppressClickUntil = performance.now() + 250;
    const target = resolveSnapTarget(currentProgress, pointerVelocity, dragStartTile);
    animateToTile(target, pointerVelocity);
  }

  function cycleRepeatMode(): void {
    repeatMode = repeatMode === 'off' ? 'all' : repeatMode === 'all' ? 'one' : 'off';
  }

  function handleExpandRequest(): void {
    if (performance.now() < suppressClickUntil) {
      return;
    }
    animateToTile(1, 0.4);
  }

  function handleCollapseRequest(): void {
    if (performance.now() < suppressClickUntil) {
      return;
    }
    animateToTile(0, -0.4);
  }

  function normalizeWheelDelta(raw: number, deltaMode: number): number {
    if (deltaMode === 1) return raw * 32;
    if (deltaMode === 2) return raw * window.innerHeight;
    return raw;
  }

  function processHorizontalWheel(deltaX: number): void {
    const direction = horizontalGesture.feed(deltaX, performance.now());
    if (direction === null) {
      return;
    }

    if (activeTile === 0) {
      stepLibraryPage?.(direction);
    } else {
      stepNowPlayingPanel?.(direction);
    }
  }

  function handleWheel(event: WheelEvent): void {
    if (isDragging || settingsOpen) {
      return;
    }

    const now = performance.now();
    const rawDx = normalizeWheelDelta(event.deltaX, event.deltaMode);
    const rawDy = normalizeWheelDelta(event.deltaY, event.deltaMode);
    const absDx = Math.abs(rawDx);
    const absDy = Math.abs(rawDy);

    // Explicit Shift + wheel is always horizontal pagination/panel switching.
    if (event.shiftKey && (absDy >= 1 || absDx >= 1)) {
      event.preventDefault();
      processHorizontalWheel(absDx >= 1 ? rawDx : rawDy);
      return;
    }

    // If a horizontal page swipe already committed and is only coasting on touchpad inertia,
    // keep absorbing horizontal inertia so it never flips extra pages, while letting ANY
    // vertical delta pass straight through with zero delay.
    const horizontalLocked = horizontalGesture.isLocked(now);

    if (horizontalLocked) {
      if (absDx >= 1) {
        event.preventDefault();
        processHorizontalWheel(rawDx);
      }
      if (absDy < 1) {
        return;
      }
      // Fall through immediately to vertical tile handling!
    } else if (absDx >= 1 && absDx > absDy) {
      event.preventDefault();
      processHorizontalWheel(rawDx);
      return;
    }

    if (absDy < 1) {
      return;
    }

    if (now < verticalCooldownUntil) {
      event.preventDefault();
      return;
    }

    // Vertical axis in Library (no internal vertical scroll -> 1-notch pulls bottom tile!)
    if (activeTile === 0) {
      if (rawDy > 0) {
        event.preventDefault();
        stopSpring();

        const step = accumulateOverscroll(
          overscrollAccumulatedPx,
          rawDy,
          DEFAULT_OVERSCROLL_CONFIG,
        );
        overscrollAccumulatedPx = step.accumulatedPx;

        if (step.shouldCommit) {
          verticalCooldownUntil = performance.now() + VERTICAL_COMMIT_COOLDOWN_MS;
          animateToTile(1, 1.45);
          return;
        }

        applyProgressToDom(step.previewProgress);
        isTileAnimating = true;
        scheduleOverscrollSpringBack(0);
      } else if (overscrollAccumulatedPx > 0 && rawDy < 0) {
        event.preventDefault();
        const step = accumulateOverscroll(
          overscrollAccumulatedPx,
          rawDy,
          DEFAULT_OVERSCROLL_CONFIG,
        );
        overscrollAccumulatedPx = step.accumulatedPx;
        applyProgressToDom(step.previewProgress);
        isTileAnimating = true;
        scheduleOverscrollSpringBack(0);
      }
      return;
    }

    // Vertical axis in Now Playing: allow vertical scrolling inside Lyrics/Queue panels first
    const targetEl = event.target as HTMLElement | null;
    const panelScroller = targetEl?.closest<HTMLElement>('[data-panel-scroll]') ?? null;
    if (panelScroller) {
      const canScrollUp = panelScroller.scrollTop > 2;
      const canScrollDown =
        panelScroller.scrollTop + panelScroller.clientHeight < panelScroller.scrollHeight - 2;
      if ((rawDy < 0 && canScrollUp) || (rawDy > 0 && canScrollDown)) {
        return;
      }
    }

    if (rawDy < 0) {
      event.preventDefault();
      stopSpring();

      const step = accumulateOverscroll(
        overscrollAccumulatedPx,
        -rawDy,
        DEFAULT_OVERSCROLL_CONFIG,
      );
      overscrollAccumulatedPx = step.accumulatedPx;

      if (step.shouldCommit) {
        verticalCooldownUntil = performance.now() + VERTICAL_COMMIT_COOLDOWN_MS;
        animateToTile(0, -1.45);
        return;
      }

      applyProgressToDom(1 - step.previewProgress);
      isTileAnimating = true;
      scheduleOverscrollSpringBack(1);
    } else if (overscrollAccumulatedPx > 0 && rawDy > 0) {
      event.preventDefault();
      const step = accumulateOverscroll(
        overscrollAccumulatedPx,
        -rawDy,
        DEFAULT_OVERSCROLL_CONFIG,
      );
      overscrollAccumulatedPx = step.accumulatedPx;
      applyProgressToDom(1 - step.previewProgress);
      isTileAnimating = true;
      scheduleOverscrollSpringBack(1);
    }
  }

  function scheduleOverscrollSpringBack(restTile: TileIndex): void {
    clearOverscrollTimer();
    overscrollResetTimer = setTimeout(() => {
      overscrollResetTimer = null;
      overscrollAccumulatedPx = 0;
      animateToTile(restTile, 0);
    }, 160);
  }

  function handleWindowKeydown(event: KeyboardEvent): void {
    if (settingsOpen) return;

    const target = event.target as HTMLElement | null;
    const inTextInput =
      target?.tagName === 'INPUT' ||
      target?.tagName === 'TEXTAREA' ||
      target?.isContentEditable;

    if (event.key === 'Escape' && activeTile === 1) {
      event.preventDefault();
      animateToTile(0, 0);
      return;
    }

    if (!inTextInput && (event.key === 'ArrowLeft' || event.key === 'ArrowRight')) {
      event.preventDefault();
      const dir: -1 | 1 = event.key === 'ArrowRight' ? 1 : -1;
      if (activeTile === 0) {
        stepLibraryPage?.(dir);
      } else {
        stepNowPlayingPanel?.(dir);
      }
    }
  }

  function handleWindowWake(): void {
    if (document.visibilityState === 'hidden') return;
    horizontalGesture.reset();
    overscrollAccumulatedPx = 0;
    // Gently prime the compositor upon Alt+Tab return so the first swipe runs at full frame rate.
    requestAnimationFrame(() => {
      if (!isDragging && rafId === null) {
        applyProgressToDom(currentProgress);
      }
    });
  }

  $effect(() => {
    const el = shellEl;
    applyProgressToDom(currentProgress);

    window.addEventListener('keydown', handleWindowKeydown);
    window.addEventListener('focus', handleWindowWake);
    document.addEventListener('visibilitychange', handleWindowWake);
    el?.addEventListener('wheel', handleWheel, { passive: false });
    return () => {
      document.body.classList.remove('is-dragging-sheet');
      window.removeEventListener('keydown', handleWindowKeydown);
      window.removeEventListener('focus', handleWindowWake);
      document.removeEventListener('visibilitychange', handleWindowWake);
      el?.removeEventListener('wheel', handleWheel);
      window.removeEventListener('pointermove', handleDragMove);
      window.removeEventListener('pointerup', handleDragEnd);
      window.removeEventListener('pointercancel', handleDragEnd);
      window.removeEventListener('blur', handleDragEnd);
      stopSpring();
      clearOverscrollTimer();
      horizontalGesture.reset();
    };
  });
</script>

<main
  bind:this={shellEl}
  class={[
    'tile-shell relative h-full w-full overflow-hidden',
    isTileAnimating && 'is-animating',
  ]}
  style="background: var(--surface-window);"
>
  <!-- Top Tile (Library) — normal fast-path rendering at rest, GPU transform only during transition -->
  <div
    class="library-stage relative h-full w-full overflow-hidden"
    aria-hidden={activeTile === 1}
    inert={activeTile === 1}
  >
    <LibraryTilePlaceholder
      {settingsOpen}
      onToggleSettings={() => (settingsOpen = !settingsOpen)}
      registerPageStepper={(fn) => (stepLibraryPage = fn)}
    />
    <div class="library-scrim pointer-events-none absolute inset-0"></div>
  </div>

  <!-- Morphing Full-Width Player Bar <-> Full-Screen Now Playing Sheet -->
  <NowPlayingSheetPlaceholder
    {activeTile}
    {isPlaying}
    {isShuffled}
    {repeatMode}
    onTogglePlay={() => (isPlaying = !isPlaying)}
    onToggleShuffle={() => (isShuffled = !isShuffled)}
    onCycleRepeat={cycleRepeatMode}
    onExpand={handleExpandRequest}
    onCollapse={handleCollapseRequest}
    onDragStart={handleDragStart}
    registerHorizontalStepper={(fn) => (stepNowPlayingPanel = fn)}
  />

  <SettingsDrawer open={settingsOpen} onClose={() => (settingsOpen = false)} />
</main>

<style>
  .tile-shell {
    --p: 0;
    --p-clamped: 0;
  }

  .library-stage {
    transform: none;
    opacity: 1;
  }

  .tile-shell.is-animating .library-stage {
    transform: scale(calc(1 - var(--p-clamped, 0) * 0.032));
    opacity: calc(1 - var(--p-clamped, 0) * 0.42);
    will-change: transform, opacity;
  }

  .library-scrim {
    background: var(--scrim-library);
    opacity: var(--p-clamped, 0);
  }

  .tile-shell.is-animating .library-scrim {
    will-change: opacity;
  }
</style>
