import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { FolderOpen, RefreshCw } from "lucide-react";

export type Folder = {
  id: string;
  path: string;
  excluded: string[];
  copy_enabled: boolean;
};
type Listing = {
  files: { id: string; name: string; error: string | null }[];
  skipped: number;
  limited: boolean;
};

function FolderCard({
  folder,
  remove,
}: {
  folder: Folder;
  remove: () => Promise<void>;
}) {
  const [listing, setListing] = useState<Listing>();
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);
  const [revoking, setRevoking] = useState(false);

  async function refresh() {
    setBusy(true);
    setListing(undefined);
    setMessage("Indexing files locally…");
    try {
      setListing(await invoke<Listing>("index_folder", { id: folder.id }));
      setMessage("");
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function revoke() {
    setRevoking(true);
    setListing(undefined);
    try {
      await remove();
    } catch (error) {
      setMessage(String(error));
      setRevoking(false);
    }
  }

  return (
    <div className="card folder">
      <h2>{folder.path}</h2>
      <small>
        {folder.copy_enabled ? "Copy destination enabled" : "Read only"}
      </small>
      {folder.excluded.length > 0 && (
        <small>Excluded names · {folder.excluded.join(", ")}</small>
      )}
      <div className="actions">
        <button disabled={busy || revoking} onClick={refresh}>
          <RefreshCw />
          {listing ? "Refresh index" : "Index folder"}
        </button>
        <button disabled={revoking} onClick={revoke}>
          Revoke access
        </button>
      </div>
      <p role="status">{message}</p>
      {listing && !revoking && (
        <>
          <p>
            {listing.files.filter((file) => !file.error).length} indexed ·{" "}
            {listing.skipped} skipped
            {listing.limited && " · 10,000 entry limit reached"}
          </p>
          <ul>
            {listing.files.map((file) => (
              <li key={file.id}>
                {file.name}
                {file.error && <small>{file.error}</small>}
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}

export function Folders() {
  const [folders, setFolders] = useState<Folder[]>([]);
  const [excluded, setExcluded] = useState("");
  const [copyEnabled, setCopyEnabled] = useState(false);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (isTauri())
      invoke<Folder[]>("folders")
        .then(setFolders)
        .catch((error) => setMessage(String(error)));
  }, []);

  async function choose() {
    setBusy(true);
    setMessage("");
    try {
      const names = excluded
        .split(",")
        .map((name) => name.trim())
        .filter(Boolean);
      if (
        await invoke<boolean>("choose_folder", { excluded: names, copyEnabled })
      ) {
        setCopyEnabled(false);
        setFolders(await invoke<Folder[]>("folders"));
        setExcluded("");
      }
    } catch (error) {
      setMessage(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function remove(id: string) {
    await invoke("revoke_folder", { id });
    setFolders((current) => current.filter((folder) => folder.id !== id));
  }

  return (
    <section className="settings folders">
      <h1>Folder access</h1>
      <p>
        Choose a folder, then index it to search its files. The index stays on
        this computer until you revoke access or close Mahdero. Hidden files,
        system folders and links are skipped.
      </p>
      {isTauri() ? (
        <>
          <div className="card">
            <label htmlFor="excluded">Exclude names (optional)</label>
            <input
              id="excluded"
              value={excluded}
              onChange={(e) => setExcluded(e.target.value)}
              placeholder="Private, Archives, notes.txt"
            />
            <small>Separate file or folder names with commas.</small>
            <label className="copy-option">
              <input
                type="checkbox"
                checked={copyEnabled}
                onChange={(e) => setCopyEnabled(e.target.checked)}
              />
              Allow this folder as a copy destination
            </label>
            <button disabled={busy} onClick={choose}>
              <FolderOpen />
              Choose folder
            </button>
          </div>
          <p role="status">{message}</p>
          {folders.length === 0 && <p>No approved folders.</p>}
          {folders.map((folder) => (
            <FolderCard
              key={folder.id}
              folder={folder}
              remove={() => remove(folder.id)}
            />
          ))}
        </>
      ) : (
        <p>Open the desktop app to approve folders.</p>
      )}
    </section>
  );
}
