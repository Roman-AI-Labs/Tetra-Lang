// TetraMesh PhaseLink Dashboard — Simple Mode by default with an Advanced /
// Diagnostics drawer containing the detailed panels.

import { useCallback, useEffect, useRef, useState } from "react";
import type {
  DashboardState,
  JobSubmissionForm,
  TransportPreferences,
} from "./lib/types";
import {
  initializeTetraMesh,
  submitJob,
  cancelJob,
  revokeDevice,
  setSharingEnabled,
  boostBoth,
} from "./lib/tauri";
import { useDashboardState } from "./hooks/useDashboardState";
import { PhaseExplorer } from "./components/PhaseExplorer";
import { ResourceMonitor } from "./components/ResourceMonitor";
import { RemoteResources } from "./components/RemoteResources";
import { BenchmarkPanel } from "./components/BenchmarkPanel";
import { WorkloadControl } from "./components/WorkloadControl";
import { ConnectionControl } from "./components/ConnectionControl";
import { AdaptiveTransport } from "./components/AdaptiveTransport";
import { MainDashboard } from "./components/MainDashboard";
import { RecoveryHistory } from "./components/RecoveryHistory";
import { TopologyMap } from "./components/TopologyMap";
import { formatBytes } from "./lib/format";

export function App(): JSX.Element {
  const [initError, setInitError] = useState<string | null>(null);
  const [enabled, setEnabled] = useState(false);
  const [boostResult, setBoostResult] = useState("Ready");
  const [boostBusy, setBoostBusy] = useState(false);
  const initRef = useRef(false);

  // Initialise the backend once on mount (Section 24.3 initialize_tetramesh).
  useEffect(() => {
    if (initRef.current) {
      return;
    }
    initRef.current = true;
    const config = {
      device_id:
        globalThis.crypto?.randomUUID?.() ?? `desktop-${Date.now()}`,
      device_name: "TetraMesh Desktop",
    };
    initializeTetraMesh(config)
      .then(() => setEnabled(true))
      .catch((e) =>
        setInitError(typeof e === "string" ? e : String(e)),
      );
  }, []);

  const { state, error } = useDashboardState(enabled);

  const handleSubmit = useCallback(async (form: JobSubmissionForm) => {
    await submitJob(form);
  }, []);

  const handleCancel = useCallback(async (jobId: string) => {
    await cancelJob(jobId);
  }, []);

  const handleRevoke = useCallback(async (deviceId: string) => {
    await revokeDevice(deviceId);
  }, []);

  const handlePreferences = useCallback(
    (_prefs: TransportPreferences) => {
      // Preferences are surfaced in the transport panel. Persisting them is a
      // backend concern handled by a dedicated command in a later milestone;
      // the panel remains the source of truth for the current snapshot.
    },
    [],
  );

  const handleSharing = useCallback(async (next: boolean) => {
    try {
      await setSharingEnabled(next);
    } catch (e) {
      setInitError(typeof e === "string" ? e : String(e));
    }
  }, []);

  const handleBoostBoth = useCallback(async () => {
    setBoostBusy(true);
    try {
      const raw = await boostBoth();
      const parsed = JSON.parse(raw) as { summary?: string };
      setBoostResult(parsed.summary ?? raw);
    } catch (e) {
      setBoostResult(`Boost failed: ${typeof e === "string" ? e : String(e)}`);
    } finally {
      setBoostBusy(false);
    }
  }, []);

  if (initError) {
    return (
      <main className="app app--error">
        <h1>TetraMesh</h1>
        <p>Failed to initialise the backend: {initError}</p>
      </main>
    );
  }

  return (
    <main className="app">
      <header className="app__header">
        <h1 className="app__title">TetraMesh — Simple Mode</h1>
        {state ? (
          <span className="app__phase">
            {state.simple.status_line}
          </span>
        ) : (
          <span className="app__phase muted">Connecting…</span>
        )}
      </header>

      {error ? <p className="app__error">Backend error: {error}</p> : null}

      {state ? (
        <>
          <section className="panel panel--simple" aria-label="Simple Mode">
            <div style={{ display: "flex", justifyContent: "space-between", gap: 16, alignItems: "center" }}>
              <div>
                <h2 className="panel__title">Auto-Boost &amp; Share</h2>
                <p className="muted">
                  Automatically warms this computer and shares compute with trusted phones.
                </p>
              </div>
              <label style={{ display: "inline-flex", alignItems: "center", gap: 8, cursor: "pointer" }}>
                <input
                  type="checkbox"
                  checked={state.simple.auto_boost_share}
                  onChange={(e) => handleSharing(e.target.checked)}
                  aria-label="Auto-Boost & Share"
                />
                <span>{state.simple.auto_boost_share ? "ON" : "Paused"}</span>
              </label>
            </div>
            <p className="muted" style={{ marginTop: 8 }}>
              {state.simple.warmup_summary ?? "Warmup: pending"}
            </p>
          </section>

          <div className="dashboard-grid" style={{ marginTop: 16 }}>
            <section className="panel" aria-label="Phone Link">
              <h2 className="panel__title">Phone Link</h2>
              <h3 style={{ margin: "4px 0" }}>
                {state.simple.phone
                  ? `${state.simple.phone.device_name} · ${
                      (state.simple.phone.transport ?? "unknown").toUpperCase()
                    } · ${state.simple.phone.status}`
                  : "No phone connected"}
              </h3>
              <p className="muted">
                {state.simple.phone
                  ? `${state.simple.phone.trusted ? "Trusted" : "Not trusted"} · ${
                      state.simple.phone.rtt_ms !== null
                        ? `${state.simple.phone.rtt_ms.toFixed(1)} ms RTT`
                        : "RTT unknown"
                    }`
                  : "Plug in USB or pair a phone in Advanced / Diagnostics."}
              </p>
              <button type="button" onClick={handleBoostBoth} disabled={boostBusy}>
                {boostBusy ? "Boosting…" : "Boost Both"}
              </button>
              <span className="muted" style={{ marginLeft: 10 }}>
                {boostResult}
              </span>
            </section>

            <section className="panel" aria-label="Shared Resources">
              <h2 className="panel__title">Shared Resources</h2>
              <h3 style={{ margin: "4px 0" }}>
                {state.simple.total_cores === null
                  ? "Unknown cores"
                  : `${state.simple.total_cores} cores`}
                {" · "}
                {state.simple.total_memory_bytes === null
                  ? "Unknown RAM"
                  : formatBytes(state.simple.total_memory_bytes)}
                {state.simple.online_workers > 0
                  ? ` + ${state.simple.online_workers} phone worker${
                      state.simple.online_workers > 1 ? "s" : ""
                    }`
                  : ""}
              </h3>
              <p className="muted">
                Local + connected workers · measured availability.{" "}
                {state.simple.sharing_paused
                  ? "Sharing paused — jobs run locally only."
                  : "Sharing automatically — allowlisted jobs route by cost/RTT."}
              </p>
            </section>
          </div>

          <div style={{ marginTop: 16 }}>
            <RemoteResources resources={state.resources} />
          </div>

          <div style={{ marginTop: 16 }}>
            <BenchmarkPanel
              benchmark={state.benchmark}
              session={state.session}
              activeDistributedJobs={state.resources.cluster.active_distributed_jobs}
              workerState={
                state.resources.remotes.find((r) => r.online)
                  ? `${state.resources.remotes.find((r) => r.online)?.device_name ?? "worker"} · ${
                      state.resources.remotes.find((r) => r.online)?.worker_status ?? "ready"
                    }`
                  : "No worker connected"
              }
              workerCpuPct={
                state.resources.remotes.find((r) => r.online)?.cpu_usage_pct ?? null
              }
              workerMemoryPct={
                state.resources.remotes.find((r) => r.online)?.memory_usage_pct ?? null
              }
              workerTemperatureC={
                state.resources.remotes.find((r) => r.online)?.temperature_c ?? null
              }
            />
          </div>

          <details style={{ marginTop: 20 }}>
            <summary style={{ cursor: "pointer", padding: "8px 0" }}>
              Advanced / Diagnostics
            </summary>
            <DashboardLayout state={state}>
              <WorkloadControl
                jobs={state.jobs}
                onSubmit={handleSubmit}
                onCancel={handleCancel}
              />
              <PhaseExplorer phase={state.phase} />
              <ResourceMonitor resources={state.resources} />
              <ConnectionControl
                connections={state.connections}
                onRevoke={handleRevoke}
              />
              <AdaptiveTransport
                transport={state.transport}
                onPreferencesChange={handlePreferences}
              />
              <TopologyMap topology={state.topology} />
              <RecoveryHistory entries={state.recovery_history ?? []} />
              <MainDashboard
                session={state.session}
                tetrakernel={state.tetrakernel}
                generatedAt={state.generated_at}
                desktopVersion={state.desktop_version}
              />
            </DashboardLayout>
          </details>
        </>
      ) : (
        <p className="muted">Waiting for dashboard state…</p>
      )}
    </main>
  );
}

function DashboardLayout({
  state,
  children,
}: {
  state: DashboardState;
  children: React.ReactNode;
}): JSX.Element {
  // Snapshot sequence is surfaced so out-of-order rendering is observable.
  return (
    <div className="dashboard-layout" data-snapshot-seq={state.snapshot_seq}>
      <div className="dashboard-grid">{children}</div>
    </div>
  );
}
