import { describe, expect, it } from 'vitest';
import {
  APPLE_TILE_SPRING,
  DEFAULT_OVERSCROLL_CONFIG,
  accumulateOverscroll,
  applyProgressRubberBand,
  resolveSnapTarget,
  rubberBand,
  stepSpring,
} from './spring';

describe('Apple two-tile spring physics', () => {
  it('converges cleanly from 0 to 1 without stalling halfway', () => {
    let state = { position: 0, velocity: 0 };
    let settled = false;

    for (let frame = 0; frame < 180; frame += 1) {
      const result = stepSpring(state, 1, APPLE_TILE_SPRING, 1 / 60);
      state = result.state;
      settled = result.settled;
      if (settled) break;
    }

    expect(settled).toBe(true);
    expect(state.position).toBe(1);
    expect(state.velocity).toBe(0);
  });

  it('always resolves strictly to tile 0 or tile 1', () => {
    // Flick velocity overrides small distance
    expect(resolveSnapTarget(0.08, 1.2, 0)).toBe(1);
    expect(resolveSnapTarget(0.92, -1.2, 1)).toBe(0);

    // Distance threshold when released slowly
    expect(resolveSnapTarget(0.2, 0, 0)).toBe(0);
    expect(resolveSnapTarget(0.3, 0, 0)).toBe(1);
    expect(resolveSnapTarget(0.8, 0, 1)).toBe(1);
    expect(resolveSnapTarget(0.7, 0, 1)).toBe(0);
  });

  it('applies asymptotic rubber-band resistance beyond bounds', () => {
    expect(applyProgressRubberBand(0.5)).toBe(0.5);
    const over = applyProgressRubberBand(2.0, 0.14);
    const under = applyProgressRubberBand(-1.0, 0.14);
    expect(over).toBeGreaterThan(1);
    expect(over).toBeLessThan(1.14);
    expect(under).toBeLessThan(0);
    expect(under).toBeGreaterThan(-0.14);
    expect(rubberBand(0, 100)).toBe(0);
  });

  it('commits on a single Windows mouse-wheel notch while rubber-banding tiny nudges', () => {
    // Small trackpad micro-nudge (~35px) gives rubber-band preview without committing
    const tiny = accumulateOverscroll(0, 35, DEFAULT_OVERSCROLL_CONFIG);
    expect(tiny.shouldCommit).toBe(false);
    expect(tiny.previewProgress).toBeGreaterThan(0);

    // One standard mouse-wheel notch (~100px) commits immediately
    const oneNotch = accumulateOverscroll(0, 100, DEFAULT_OVERSCROLL_CONFIG);
    expect(oneNotch.shouldCommit).toBe(true);
  });
});
