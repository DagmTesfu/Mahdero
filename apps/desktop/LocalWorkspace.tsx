import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FileText, Folder as FolderIcon, Search } from "lucide-react";
import type { Folder } from "./Folders";

type Hit = {
  id: string;
  name: string;
  modified: number;
  preview: string;
  score: number;
};
type Result = Hit & { root: string };

export function LocalWorkspace({ openFolders }: { openFolders: () => void }) {
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState("");
  const [results, setResults] = useState<Result[]>([]);
  const [status, setStatus] = useState("Searching…");

  useEffect(() => {
    let cancelled = false;
    setStatus("Searching…");
    setResults([]);
    const timer = setTimeout(async () => {
      try {
        const folders = await invoke<Folder[]>("folders");
        if (cancelled) return;
        const hits = await Promise.all(
          folders.map(async (folder) => {
            const files = await invoke<Hit[]>("search_folder", {
              id: folder.id,
              query,
            });
            return files.map((file) => ({ ...file, root: folder.path }));
          }),
        );
        if (cancelled) return;
        const combined = hits
          .flat()
          .sort((a, b) => a.score - b.score || b.modified - a.modified);
        setResults(combined.slice(0, 100));
        setStatus(
          combined.length
            ? combined.length >= 100
              ? "Showing up to 100 files"
              : `${combined.length} ${combined.length === 1 ? "file" : "files"}`
            : query.trim()
              ? "No matches."
              : "Index an approved folder to start searching.",
        );
      } catch (error) {
        if (!cancelled) setStatus(String(error));
      }
    }, 150);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [query]);

  const file = results.find((item) => item.id === selected) ?? results[0];
  return (
    <>
      <section className="results" aria-label="Search results">
        <h1>Workspace</h1>
        <label>
          <Search />
          <input
            type="search"
            aria-label="Search indexed files"
            placeholder="Search indexed files"
            value={query}
            onChange={(event) => {
              setQuery(event.target.value);
              setSelected("");
            }}
          />
        </label>
        <p role="status">{status}</p>
        {results.map((item) => (
          <button
            key={item.id}
            aria-pressed={item === file}
            onClick={() => setSelected(item.id)}
          >
            <FileText />
            <span>
              {item.name}
              <small>{item.root}</small>
            </span>
          </button>
        ))}
        {!results.length && (
          <button onClick={openFolders}>
            <FolderIcon />
            Manage folders
          </button>
        )}
      </section>
      <article aria-label="Preview">
        {file && (
          <>
            <header>
              <FolderIcon size={17} />
              {file.root}
            </header>
            <h1>{file.name}</h1>
            <small>Modified {new Date(file.modified).toLocaleString()}</small>
            <div className="preview">{file.preview}</div>
          </>
        )}
      </article>
    </>
  );
}
