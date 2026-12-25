export interface HorizontalGestureConfig {
  /** Accumulated horizontal delta required to commit a single page/panel step. */
  thresholdPx: number;
  /** Quiet gap (ms) after which any ongoing gesture/inertia is considered finished. */
  idleResetMs: number;
  /** Minimum delay (ms) before a sharp new swipe in the same direction can break inertia lock. */
  minSameDirReengageMs: number;
  /** Factor by which |deltaX| must spike over the prior decaying event to detect a new swipe. */
  reengageSpikeFactor: number;
  /** Minimum |deltaX| (px) required for a new-swipe spike to unlock inertia. */
  reengageMinDeltaPx: number;
  /** Minimum delay (ms) before an opposite-direction swipe unlocks a locked gesture. */
  reverseUnlockMs: number;
}

export const DEFAULT_HORIZONTAL_GESTURE_CONFIG: HorizontalGestureConfig = {
  thresholdPx: 54,
  idleResetMs: 150,
  minSameDirReengageMs: 240,
  reengageSpikeFactor: 2.2,
  reengageMinDeltaPx: 18,
  reverseUnlockMs: 90,
};

/**
 * Inertia-aware horizontal scroll gesture state machine.
 *
 * Precision touchpads emit dozens of decaying momentum `wheel` events over 600–1200ms
 * after a single two-finger swipe. A naive time cooldown lets that momentum tail flip
 * 3–4 pages per swipe. Instead, once one step commits in a direction, we stay locked
 * through the entire momentum decay until either:
 *  - the event stream goes quiet (`idleResetMs`),
 *  - the user reverses direction (`reverseUnlockMs`), or
 *  - a sharp new acceleration spike indicates a deliberate second swipe.
 */
export class HorizontalGestureTracker {
  private readonly cfg: HorizontalGestureConfig;
  private accumulatedPx = 0;
  private lockedDirection: -1 | 0 | 1 = 0;
  private lastStepTimeMs = 0;
  private lastEventTimeMs = 0;
  private prevAbsDelta = 0;
  private minAbsDeltaSinceStep = Number.POSITIVE_INFINITY;

  constructor(config: Partial<HorizontalGestureConfig> = {}) {
    this.cfg = { ...DEFAULT_HORIZONTAL_GESTURE_CONFIG, ...config };
  }

  /** Returns true while absorbing post-step horizontal touchpad inertia. */
  isLocked(nowMs: number): boolean {
    if (this.lockedDirection === 0) {
      return false;
    }
    if (this.lastEventTimeMs > 0 && nowMs - this.lastEventTimeMs >= this.cfg.idleResetMs) {
      this.reset();
      return false;
    }
    return true;
  }

  /** Resets all gesture state (e.g. on unmount, focus change, or vertical axis handoff). */
  reset(): void {
    this.accumulatedPx = 0;
    this.lockedDirection = 0;
    this.lastStepTimeMs = 0;
    this.lastEventTimeMs = 0;
    this.prevAbsDelta = 0;
    this.minAbsDeltaSinceStep = Number.POSITIVE_INFINITY;
  }

  /**
   * Feeds one horizontal wheel delta at timestamp `nowMs`.
   * Returns `-1` or `1` when a single page/panel step should commit, or `null` otherwise.
   */
  feed(deltaX: number, nowMs: number): -1 | 1 | null {
    const absDelta = Math.abs(deltaX);
    if (absDelta < 0.5) {
      return null;
    }

    const dir: -1 | 1 = deltaX > 0 ? 1 : -1;
    const gapMs = this.lastEventTimeMs > 0 ? nowMs - this.lastEventTimeMs : Number.POSITIVE_INFINITY;

    // A quiet gap means the previous gesture + inertia fully ended.
    if (gapMs >= this.cfg.idleResetMs) {
      this.accumulatedPx = 0;
      this.lockedDirection = 0;
      this.prevAbsDelta = 0;
      this.minAbsDeltaSinceStep = Number.POSITIVE_INFINITY;
    }

    if (this.lockedDirection !== 0) {
      const sinceStepMs = nowMs - this.lastStepTimeMs;

      if (dir !== this.lockedDirection) {
        // Immediate unlock when user deliberately reverses direction.
        if (sinceStepMs >= this.cfg.reverseUnlockMs) {
          this.lockedDirection = 0;
          this.accumulatedPx = 0;
          this.minAbsDeltaSinceStep = Number.POSITIVE_INFINITY;
        } else {
          this.lastEventTimeMs = nowMs;
          this.prevAbsDelta = absDelta;
          return null;
        }
      } else {
        // Same direction: absorb decaying momentum tail, only re-engage on a deliberate new spike.
        const sawDecay = this.minAbsDeltaSinceStep < absDelta;
        const baseline = Math.max(this.minAbsDeltaSinceStep, this.prevAbsDelta);
        const isDeliberateNewSwipe =
          sinceStepMs >= this.cfg.minSameDirReengageMs &&
          sawDecay &&
          absDelta >= this.cfg.reengageMinDeltaPx &&
          absDelta >= baseline * this.cfg.reengageSpikeFactor;

        if (isDeliberateNewSwipe) {
          this.lockedDirection = 0;
          this.accumulatedPx = 0;
          this.minAbsDeltaSinceStep = Number.POSITIVE_INFINITY;
        } else {
          this.minAbsDeltaSinceStep = Math.min(this.minAbsDeltaSinceStep, absDelta);
          this.lastEventTimeMs = nowMs;
          this.prevAbsDelta = absDelta;
          return null;
        }
      }
    }

    if (this.accumulatedPx !== 0 && Math.sign(this.accumulatedPx) !== dir) {
      this.accumulatedPx = 0;
    }

    this.accumulatedPx += deltaX;
    this.lastEventTimeMs = nowMs;
    this.prevAbsDelta = absDelta;

    if (Math.abs(this.accumulatedPx) >= this.cfg.thresholdPx) {
      const committedDir: -1 | 1 = this.accumulatedPx > 0 ? 1 : -1;
      this.accumulatedPx = 0;
      this.lockedDirection = committedDir;
      this.lastStepTimeMs = nowMs;
      this.minAbsDeltaSinceStep = absDelta;
      return committedDir;
    }

    return null;
  }
}
