/**
 * Pure, DOM-independent Apple-style spring & rubber-band motion primitives
 * for Daytona Music Player's two-tile morphing shell.
 */

export type TileIndex = 0 | 1;

export interface SpringState {
  position: number;
  velocity: number;
}

export interface SpringConfig {
  stiffness: number;
  damping: number;
  mass: number;
  positionEpsilon: number;
  velocityEpsilon: number;
}

export const APPLE_TILE_SPRING: SpringConfig = {
  stiffness: 340,
  damping: 33,
  mass: 1,
  positionEpsilon: 0.0005,
  velocityEpsilon: 0.001,
};

export interface OverscrollConfig {
  /** Cumulative wheel/trackpad pixels required to commit a tile switch (~2–3 wheel notches). */
  commitThresholdPx: number;
  /** Maximum rubber-band preview excursion in normalized tile units while pulling. */
  maxPreviewProgress: number;
}

export const DEFAULT_OVERSCROLL_CONFIG: OverscrollConfig = {
  /** Single mouse-wheel notch (~96–120px on Windows) or short trackpad swipe commits immediately while tiny nudges rubber-band. */
  commitThresholdPx: 65,
  maxPreviewProgress: 0.14,
};

/**
 * Classic iOS UIScrollView asymptotic rubber-band resistance curve.
 */
export function rubberBand(offset: number, dimension: number, coefficient = 0.55): number {
  if (offset === 0 || dimension <= 0) {
    return 0;
  }
  const sign = Math.sign(offset);
  const abs = Math.abs(offset);
  return sign * ((abs * coefficient * dimension) / (dimension + coefficient * abs));
}

/**
 * Applies soft rubber-band resistance whenever normalized progress is pulled past [0, 1].
 */
export function applyProgressRubberBand(rawProgress: number, maxStretch = 0.14): number {
  if (rawProgress < 0) {
    return rubberBand(rawProgress, maxStretch, 0.55);
  }
  if (rawProgress > 1) {
    return 1 + rubberBand(rawProgress - 1, maxStretch, 0.55);
  }
  return rawProgress;
}

/**
 * Advances a critically/slightly under-damped spring by `dtSeconds` using fixed sub-steps
 * for numerical stability across 60Hz, 120Hz, 144Hz, and 240Hz displays.
 */
export function stepSpring(
  state: SpringState,
  target: number,
  config: SpringConfig,
  dtSeconds: number,
): { state: SpringState; settled: boolean } {
  const clampedDt = Math.min(Math.max(dtSeconds, 0), 0.05);
  const maxSubStep = 1 / 240;
  const steps = Math.max(1, Math.ceil(clampedDt / maxSubStep));
  const h = clampedDt / steps;

  let position = state.position;
  let velocity = state.velocity;

  for (let i = 0; i < steps; i += 1) {
    const displacement = position - target;
    const springForce = -config.stiffness * displacement;
    const dampingForce = -config.damping * velocity;
    const acceleration = (springForce + dampingForce) / config.mass;

    velocity += acceleration * h;
    position += velocity * h;
  }

  const settled =
    Math.abs(position - target) <= config.positionEpsilon &&
    Math.abs(velocity) <= config.velocityEpsilon;

  if (settled) {
    return {
      state: { position: target, velocity: 0 },
      settled: true,
    };
  }

  return {
    state: { position, velocity },
    settled: false,
  };
}

/**
 * Decides strictly between tile 0 (Library) and tile 1 (Now Playing) on gesture release.
 * Never leaves the shell parked in an intermediate state.
 */
export function resolveSnapTarget(
  progress: number,
  velocityTilesPerSec: number,
  startTile: TileIndex,
  flickVelocityThreshold = 0.85,
  distanceThreshold = 0.24,
): TileIndex {
  if (velocityTilesPerSec >= flickVelocityThreshold) {
    return 1;
  }
  if (velocityTilesPerSec <= -flickVelocityThreshold) {
    return 0;
  }

  if (startTile === 0) {
    return progress >= distanceThreshold ? 1 : 0;
  }
  return progress <= 1 - distanceThreshold ? 0 : 1;
}

export interface OverscrollStepResult {
  accumulatedPx: number;
  previewProgress: number;
  shouldCommit: boolean;
}

/**
 * Pure overscroll accumulator for elevated-threshold wheel / trackpad switching.
 * `deltaPx` is positive when pulling toward the target tile, negative when pulling back.
 */
export function accumulateOverscroll(
  currentAccumulatedPx: number,
  deltaPx: number,
  config: OverscrollConfig = DEFAULT_OVERSCROLL_CONFIG,
): OverscrollStepResult {
  const next = Math.max(0, currentAccumulatedPx + deltaPx);
  const ratio = Math.min(next / config.commitThresholdPx, 1.5);
  const previewProgress = rubberBand(
    ratio * config.maxPreviewProgress,
    config.maxPreviewProgress,
    0.55,
  );

  return {
    accumulatedPx: next,
    previewProgress,
    shouldCommit: next >= config.commitThresholdPx,
  };
}
