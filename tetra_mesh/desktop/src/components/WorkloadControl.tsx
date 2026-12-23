// Workload Control Centre (Sections 27.1, 30).
//
// - Live queue with per-job Cancel (Section 30.3).
// - Recent history table (Section 27.4).
// - Job submission form (Section 30.2) that validates input before dispatch.
// - Rolling speedup chart (Section 27.3) drawn with D3.

import { useState } from "react";
import type {
  ExecutionMode,
  JobRow,
  JobSubmissionForm,
  WorkloadControlState,
} from "../lib/types";
import { formatBytes, formatDurationMs, formatSpeedup } from "../lib/format";
import { SpeedupChart } from "./SpeedupChart";

interface WorkloadControlProps {
  jobs: WorkloadControlState;
  /** Called with the submission form; returns the new job id or an error. */
  onSubmit: (form: JobSubmissionForm) => Promise<void>;
  /** Called to cancel a queued job. */
  onCancel: (jobId: string) => Promise<void>;
}

const EXECUTION_MODES: ExecutionMode[] = [
  "Auto",
  "LocalOnly",
  "RemoteOnly",
  "Balanced",
  "Performance",
  "BatterySaver",
  "ThermalSafe",
];

export function WorkloadControl({
  jobs,
  onSubmit,
  onCancel,
}: WorkloadControlProps): JSX.Element {
  return (
    <section className="panel panel--workload-control" aria-label="Workload Control">
      <h2 className="panel__title">Workload Control</h2>

      <JobSubmissionFormView
        operations={jobs.available_operations}
        onSubmit={onSubmit}
      />

      <h3 className="panel__subtitle">Speedup (measured)</h3>
      <SpeedupChart series={jobs.speedup_series} />

      <h3 className="panel__subtitle">Queue ({jobs.queue.length})</h3>
      {jobs.queue.length === 0 ? (
        <p className="muted">No jobs queued.</p>
      ) : (
        <JobTable jobs={jobs.queue} onCancel={onCancel} cancellable />
      )}

      <h3 className="panel__subtitle">History (last {jobs.history.length})</h3>
      {jobs.history.length === 0 ? (
        <p className="muted">No completed jobs yet.</p>
      ) : (
        <JobTable jobs={jobs.history} />
      )}
    </section>
  );
}

interface SubmissionProps {
  operations: WorkloadControlState["available_operations"];
  onSubmit: (form: JobSubmissionForm) => Promise<void>;
}

function JobSubmissionFormView({
  operations,
  onSubmit,
}: SubmissionProps): JSX.Element {
  const [operation, setOperation] = useState<string>(
    operations[0]?.id ?? "sha256",
  );
  const [executionMode, setExecutionMode] = useState<ExecutionMode>("Auto");
  const [priority, setPriority] = useState<number>(128);
  const [inputKind, setInputKind] = useState<"text" | "data_uri">("text");
  const [text, setText] = useState<string>("");
  const [status, setStatus] = useState<string | null>(null);
  const [busy, setBusy] = useState<boolean>(false);

  const selected = operations.find((o) => o.id === operation);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy) {
      return;
    }
    // Client-side validation against the operation's declared input cap
    // (Section 30.2). The backend re-validates authoritatively.
    if (
      selected?.max_input_size_bytes != null &&
      new TextEncoder().encode(text).length > selected.max_input_size_bytes
    ) {
      setStatus(
        `Input exceeds the ${formatBytes(
          selected.max_input_size_bytes,
        )} limit for ${operation}.`,
      );
      return;
    }
    setBusy(true);
    setStatus(null);
    try {
      await onSubmit({
        operation,
        execution_mode: executionMode,
        priority,
        input_source: { kind: inputKind, value: text },
        custom_parameters: {},
      });
      setStatus("Job submitted.");
      setText("");
    } catch (err) {
      setStatus(typeof err === "string" ? err : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <form className="job-form" onSubmit={handleSubmit}>
      <label className="job-form__field">
        <span>Operation</span>
        <select
          value={operation}
          onChange={(e) => setOperation(e.target.value)}
        >
          {operations.map((op) => (
            <option key={op.id} value={op.id}>
              {op.display_name} ({op.id})
            </option>
          ))}
        </select>
      </label>

      <label className="job-form__field">
        <span>Execution mode</span>
        <select
          value={typeof executionMode === "string" ? executionMode : "Auto"}
          onChange={(e) => setExecutionMode(e.target.value as ExecutionMode)}
        >
          {EXECUTION_MODES.map((m) => (
            <option key={m} value={m}>
              {m}
            </option>
          ))}
        </select>
      </label>

      <label className="job-form__field">
        <span>Priority (0-255)</span>
        <input
          type="number"
          min={0}
          max={255}
          value={priority}
          onChange={(e) => setPriority(Number(e.target.value))}
        />
      </label>

      <label className="job-form__field">
        <span>Input encoding</span>
        <select
          value={inputKind}
          onChange={(e) =>
            setInputKind(e.target.value as "text" | "data_uri")
          }
        >
          <option value="text">Text</option>
          <option value="data_uri">Data URI (base64)</option>
        </select>
      </label>

      <label className="job-form__field job-form__field--wide">
        <span>
          {inputKind === "text" ? "Input (text)" : "Input (data URI)"}
        </span>
        <textarea
          value={text}
          rows={3}
          onChange={(e) => setText(e.target.value)}
          placeholder={
            inputKind === "text"
              ? "Paste input data here\u2026"
              : "data:application/octet-stream;base64,\u2026"
          }
        />
      </label>

      <button type="submit" disabled={busy}>
        {busy ? "Submitting\u2026" : "Submit job"}
      </button>

      {status ? <p className="job-form__status">{status}</p> : null}
    </form>
  );
}

interface JobTableProps {
  jobs: JobRow[];
  onCancel?: (jobId: string) => Promise<void>;
  cancellable?: boolean;
}

function JobTable({ jobs, onCancel, cancellable }: JobTableProps): JSX.Element {
  return (
    <table className="job-table">
      <thead>
        <tr>
          <th>Job</th>
          <th>Operation</th>
          <th>Status</th>
          <th>Worker</th>
          <th>Duration</th>
          <th>Speedup</th>
          <th>Verified</th>
          {cancellable ? <th /> : null}
        </tr>
      </thead>
      <tbody>
        {jobs.map((job) => (
          <tr key={job.job_id}>
            <td title={job.job_id}>{job.job_id_short}</td>
            <td>{job.operation}</td>
            <td>{job.status}</td>
            <td>{job.worker ?? "\u2014"}</td>
            <td>{formatDurationMs(job.duration_ms)}</td>
            <td>{formatSpeedup(job.speedup)}</td>
            <td>
              {job.checksum_verified === null
                ? "Pending"
                : job.checksum_verified
                  ? "Yes"
                  : "No"}
            </td>
            {cancellable ? (
              <td>
                <button
                  type="button"
                  onClick={() => {
                    if (onCancel) {
                      void onCancel(job.job_id);
                    }
                  }}
                >
                  Cancel
                </button>
              </td>
            ) : null}
          </tr>
        ))}
      </tbody>
    </table>
  );
}
