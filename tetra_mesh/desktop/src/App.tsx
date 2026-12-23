// TetraMesh PhaseLink Dashboard — top-level layout (Section 26.4).
//
//  <DashboardLayout>
//    <PhaseTrail .../>
//    <GridLayout> panels </GridLayout>
//    <AdaptiveTransportPanel />
//    <MainDashboardPanel />
//  </DashboardLayout>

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
} from "./lib/tauri";
import { useDashboardState } from "./hooks/useDashboardState";
import { PhaseExplorer } from "./components/PhaseExplorer";
import { ResourceMonitor } from "./components/ResourceMonitor";
import { WorkloadControl } from "./components/WorkloadControl";
import { ConnectionControl } from "./components/ConnectionControl";
import { AdaptiveTransport } from "./components/AdaptiveTransport";
import { MainDashboard } from "./components/MainDashboard";
import { RecoveryHistory } from "./components/RecoveryHistory";
import { TopologyMap } from "./components/TopologyMap";

export function App(): JSX.Element {
  const [initError, setInitError] = useState<string | null>(null);
  const [enabled, setEnabled] = useState(false);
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
        <h1 className="app__title">TetraMesh \u2014 PhaseLink</h1>
        {state ? (
          <span className="app__phase">
            Phase {state.phase.current_phase}{" "}
            {state.phase.current_phase_name}
          </span>
        ) : (
          <span className="app__phase muted">Connecting\u2026</span>
        )}
      </header>

      {error ? <p className="app__error">Backend error: {error}</p> : null}

      {state ? (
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
      ) : (
        <p className="muted">Waiting for dashboard state\u2026</p>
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
