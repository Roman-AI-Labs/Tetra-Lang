// Main Dashboard summary panel (Section 27).
//
// The top-level session summary: duration, role, job counts, data transferred,
// CPU time, and the headline measured average speedup. When no jobs have
// completed the speedup shows the explicit "Unknown" state (Section 26.2).

import type { SessionStats, TetrakernelStatus } from "../lib/types";
import {
  formatBytes,
  formatDurationMs,
  formatRate,
  formatRole,
  formatSpeedup,
  UNKNOWN,
} from "../lib/format";

interface MainDashboardProps {
  session: SessionStats;
  tetrakernel: TetrakernelStatus;
  generatedAt: string;
  desktopVersion: string;
}

export function MainDashboard({
  session,
  tetrakernel,
  generatedAt,
  desktopVersion,
}: MainDashboardProps): JSX.Element {
  return (
    <section className="panel panel--main-dashboard" aria-label="Main Dashboard">
      <h2 className="panel__title">Session</h2>

      <div className="headline">
        <div className="headline__metric">
          <span className="headline__value">
            {formatSpeedup(session.average_speedup)}
          </span>
          <span className="headline__label">Measured speedup</span>
        </div>
        <div className="headline__meta">
          <span>Role: {formatRole(session.role)}</span>
          <span>Duration: {formatDurationMs(session.session_duration_ms)}</span>
        </div>
      </div>

      <dl className="metric-grid">
        <Metric label="Jobs submitted" value={String(session.total_jobs_submitted)} />
        <Metric label="Jobs completed" value={String(session.total_jobs_completed)} />
        <Metric label="Jobs failed" value={String(session.total_jobs_failed)} />
        <Metric
          label="Data transferred"
          value={formatBytes(session.total_bytes_transferred)}
        />
        <Metric
          label="CPU time (local)"
          value={formatDurationMs(session.total_cpu_time_local_ms)}
        />
        <Metric
          label="CPU time (remote)"
          value={formatDurationMs(session.total_cpu_time_remote_ms)}
        />
        <Metric label="Workers" value={String(session.worker_count)} />
        <Metric label="Workers online" value={String(session.workers_connected)} />
        <Metric
          label="TetraKernel"
          value={
            tetrakernel.available
              ? `Active ${tetrakernel.version ?? ""}`.trim()
              : tetrakernel.kill_switch_active
                ? "Disabled (kill-switch)"
                : "Software fallback"
          }
        />
        <Metric
          label="Cluster cores"
          value={
            session.total_cluster_cores === null
              ? UNKNOWN
              : String(session.total_cluster_cores)
          }
        />
        <Metric
          label="Cluster memory"
          value={
            session.total_cluster_memory_bytes === null
              ? UNKNOWN
              : formatBytes(session.total_cluster_memory_bytes)
          }
        />
        <Metric
          label="Active jobs (cluster)"
          value={String(session.total_active_jobs)}
        />
        <Metric
          label="Aggregate throughput"
          value={
            session.aggregate_throughput_bytes_s === null
              ? UNKNOWN
              : formatRate(session.aggregate_throughput_bytes_s)
          }
        />
      </dl>

      <footer className="session-footer">
        <span>Snapshot generated {generatedAt || UNKNOWN}</span>
        <span>tetramesh-desktop v{desktopVersion}</span>
      </footer>
    </section>
  );
}

function Metric({ label, value }: { label: string; value: string }): JSX.Element {
  return (
    <div className="metric">
      <dt className="metric__label">{label}</dt>
      <dd className="metric__value">{value}</dd>
    </div>
  );
}
