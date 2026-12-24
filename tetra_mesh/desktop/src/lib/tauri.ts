// Thin wrapper around the Tauri `invoke` bridge (Section 26.4).
//
// All dashboard data flows through `get_dashboard_state`; commands never return
// a whole state snapshot except that one, matching Section 24.3.

import { invoke } from "@tauri-apps/api/core";
import type {
  DashboardState,
  InitializeResponse,
  JobSubmissionForm,
  TetraMeshConfig,
} from "./types";

/** Initialise the desktop backend and return the response summary. */
export async function initializeTetraMesh(
  config: TetraMeshConfig,
): Promise<InitializeResponse> {
  const raw = await invoke<string>("initialize_tetramesh", {
    config: JSON.stringify(config),
  });
  return JSON.parse(raw) as InitializeResponse;
}

/** Submit a job from the Workload Control form. Returns the job id. */
export async function submitJob(form: JobSubmissionForm): Promise<string> {
  return invoke<string>("submit_job", { jobJson: JSON.stringify(form) });
}

/** Fetch the full dashboard snapshot. */
export async function getDashboardState(): Promise<DashboardState> {
  const raw = await invoke<string>("get_dashboard_state");
  return JSON.parse(raw) as DashboardState;
}

/** Cancel a queued job. Returns true if it was actually cancelled. */
export async function cancelJob(jobId: string): Promise<boolean> {
  return invoke<boolean>("cancel_job", { jobId });
}

/** Return this desktop's QR pairing payload (Sections 31.2, 36.4). */
export async function getPairingPayload(address?: string): Promise<string> {
  return invoke<string>("get_pairing_payload", { address: address ?? null });
}

/** Pin a worker certificate from a scanned QR payload. Returns the device id. */
export async function pairDevice(qr: string): Promise<string> {
  return invoke<string>("pair_device", { qr });
}

/** Connect to a paired worker over mutual TLS + TMP (M8). */
export async function connectWorker(
  address: string,
  deviceId: string,
): Promise<string> {
  return invoke<string>("connect_worker", {
    address,
    deviceId,
  });
}

/** Revoke a paired device immediately (Section 36.4 step 5 / M12). */
export async function revokeDevice(deviceId: string): Promise<boolean> {
  return invoke<boolean>("revoke_device", { deviceId });
}

/** Simple Mode master toggle / Pause Sharing kill-switch. */
export async function setSharingEnabled(enabled: boolean): Promise<string> {
  return invoke<string>("set_sharing_enabled", { enabled });
}

/** Run desktop warmup + connected phone warmup. */
export async function boostBoth(): Promise<string> {
  return invoke<string>("boost_both");
}

/** Reconnect trusted peers with known endpoints (no manual QR/key). */
export async function reconnectTrusted(): Promise<string> {
  return invoke<string>("reconnect_trusted");
}
