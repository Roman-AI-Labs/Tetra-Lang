// Dashboard state polling hook (Section 26.4).
//
// The architecture specifies polling (not push): "Polled at 2Hz for resource
// monitor; 10Hz for phase transitions". A single `get_dashboard_state` poll
// returns the entire snapshot, so we poll at the faster (10Hz) cadence and let
// the snapshot carry everything. Each snapshot carries a monotonic
// `snapshot_seq`, which we use to discard out-of-order responses.

import { useEffect, useRef, useState } from "react";
import { getDashboardState } from "../lib/tauri";
import type { DashboardState } from "../lib/types";

/** Phase-transition poll cadence (Section 26.4: 10Hz). */
export const PHASE_POLL_MS = 100;

export interface DashboardPollResult {
  state: DashboardState | null;
  error: string | null;
  initialized: boolean;
}

/**
 * Poll the dashboard backend.
 *
 * @param enabled  when false, polling is paused (e.g. before initialisation).
 */
export function useDashboardState(enabled: boolean): DashboardPollResult {
  const [state, setState] = useState<DashboardState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [initialized, setInitialized] = useState(false);

  const lastSeq = useRef<number>(-1);
  const inFlight = useRef(false);

  useEffect(() => {
    if (!enabled) {
      return;
    }
    let cancelled = false;

    const tick = async () => {
      // Skip if a previous poll is still outstanding, so a slow backend never
      // stacks requests.
      if (inFlight.current) {
        return;
      }
      inFlight.current = true;
      try {
        const snapshot = await getDashboardState();
        if (cancelled) {
          return;
        }
        // Discard stale snapshots (Section 26.2: never render out-of-order).
        if (snapshot.snapshot_seq >= lastSeq.current) {
          lastSeq.current = snapshot.snapshot_seq;
          setState(snapshot);
        }
        setError(null);
        setInitialized(true);
      } catch (e) {
        if (!cancelled) {
          setError(typeof e === "string" ? e : String(e));
        }
      } finally {
        inFlight.current = false;
      }
    };

    // Fire immediately, then on the interval.
    void tick();
    const handle = window.setInterval(tick, PHASE_POLL_MS);
    return () => {
      cancelled = true;
      window.clearInterval(handle);
    };
  }, [enabled]);

  return { state, error, initialized };
}
