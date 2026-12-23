// Phase Explorer panel (Sections 26.3, 28).
//
// Renders the current phase, the persistent transition trail, and a per-phase
// detail table. Errors observed in a phase are surfaced verbatim (Section 28.3).

import type { PhaseExplorerState } from "../lib/types";
import { formatDurationMs } from "../lib/format";

const PHASE_COUNT = 10;

interface PhaseExplorerProps {
  phase: PhaseExplorerState;
}

export function PhaseExplorer({ phase }: PhaseExplorerProps): JSX.Element {
  return (
    <section className="panel panel--phase-explorer" aria-label="Phase Explorer">
      <h2 className="panel__title">Phase Explorer</h2>

      <div className="phase-current">
        <span className="phase-current__id">{phase.current_phase}</span>
        <span className="phase-current__name">{phase.current_phase_name}</span>
      </div>

      <PhaseTrail trail={phase.trail} />

      <h3 className="panel__subtitle">Phases (0-{PHASE_COUNT - 1})</h3>
      <ul className="phase-list">
        {phase.phases.map((p) => (
          <li key={p.id} className="phase-list__item">
            <span className="phase-list__id">{p.id}</span>
            <span className="phase-list__name">{p.name}</span>
            <span className="phase-list__timing">
              {p.entered_at
                ? formatDurationMs(p.duration_ms ?? 0)
                : "not reached"}
            </span>
            {p.errors.length > 0 ? (
              <ul className="phase-list__errors">
                {p.errors.map((e, i) => (
                  <li key={i} className="phase-list__error">
                    {e}
                  </li>
                ))}
              </ul>
            ) : null}
          </li>
        ))}
      </ul>
    </section>
  );
}

function PhaseTrail({
  trail,
}: {
  trail: PhaseExplorerState["trail"];
}): JSX.Element {
  if (trail.length === 0) {
    return <p className="muted">No phase transitions recorded yet.</p>;
  }
  return (
    <ol className="phase-trail" aria-label="Phase transition trail">
      {trail.map((entry, i) => (
        <li key={i} className="phase-trail__entry">
          <span className="phase-trail__from">{entry.from_phase}</span>
          <span className="phase-trail__arrow" aria-hidden="true">
            &rarr;
          </span>
          <span className="phase-trail__to">
            {entry.to_phase} {entry.to_phase_name}
          </span>
          <span className="phase-trail__duration">
            {formatDurationMs(entry.duration_ms)}
          </span>
        </li>
      ))}
    </ol>
  );
}
