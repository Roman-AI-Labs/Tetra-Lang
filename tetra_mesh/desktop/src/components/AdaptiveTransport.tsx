// Adaptive Transport Manager panel (Section 32).
//
// Shows the active transport, the standby transport it would fail over to, the
// human-readable policy, the failover history, and the user preferences
// (Section 32.3). Preferences changes are pushed back via `onPreferencesChange`.

import type {
  AdaptiveTransportState,
  TransportPreferences,
  TransportPreferenceMode,
  TransportStatusView,
} from "../lib/types";
import { UNKNOWN } from "../lib/format";

interface AdaptiveTransportProps {
  transport: AdaptiveTransportState;
  onPreferencesChange: (prefs: TransportPreferences) => void;
}

const MODES: TransportPreferenceMode[] = [
  "automatic",
  "prefer_usb",
  "prefer_wifi",
  "manual",
];

export function AdaptiveTransport({
  transport,
  onPreferencesChange,
}: AdaptiveTransportProps): JSX.Element {
  return (
    <section
      className="panel panel--adaptive-transport"
      aria-label="Adaptive Transport"
    >
      <h2 className="panel__title">Adaptive Transport</h2>
      <p className="transport-policy">{transport.policy}</p>

      <div className="transport-pair">
        <TransportCard title="Active" status={transport.active} />
        <TransportCard title="Standby" status={transport.standby} />
      </div>

      <h3 className="panel__subtitle">Preferences</h3>
      <div className="prefs">
        <label className="prefs__field">
          <span>Mode</span>
          <select
            value={transport.preferences.mode}
            onChange={(e) =>
              onPreferencesChange({
                ...transport.preferences,
                mode: e.target.value as TransportPreferenceMode,
              })
            }
          >
            {MODES.map((m) => (
              <option key={m} value={m}>
                {m}
              </option>
            ))}
          </select>
        </label>

        <Toggle
          label="Automatic failover"
          checked={transport.preferences.automatic_failover}
          onChange={(v) =>
            onPreferencesChange({
              ...transport.preferences,
              automatic_failover: v,
            })
          }
        />
        <Toggle
          label="Reconnect USB"
          checked={transport.preferences.reconnect_usb}
          onChange={(v) =>
            onPreferencesChange({ ...transport.preferences, reconnect_usb: v })
          }
        />
        <Toggle
          label="Failover notifications"
          checked={transport.preferences.failover_notification}
          onChange={(v) =>
            onPreferencesChange({
              ...transport.preferences,
              failover_notification: v,
            })
          }
        />
      </div>

      <h3 className="panel__subtitle">Failover history</h3>
      {transport.failover_history.length === 0 ? (
        <p className="muted">No failovers recorded.</p>
      ) : (
        <ul className="failover-list">
          {transport.failover_history.map((ev, i) => (
            <li key={i} className="failover-list__item">
              <span>{ev.at}</span>
              <span>
                {ev.from} &rarr; {ev.to}
              </span>
              <span className="muted">{ev.reason}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function TransportCard({
  title,
  status,
}: {
  title: string;
  status: TransportStatusView | null;
}): JSX.Element {
  return (
    <div className="transport-card">
      <h4 className="transport-card__title">{title}</h4>
      {status ? (
        <>
          <div className="transport-card__kind">{status.kind}</div>
          <div className="transport-card__endpoint">{status.endpoint}</div>
          <div className={`transport-card__health health--${status.health}`}>
            {status.health}
          </div>
          <div className="transport-card__rtt">
            RTT:{" "}
            {status.rtt_ms == null ? UNKNOWN : `${status.rtt_ms.toFixed(1)} ms`}
          </div>
          <div className="transport-card__throughput">
            Throughput:{" "}
            {status.throughput_bytes_s == null
              ? UNKNOWN
              : `${status.throughput_bytes_s.toFixed(0)} B/s`}
          </div>
        </>
      ) : (
        <div className="muted">{UNKNOWN}</div>
      )}
    </div>
  );
}

function Toggle({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (value: boolean) => void;
}): JSX.Element {
  return (
    <label className="toggle">
      <input
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span>{label}</span>
    </label>
  );
}
