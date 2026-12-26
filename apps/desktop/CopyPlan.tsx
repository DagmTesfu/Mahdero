import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Folder } from "./Folders";

type Review = {
  id: string;
  folder: string;
  copies: { source: string; target: string; bytes: number }[];
};
type Props = {
  files: { grant: string; id: string; root: string; name: string }[];
  destinations: Folder[];
  close: () => void;
};

export function CopyPlan({ files, destinations, close }: Props) {
  const [destination, setDestination] = useState("");
  const [name, setName] = useState("");
  const [review, setReview] = useState<Review>();
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);

  async function prepare() {
    setBusy(true);
    setStatus("");
    try {
      setReview(
        await invoke<Review>("prepare_plan", {
          files: files.map((f) => [f.grant, f.id]),
          destination,
          name,
        }),
      );
    } catch (error) {
      setStatus(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function decide(approve: boolean) {
    if (!review) return;
    setBusy(true);
    try {
      const approved = await invoke<boolean>("decide_plan", {
        id: review.id,
        approve,
      });
      setStatus(
        approved
          ? "Plan approved. No files were written."
          : "Plan rejected. No files were written.",
      );
    } catch (error) {
      setStatus(String(error));
    } finally {
      setDone(true);
      setBusy(false);
    }
  }

  return (
    <section className="settings plan">
      <h1>{review ? "Review copy plan" : "Plan copies"}</h1>
      {!review ? (
        <>
          <p>Selected files</p>
          <ul>
            {files.map((f) => (
              <li key={f.id}>
                {f.root}\{f.name}
              </li>
            ))}
          </ul>
          {destinations.length ? (
            <>
              <label htmlFor="destination">Destination folder</label>
              <select
                id="destination"
                value={destination}
                onChange={(e) => setDestination(e.target.value)}
              >
                <option value="">Choose a destination</option>
                {destinations.map((f) => (
                  <option key={f.id} value={f.id}>
                    {f.path}
                  </option>
                ))}
              </select>
              <label htmlFor="pack">New folder name</label>
              <input
                id="pack"
                maxLength={80}
                value={name}
                onChange={(e) => setName(e.target.value)}
              />
              <button
                disabled={busy || !name.trim() || !destination}
                onClick={prepare}
              >
                Review plan
              </button>
            </>
          ) : (
            <p>Enable a copy destination when choosing a folder in Folders.</p>
          )}
        </>
      ) : (
        <>
          <p>Create folder</p>
          <strong>{review.folder}</strong>
          {review.copies.map((c) => (
            <div key={c.target} className="card">
              <small>Copy from · {c.bytes} bytes</small>
              {c.source}
              <small>Copy to</small>
              {c.target}
            </div>
          ))}
          {!done && (
            <>
              <p>
                Review expires in five minutes. Approval records your decision
                only.
              </p>
              <div className="actions">
                <button disabled={busy} onClick={() => decide(true)}>
                  Approve plan
                </button>
                <button disabled={busy} onClick={() => decide(false)}>
                  Reject plan
                </button>
              </div>
            </>
          )}
        </>
      )}
      <p role="status">{status}</p>
      <button disabled={busy} onClick={close}>
        Back to workspace
      </button>
    </section>
  );
}
