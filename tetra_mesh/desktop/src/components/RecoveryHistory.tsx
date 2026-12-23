// Recovery History panel (Section 33.7 / M12).
//
// Displays the recovery audit trail produced by the backend RecoveryManager:
// failure class/source, affected jobs, strategy, outcome and duration. An empty
// list renders an explicit "No recoveries recorded" state (Section 26.2).

import type { RecoveryHistoryEntry } from "../lib/types";
import { formatClock, formatDurationMs } from "../lib/format";

interface RecoveryHistoryProps {
  entries: RecoveryHistoryEntry[];
}

export function RecoveryHistory({
  entries,
}: RecoveryHistoryProps): JSX.Element {
  return (
    <section
      className="panel panel--recovery-history"
      aria-label="Recovery History"
    >
      <h2 className="panel__title">Recovery History</h2>
      {entries.length === 0 ? (
        <p className="muted">No recoveries recorded.</p>
      ) : (
        <div className="table-scroll">
          <table className="recovery-table">
            <thead>
              <tr>
                <th>Time</th>
                <th>Class</th>
                <th>Source</th>
                <th>Jobs</th>
                <th>Strategy</th>
                <th>Outcome</th>
                <th>Duration</th>
              </tr>
            </thead>
            <tbody>
              {entries.map((entry, i) => (
                <tr key={entry.timestamp + i}>
                  <td>{formatClock(entry.timestamp)}</td>
                  <td>{entry.failure_class}</td>
                  <td>{entry.failure_source}</td>
                  <td>{entry.affected_jobs.join(", ") || "\u2014"}</td>
                  <td>{entry.strategy_applied}</td>
                  <td>{entry.outcome}</td>
                  <td>{formatDurationMs(entry.duration_ms)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}
