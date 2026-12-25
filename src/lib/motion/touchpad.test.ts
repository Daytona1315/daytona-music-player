import { describe, expect, it } from 'vitest';
import { HorizontalGestureTracker } from './touchpad';

describe('HorizontalGestureTracker (touchpad inertia guard)', () => {
  it('commits strictly one page for a single swipe with a long momentum tail', () => {
    const tracker = new HorizontalGestureTracker();
    const steps: number[] = [];

    // Simulate a Windows Precision Touchpad swipe: initial ramp + 50 decaying inertia frames over 900ms
    const deltas = [
      12, 24, 38, 42, 39, 36, 33, 30, 28, 25, 23, 21, 19, 17, 15, 14, 12, 11, 10, 9, 8, 7, 6, 5, 5,
      4, 4, 3, 3, 2, 2, 2, 1.5, 1.5, 1, 1, 1,
    ];

    let now = 1000;
    for (const dx of deltas) {
      const step = tracker.feed(dx, now);
      if (step !== null) steps.push(step);
      now += 16;
    }

    expect(steps).toEqual([1]);
  });

  it('commits two pages when two separate swipes have an idle pause between them', () => {
    const tracker = new HorizontalGestureTracker();

    expect(tracker.feed(30, 1000)).toBeNull();
    expect(tracker.feed(35, 1016)).toBe(1);
    // Inertia tail ignored
    expect(tracker.feed(22, 1032)).toBeNull();
    expect(tracker.feed(14, 1048)).toBeNull();

    // Pause > 150ms -> new swipe
    expect(tracker.feed(30, 1250)).toBeNull();
    expect(tracker.feed(35, 1266)).toBe(1);
  });

  it('unlocks quickly when user reverses swipe direction', () => {
    const tracker = new HorizontalGestureTracker();

    expect(tracker.feed(60, 1000)).toBe(1);
    expect(tracker.feed(20, 1016)).toBeNull();

    // Reverse direction after 100ms
    expect(tracker.feed(-30, 1110)).toBeNull();
    expect(tracker.feed(-35, 1126)).toBe(-1);
  });

  it('detects a deliberate second swipe spike during decaying inertia', () => {
    const tracker = new HorizontalGestureTracker();

    expect(tracker.feed(65, 1000)).toBe(1);
    // Decaying inertia down to 5px over ~260ms
    let now = 1016;
    for (const dx of [30, 22, 16, 12, 9, 7, 5, 4, 4, 3, 3, 3, 2, 2, 2, 2]) {
      expect(tracker.feed(dx, now)).toBeNull();
      now += 16;
    }

    // Sudden strong re-swipe (+32px, +32px)
    expect(tracker.feed(32, now)).toBeNull();
    expect(tracker.feed(32, now + 16)).toBe(1);
  });

  it('drops sub-threshold micro-jitters after an idle gap', () => {
    const tracker = new HorizontalGestureTracker();

    expect(tracker.feed(20, 1000)).toBeNull();
    expect(tracker.feed(15, 1016)).toBeNull();
    // Idle gap resets accumulator
    expect(tracker.feed(25, 1220)).toBeNull();
    expect(tracker.feed(15, 1236)).toBeNull();
  });

  it('reports inertia lock state and clears immediately on reset or idle gap', () => {
    const tracker = new HorizontalGestureTracker();

    expect(tracker.isLocked(1000)).toBe(false);
    expect(tracker.feed(60, 1000)).toBe(1);
    expect(tracker.isLocked(1040)).toBe(true);

    // Explicit reset (e.g., user switches immediately to vertical swipe) unlocks instantly
    tracker.reset();
    expect(tracker.isLocked(1045)).toBe(false);

    // Idle timeout also unlocks automatically
    expect(tracker.feed(-60, 2000)).toBe(-1);
    expect(tracker.isLocked(2080)).toBe(true);
    expect(tracker.isLocked(2200)).toBe(false);
  });
});
