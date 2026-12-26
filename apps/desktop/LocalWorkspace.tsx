import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FileText, Folder as FolderIcon, Search } from "lucide-react";
import type { Folder } from "./Folders";
import { CopyPlan } from "./CopyPlan";

type Hit = {
  id: string;
  name: string;
  modified: number;
  preview: string;
  score: number;
};
type Result = Hit & { root: string; grant: string };
type Citation = { path: string; quote: string };

export function LocalWorkspace({ openFolders }: { openFolders: () => void }) {
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState("");
  const [results, setResults] = useState<Result[]>([]);
  const [destinations, setDestinations] = useState<Folder[]>([]);
  const [chosen, setChosen] = useState<Result[]>([]);
  const [planning, setPlanning] = useState(false);
  const [status, setStatus] = useState("Searching…");
  const [asking, setAsking] = useState(false);
  const [answer, setAnswer] = useState<Citation[]>([]);
  const [busy, setBusy] = useState(false);
  const request = useRef<string | null>(null);

  function cancel() {
    const requestId = request.current;
    request.current = null;
    if (requestId) void invoke("cancel_ask", { requestId }).catch(() => {});
  }

  useEffect(() => cancel, []);

  function resetAnswer() {
    cancel();
    setBusy(false);
    setAnswer([]);
    setStatus("");
  }

  async function ask() {
    if (!query.trim() || busy) return;
    const requestId = crypto.randomUUID();
    request.current = requestId;
    setAnswer([]);
    setBusy(true);
    setStatus("Checking indexed passages with Ollama…");
    try {
      const citations = await invoke<Citation[]>("ask", {
        question: query,
        requestId,
      });
      if (request.current !== requestId) return;
      setAnswer(citations);
      setStatus("");
    } catch (error) {
      if (request.current === requestId) setStatus(String(error));
    } finally {
      if (request.current === requestId) {
        request.current = null;
        setBusy(false);
      }
    }
  }

  useEffect(() => {
    if (asking) return;
    let cancelled = false;
    setStatus("Searching…");
    setResults([]);
    const timer = setTimeout(async () => {
      try {
        const folders = await invoke<Folder[]>("folders");
        if (cancelled) return;
        setDestinations(folders.filter((folder) => folder.copy_enabled));
        const hits = await Promise.all(
          folders.map(async (folder) => {
            const files = await invoke<Hit[]>("search_folder", {
              id: folder.id,
              query,
            });
            return files.map((file) => ({
              ...file,
              root: folder.path,
              grant: folder.id,
            }));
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
  }, [query, asking]);

  const file = results.find((item) => item.id === selected) ?? results[0];
  if (planning)
    return (
      <CopyPlan
        files={chosen}
        destinations={destinations}
        close={() => {
          setPlanning(false);
          setChosen([]);
        }}
      />
    );
  return (
    <>
      <section className="results" aria-label="Search results">
        <h1>Workspace</h1>
        <div className="modes" role="group" aria-label="Search mode">
          <button
            aria-pressed={!asking}
            onClick={() => {
              resetAnswer();
              setAsking(false);
            }}
          >
            Keywords
          </button>
          <button
            aria-pressed={asking}
            onClick={() => {
              resetAnswer();
              setAsking(true);
            }}
          >
            Ask AI
          </button>
        </div>
        <label>
          <Search />
          <input
            type="search"
            aria-label={asking ? "Question" : "Search indexed files"}
            placeholder={
              asking ? "Ask about indexed files" : "Search indexed files"
            }
            value={query}
            onKeyDown={(event) => {
              if (asking && event.key === "Enter") void ask();
            }}
            onChange={(event) => {
              if (asking) resetAnswer();
              setQuery(event.target.value);
              setSelected("");
            }}
          />
        </label>
        {asking && (
          <>
            <p>Ollama uses passages from approved indexes on this computer.</p>
            {busy ? (
              <button
                className="ask"
                onClick={() => {
                  resetAnswer();
                  setStatus("Cancelled.");
                }}
              >
                Cancel
              </button>
            ) : (
              <button className="ask" disabled={!query.trim()} onClick={ask}>
                Ask Mahdero
              </button>
            )}
          </>
        )}
        <p role="status">{status}</p>
        {!asking && chosen.length > 0 && (
          <button className="ask" onClick={() => setPlanning(true)}>
            Plan copies ({chosen.length})
          </button>
        )}
        {!asking &&
          results.map((item) => (
            <div className="result-row" key={item.id}>
              <input
                type="checkbox"
                aria-label={`Select ${item.name} for copying`}
                checked={chosen.some((f) => f.id === item.id)}
                onChange={(e) =>
                  setChosen(
                    e.target.checked
                      ? [...chosen, item]
                      : chosen.filter((f) => f.id !== item.id),
                  )
                }
              />
              <button
                aria-pressed={item === file}
                onClick={() => setSelected(item.id)}
              >
                <FileText />
                <span>
                  {item.name}
                  <small>{item.root}</small>
                </span>
              </button>
            </div>
          ))}
        {!asking && !results.length && (
          <button onClick={openFolders}>
            <FolderIcon />
            Manage folders
          </button>
        )}
      </section>
      <article aria-label="Preview">
        {asking && answer.length > 0 && (
          <>
            <h1>Answer</h1>
            {answer.map((citation, i) => (
              <blockquote key={citation.path}>
                {citation.quote}{" "}
                <a href={`#citation-${i}`} aria-label={`Source ${i + 1}`}>
                  [{i + 1}]
                </a>
              </blockquote>
            ))}
            <h2>Sources</h2>
            {answer.map((citation, i) => (
              <details key={citation.path} id={`citation-${i}`}>
                <summary>
                  [{i + 1}] {citation.path}
                </summary>
                <p>{citation.quote}</p>
              </details>
            ))}
          </>
        )}
        {!asking && file && (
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
