// Multi-device star topology map (Section 34.7, M15).
//
// Coordinator at the centre, connected workers in orbit. Edge colour encodes
// transport (blue = USB, green = Wi-Fi, grey = other) and thickness scales with
// measured throughput when available. Unmeasured values render as Unknown.

import type { TopologyState } from "../lib/types";
import { UNKNOWN, formatBytes, formatRate } from "../lib/format";

interface TopologyMapProps {
  topology: TopologyState;
}

export function TopologyMap({ topology }: TopologyMapProps): JSX.Element {
  const { coordinator, workers, edges, aggregate } = topology;
  const width = 360;
  const height = 260;
  const cx = width / 2;
  const cy = height / 2;
  const radius = 90;
  const positions = workers.map((worker, index) => {
    const angle = (2 * Math.PI * index) / Math.max(workers.length, 1) - Math.PI / 2;
    return {
      worker,
      x: cx + radius * Math.cos(angle),
      y: cy + radius * Math.sin(angle),
    };
  });

  const edgeFor = (workerId: string) =>
    edges.find((edge) => edge.to_device_id === workerId);

  return (
    <section className="panel panel--topology" aria-label="Topology Map">
      <h2 className="panel__title">Topology</h2>
      <svg
        viewBox={`0 0 ${width} ${height}`}
        role="img"
        aria-label="Coordinator and worker topology"
        style={{ width: "100%", height: "auto" }}
      >
        {positions.map(({ worker, x, y }) => {
          const edge = edgeFor(worker.device_id);
          const transport = edge?.transport ?? "unknown";
          const color =
            transport === "usb"
              ? "#2f6fed"
              : transport === "wifi"
                ? "#2e9d57"
                : "#8a8f98";
          const throughput = edge?.throughput_bytes_s ?? null;
          const strokeWidth =
            throughput === null
              ? 1.5
              : Math.max(1.5, Math.min(6, Math.log10(throughput + 1)));
          return (
            <line
              key={`edge-${worker.device_id}`}
              x1={cx}
              y1={cy}
              x2={x}
              y2={y}
              stroke={color}
              strokeWidth={strokeWidth}
              strokeDasharray={throughput === null ? "4 3" : undefined}
            />
          );
        })}
        <circle cx={cx} cy={cy} r={22} fill="#1f2937" />
        <text x={cx} y={cy + 34} textAnchor="middle" fontSize="11">
          {coordinator.device_name}
        </text>
        {positions.map(({ worker, x, y }) => (
          <g key={`node-${worker.device_id}`}>
            <circle cx={x} cy={y} r={16} fill="#e5e7eb" stroke="#374151" />
            <text x={x} y={y + 28} textAnchor="middle" fontSize="10">
              {worker.device_name}
            </text>
          </g>
        ))}
      </svg>

      <dl className="metric-grid">
        <Metric
          label="Cluster cores"
          value={
            aggregate.total_cluster_cores === null
              ? UNKNOWN
              : String(aggregate.total_cluster_cores)
          }
        />
        <Metric
          label="Cluster memory"
          value={
            aggregate.total_cluster_memory_bytes === null
              ? UNKNOWN
              : formatBytes(aggregate.total_cluster_memory_bytes)
          }
        />
        <Metric
          label="Active jobs"
          value={String(aggregate.total_active_jobs)}
        />
        <Metric
          label="Aggregate throughput"
          value={
            aggregate.aggregate_throughput_bytes_s === null
              ? UNKNOWN
              : formatRate(aggregate.aggregate_throughput_bytes_s)
          }
        />
      </dl>

      {workers.length === 0 ? (
        <p className="muted">No remote workers connected.</p>
      ) : (
        <ul className="topology-list">
          {workers.map((worker) => (
            <li key={worker.device_id} className="topology-list__item">
              <span>{worker.device_name}</span>
              <span>{worker.device_id_short}</span>
              <span>{worker.transport ?? UNKNOWN}</span>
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
