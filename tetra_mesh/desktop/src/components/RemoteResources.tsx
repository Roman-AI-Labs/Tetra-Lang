// TETRAMESH REMOTE RESOURCES panel: local resources, remote Android worker
// telemetry, and cluster summary. Remote CPU cores are always labelled as
// remote user-space worker telemetry, never as local Linux scheduler CPUs.

import type {
  ClusterSummary,
  LocalResourceSnapshot,
  RemoteResourceSnapshot,
  ResourceMonitorState,
} from "../lib/types";
import {
  UNKNOWN,
  formatBytes,
  formatDurationMs,
  formatPercent,
  formatRate,
} from "../lib/format";

interface RemoteResourcesProps {
  resources: ResourceMonitorState;
}

export function RemoteResources({ resources }: RemoteResourcesProps): JSX.Element {
  const { local, remotes, cluster } = resources;
  return (
    <section
      className="panel panel--remote-resources"
      aria-label="TETRAMESH REMOTE RESOURCES"
    >
      <h2 className="panel__title">TETRAMESH REMOTE RESOURCES</h2>
      <div className="resource-columns">
        <div>
          <h3 className="panel__subtitle">LOCAL RESOURCES</h3>
          <LocalResources local={local} />
        </div>
        <div>
          <h3 className="panel__subtitle">REMOTE RESOURCES</h3>
          {remotes.length === 0 ? (
            <p className="muted">
              No trusted Android workers connected. Connect over USB or pair a
              device to see its reported resources automatically.
            </p>
          ) : (
            <div className="remote-cards">
              {remotes.map((r) => (
                <RemoteCard key={r.device_id} remote={r} />
              ))}
            </div>
          )}
        </div>
        <div>
          <h3 className="panel__subtitle">CLUSTER SUMMARY</h3>
          <ClusterResources cluster={cluster} />
          <p className="muted" style={{ fontSize: 11, marginTop: 8 }}>
            Remote Android cores are user-space worker telemetry, never local
            Linux scheduler CPUs.
          </p>
        </div>
      </div>
    </section>
  );
}

function LocalResources({
  local,
}: {
  local: LocalResourceSnapshot;
}): JSX.Element {
  return (
    <dl className="metric-grid">
      <Metric label="Local logical CPUs" value={String(local.logical_cpus)} />
      <Metric label="Local CPU (process)" value={formatPercent(local.cpu_usage_pct)} />
      <Metric
        label="Local CPU (system)"
        value={formatPercent(local.cpu_usage_system_pct)}
      />
      <Metric
        label="Local memory used"
        value={formatPercent(local.memory_usage_pct)}
      />
      <Metric
        label="Local memory available"
        value={
          local.memory_available_bytes > 0
            ? formatBytes(local.memory_available_bytes)
            : UNKNOWN
        }
      />
      <Metric
        label="Local memory total"
        value={formatBytes(local.memory_total_bytes)}
      />
    </dl>
  );
}

function ClusterResources({
  cluster,
}: {
  cluster: ClusterSummary;
}): JSX.Element {
  return (
    <dl className="metric-grid">
      <Metric label="Local logical CPUs" value={String(cluster.local_logical_cpus)} />
      <Metric
        label="Remote logical CPUs"
        value={
          cluster.remote_logical_cpus === null
            ? UNKNOWN
            : String(cluster.remote_logical_cpus)
        }
      />
      <Metric
        label="Total reported cluster CPUs"
        value={
          cluster.total_reported_cluster_cpus === null
            ? UNKNOWN
            : String(cluster.total_reported_cluster_cpus)
        }
      />
      <Metric
        label="Connected remote devices"
        value={String(cluster.connected_remote_devices)}
      />
      <Metric
        label="Available worker capacity"
        value={String(cluster.available_worker_capacity)}
      />
      <Metric
        label="Active distributed jobs"
        value={String(cluster.active_distributed_jobs)}
      />
      <Metric
        label="Local memory available"
        value={formatBytes(cluster.local_memory_available_bytes)}
      />
      <Metric
        label="Remote memory available"
        value={formatBytes(cluster.remote_memory_available_bytes)}
      />
      <Metric
        label="Total reported cluster memory"
        value={formatBytes(cluster.total_reported_cluster_memory_bytes)}
      />
    </dl>
  );
}

