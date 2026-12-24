// Resource Monitor panel (Section 29).
//
// Local metrics + one card per remote worker + hex-enumerated slot grids
// (Section 29.5). Aggregate percentages are deliberately avoided for slot
// occupancy; the architecture requires countable slots.

import type { ResourceMonitorState } from "../lib/types";
import {
  UNKNOWN,
  formatBytes,
  formatPercent,
  formatRate,
} from "../lib/format";
import { HexSlots } from "./HexSlots";

interface ResourceMonitorProps {
  resources: ResourceMonitorState;
}

export function ResourceMonitor({
  resources,
}: ResourceMonitorProps): JSX.Element {
  const { local, remotes, cpu_core_slots, job_slots } = resources;

  return (
    <section className="panel panel--resource-monitor" aria-label="Resource Monitor">
      <h2 className="panel__title">Resource Monitor</h2>

      <h3 className="panel__subtitle">LOCAL RESOURCES</h3>
      <dl className="metric-grid">
        <Metric label="Local logical CPUs" value={String(local.logical_cpus)} />
        <Metric label="CPU" value={formatPercent(local.cpu_usage_pct)} />
        <Metric
          label="CPU (system)"
          value={formatPercent(local.cpu_usage_system_pct)}
        />
        <Metric
          label="Memory used"
          value={formatPercent(local.memory_usage_pct)}
        />
        <Metric label="Memory (RSS)" value={formatBytes(local.memory_rss_bytes)} />
        <Metric
          label="Memory available"
          value={
            local.memory_available_bytes > 0
              ? formatBytes(local.memory_available_bytes)
              : UNKNOWN
          }
        />
        <Metric
          label="Memory total"
          value={formatBytes(local.memory_total_bytes)}
        />
        <Metric label="Active jobs" value={String(local.active_jobs)} />
        <Metric label="Queued jobs" value={String(local.queued_jobs)} />
        <Metric label="Net RX" value={formatRate(local.network_rx_bytes_s)} />
        <Metric label="Net TX" value={formatRate(local.network_tx_bytes_s)} />
      </dl>

      <h3 className="panel__subtitle">CPU core slots</h3>
      <HexSlots slots={cpu_core_slots} label="CPU core occupancy" />

      <h3 className="panel__subtitle">Job slots</h3>
      <HexSlots slots={job_slots} label="Job slot occupancy" />

      <h3 className="panel__subtitle">TETRAMESH REMOTE RESOURCES</h3>
      {remotes.length === 0 ? (
        <p className="muted">No remote workers connected.</p>
      ) : (
        <ul className="remote-list">
          {remotes.map((r) => (
            <li key={r.device_id} className="remote-list__item">
              <span className="remote-list__name">
                {r.device_name || r.device_id_short}
              </span>
              <span>{r.online ? r.worker_status : "offline"}</span>
              <span>
                {r.cpu_usage_pct === null
                  ? UNKNOWN
                  : formatPercent(r.cpu_usage_pct)}{" "}
                CPU
              </span>
              <span>
                {r.memory_available_bytes === null
                  ? UNKNOWN
                  : formatBytes(r.memory_available_bytes)}{" "}
                RAM free
              </span>
              <span>
                Cores: {r.cpu_cores === null ? UNKNOWN : String(r.cpu_cores)}
              </span>
              <span>
                Jobs: {r.active_jobs} active / {r.completed_jobs} completed
              </span>
              <span>
                Temperature:{" "}
                {r.temperature_c === null
                  ? "Unavailable"
                  : `${r.temperature_c.toFixed(1)} °C`}
              </span>
              <span>
                Battery:{" "}
                {r.battery_pct === undefined ? UNKNOWN : `${r.battery_pct}%`}
              </span>
              <span>Thermal: {r.thermal_state}</span>
              <span>{r.network_latency_ms.toFixed(1)} ms RTT</span>
            </li>
          ))}
        </ul>
      )}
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
