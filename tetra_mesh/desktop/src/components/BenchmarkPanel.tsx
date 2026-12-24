// Distributed benchmark visibility (Section 38). Shows only measured values;
// unmeasured fields render as "Not measured" rather than synthetic numbers.

import type { BenchmarkReport, SessionStats } from "../lib/types";
import { formatDurationMs, formatPercent, formatSpeedup, UNKNOWN } from "../lib/format";

interface BenchmarkPanelProps {
  benchmark: BenchmarkReport;
  session: SessionStats;
  activeDistributedJobs: number;
  workerState: string;
  workerCpuPct: number | null;
  workerMemoryPct: number | null;
  workerTemperatureC: number | null;
}

export function BenchmarkPanel({
  benchmark,
  session,
  activeDistributedJobs,
  workerState,
  workerCpuPct,
  workerMemoryPct,
  workerTemperatureC,
}: BenchmarkPanelProps): JSX.Element {
  const ms = (value: number | null | undefined): string =>
    value === null || value === undefined ? "Not measured" : formatDurationMs(value);
  const verified = (value: boolean | null | undefined): string =>
    value === null || value === undefined ? "Not run" : value ? "Yes" : "No";
  return (
    <section className="panel panel--benchmark" aria-label="Distributed Benchmark">
      <h2 className="panel__title">Distributed Benchmark</h2>
      <p className="muted">
        {benchmark.timestamp
          ? `Last run: ${benchmark.timestamp}${benchmark.workload ? ` · ${benchmark.workload}` : ""}`
          : "Not run yet"}
      </p>
      <dl className="metric-grid">
        <Metric label="Active distributed jobs" value={String(activeDistributedJobs)} />
        <Metric label="Completed jobs" value={String(session.total_jobs_completed)} />
        <Metric label="Failed jobs" value={String(session.total_jobs_failed)} />
        <Metric label="Local execution (median)" value={ms(benchmark.local_median_ms)} />
        <Metric label="Remote execution (median)" value={ms(benchmark.remote_median_ms)} />
        <Metric label="Distributed execution (median)" value={ms(benchmark.combined_median_ms)} />
        <Metric
          label="Remote worker exec (median)"
          value={ms(benchmark.remote_worker_exec_median_ms)}
        />
        <Metric
          label="Combined local half (median)"
          value={ms(benchmark.combined_local_half_median_ms)}
        />
        <Metric
          label="Combined remote half (median)"
          value={ms(benchmark.combined_remote_wall_median_ms)}
        />
        <Metric
          label="Combined verification (median)"
          value={ms(benchmark.combined_verification_median_ms)}
        />
        <Metric
          label="Remote dispatch/transfer overhead"
          value={ms(benchmark.remote_dispatch_transfer_overhead_median_ms)}
        />
        <Metric
          label="Combined orchestration overhead"
          value={ms(benchmark.combined_orchestration_overhead_median_ms)}
        />
        <Metric
          label="Measured speedup (remote)"
          value={formatSpeedup(benchmark.speedup_remote)}
        />
        <Metric
          label="Measured speedup (combined)"
          value={formatSpeedup(benchmark.speedup_combined)}
        />
        <Metric
          label="Remote checksum verified"
          value={verified(benchmark.remote_checksum_verified)}
        />
        <Metric
          label="Combined matches local"
          value={verified(benchmark.combined_matches_local)}
        />
        <Metric label="Worker connection state" value={workerState} />
        <Metric
          label="Worker CPU utilisation"
          value={
            workerCpuPct === null ? UNKNOWN : formatPercent(workerCpuPct)
          }
        />
        <Metric
          label="Worker memory utilisation"
          value={
            workerMemoryPct === null ? UNKNOWN : formatPercent(workerMemoryPct)
          }
        />
        <Metric
          label="Worker temperature"
          value={
            workerTemperatureC === null
              ? "Unavailable"
              : `${workerTemperatureC.toFixed(1)} °C`
          }
        />
        <Metric label="Benchmark timestamp" value={benchmark.timestamp ?? "Not run yet"} />
      </dl>
      {benchmark.notes.length > 0 ? (
        <p className="muted" style={{ fontSize: 11 }}>
          {benchmark.notes.join(" · ")}
        </p>
      ) : null}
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