function RemoteCard({
  remote: r,
}: {
  remote: RemoteResourceSnapshot;
}): JSX.Element {
  const online = r.online !== false;
  const temperature =
    r.temperature_c === null || r.temperature_c === undefined
      ? "Unavailable"
      : `${r.temperature_c.toFixed(1)} °C`;
  return (
    <article className={`remote-card ${online ? "" : "remote-card--offline"}`}>
      <header className="remote-card__header">
        <strong>{r.device_name || r.device_id_short || r.device_id}</strong>
        <span className={`pill ${online ? "pill--ok" : "pill--bad"}`}>
          {r.worker_status || (online ? "ready" : "offline")}
        </span>
      </header>
      <div className="remote-card__meta">
        {r.device_id} · {(r.transport ?? "unknown").toUpperCase()} ·{" "}
        {r.arch ?? UNKNOWN} ·{" "}
        {r.cpu_cores === null ? UNKNOWN : String(r.cpu_cores)} reported logical
        CPUs
      </div>
      <dl className="metric-grid">
        <Metric
          label="CPU utilisation (remote)"
          value={formatPercent(r.cpu_usage_pct)}
        />
        <Metric
          label="Per-core sampling"
          value={
            !online
              ? "Offline"
              : r.per_core_cpu_usage_pct.length > 0
                ? `${r.per_core_cpu_usage_pct.length} cores sampled`
                : "Unavailable"
          }
        />
        <Metric
          label="Available memory"
          value={formatBytes(r.memory_available_bytes)}
        />
        <Metric
          label="Memory utilisation"
          value={formatPercent(r.memory_usage_pct)}
        />
        <Metric label="Current remote jobs" value={String(r.active_jobs)} />
        <Metric label="Completed jobs" value={String(r.completed_jobs)} />
        <Metric
          label="Worker execution time"
          value={formatDurationMs(r.worker_execution_time_ms)}
        />
        <Metric
          label="Transport RTT"
          value={
            r.network_latency_ms > 0
              ? `${r.network_latency_ms.toFixed(1)} ms`
              : UNKNOWN
          }
        />
        <Metric
          label="Measured throughput"
          value={
            r.network_throughput_bytes_s === null
              ? "Not measured yet"
              : formatRate(r.network_throughput_bytes_s)
          }
        />
        <Metric label="Temperature" value={temperature} />
        <Metric
          label="Network RX"
          value={
            r.network_rx_bytes_s === null
              ? "Not measured"
              : formatRate(r.network_rx_bytes_s)
          }
        />
        <Metric
          label="Network TX"
          value={
            r.network_tx_bytes_s === null
              ? "Not measured"
              : formatRate(r.network_tx_bytes_s)
          }
        />
        <Metric
          label="Battery"
          value={
            r.battery_pct === undefined ? UNKNOWN : `${r.battery_pct}%`
          }
        />
        <Metric label="Thermal state" value={r.thermal_state} />
        <Metric label="Memory total" value={formatBytes(r.memory_total_bytes)} />
        <Metric
          label="Reliability"
          value={r.worker_reliability.toFixed(2)}
        />
      </dl>
      <div className="remote-card__section">
        <span className="muted">Aggregate CPU utilisation (remote)</span>
        {online ? (
          <UsageBar pct={r.cpu_usage_pct} />
        ) : (
          <span className="muted">Offline — active utilisation graph removed.</span>
        )}
      </div>
      <div className="remote-card__section">
        <span className="muted">Per-core CPU utilisation (remote)</span>
        {!online ? (
          <span className="muted">Offline — active utilisation graph removed.</span>
        ) : r.per_core_cpu_usage_pct.length === 0 ? (
          <span className="muted">
            Per-core utilisation unavailable — aggregate utilisation is shown
            above.
          </span>
        ) : (
          <div className="core-grid" aria-label="Remote per-core CPU utilisation">
            {r.per_core_cpu_usage_pct.map((pct, index) => (
              <CoreCell key={index} index={index} pct={pct} />
            ))}
          </div>
        )}
      </div>
      <div className="remote-card__section">
        <span className="muted">Memory utilisation (remote)</span>
        {online ? (
          <UsageBar pct={r.memory_usage_pct} />
        ) : (
          <span className="muted">
            Last known: {formatPercent(r.memory_usage_pct)}
          </span>
        )}
      </div>
      <div className="remote-card__timestamp muted">
        Last sample: {r.timestamp || UNKNOWN}
      </div>
    </article>
  );
}

function UsageBar({ pct }: { pct: number | null }): JSX.Element {
  if (pct === null || !Number.isFinite(pct)) {
    return <span className="muted">Unknown</span>;
  }
  const clamped = Math.max(0, Math.min(100, pct));
  return (
    <div className="usage-bar" role="progressbar" aria-valuenow={clamped}>
      <span style={{ width: `${clamped.toFixed(1)}%` }} />
    </div>
  );
}

function CoreCell({ index, pct }: { index: number; pct: number }): JSX.Element {
  const clamped = Math.max(0, Math.min(100, Number.isFinite(pct) ? pct : 0));
  return (
    <div className="core-cell" title={`Remote core ${index}: ${clamped.toFixed(1)}%`}>
      <span className="core-cell__fill" style={{ height: `${clamped.toFixed(1)}%` }} />
      <span className="core-cell__label">
        C{index}
        <br />
        {Math.round(clamped)}%
      </span>
    </div>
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
