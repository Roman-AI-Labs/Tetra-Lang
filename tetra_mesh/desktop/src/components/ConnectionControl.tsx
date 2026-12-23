// Connection Control Centre (Section 31).
//
// Lists connected peers, their transport and RTT, plus the pairing history and
// the trust status of each paired device (Section 31.5). Trust revocation is
// surfaced as a distinct state, never silently hidden.

import type { ConnectionControlState } from "../lib/types";
import { formatRole, UNKNOWN } from "../lib/format";

interface ConnectionControlProps {
  connections: ConnectionControlState;
  onRevoke?: (deviceId: string) => Promise<void>;
}

export function ConnectionControl({
  connections,
  onRevoke,
}: ConnectionControlProps): JSX.Element {
  return (
    <section
      className="panel panel--connection-control"
      aria-label="Connection Control"
    >
      <h2 className="panel__title">Connection Control</h2>

      <h3 className="panel__subtitle">Connected peers</h3>
      {connections.peers.length === 0 ? (
        <p className="muted">No peers connected.</p>
      ) : (
        <ul className="peer-list">
          {connections.peers.map((peer) => (
            <li key={peer.device_id} className="peer-list__item">
              <span
                className={
                  peer.online ? "peer-dot peer-dot--online" : "peer-dot peer-dot--off"
                }
                aria-label={peer.online ? "online" : "offline"}
              />
              <span className="peer-list__name">{peer.device_name}</span>
              <span className="peer-list__id">({peer.device_id_short})</span>
              <span className="peer-list__role">{formatRole(peer.role)}</span>
              <span className="peer-list__transport">
                {peer.transport ?? UNKNOWN}
              </span>
              <span className="peer-list__rtt">
                {peer.rtt_ms == null
                  ? UNKNOWN
                  : `${peer.rtt_ms.toFixed(1)} ms`}
              </span>
            </li>
          ))}
        </ul>
      )}

      <h3 className="panel__subtitle">Pairing history</h3>
      {connections.pairing_history.length === 0 ? (
        <p className="muted">No paired devices.</p>
      ) : (
        <table className="pairing-table">
          <thead>
            <tr>
              <th>Device</th>
              <th>Name</th>
              <th>First paired</th>
              <th>Last connected</th>
              <th>Trust</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {connections.pairing_history.map((rec) => (
              <tr key={rec.device_id_short + rec.first_paired_at}>
                <td>{rec.device_id_short}</td>
                <td>{rec.device_name}</td>
                <td>{rec.first_paired_at}</td>
                <td>{rec.last_connected_at ?? UNKNOWN}</td>
                <td
                  className={
                    rec.trust_status === "revoked"
                      ? "trust trust--revoked"
                      : "trust trust--trusted"
                  }
                >
                  {rec.trust_status}
                </td>
                <td>
                  {onRevoke && rec.trust_status === "trusted" ? (
                    <button
                      type="button"
                      className="button--danger"
                      onClick={() => void onRevoke(rec.device_id)}
                    >
                      Revoke
                    </button>
                  ) : null}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}
