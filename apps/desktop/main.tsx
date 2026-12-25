import { useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { FileText, Folder, Search, Settings, Library, Cpu } from "lucide-react";
import { search } from "./search";
import { Folders } from "./Folders";
import { LocalWorkspace } from "./LocalWorkspace";
import "./style.css";

function ModelSettings() {
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);
  async function check() {
    setBusy(true);
    setStatus("Waiting for Ollama…");
    try {
      await invoke("check_model");
      setStatus("Connected. The model returned a response.");
    } catch (error) {
      setStatus(String(error));
    } finally {
      setBusy(false);
    }
  }
  return (
    <section className="settings">
      <h1>Settings</h1>
      <div className="card">
        <Cpu size={24} />
        <h2>Local model</h2>
        <p>Ollama · llama3.2:3b</p>
        <p>
          The connection test sends a short prompt to Ollama on this computer.
          Search works offline.
        </p>
        {isTauri() ? (
          <button disabled={busy} onClick={check}>
            Test connection
          </button>
        ) : (
          <p>Open the desktop app to test the connection.</p>
        )}
        <p role="status">{status}</p>
      </div>
    </section>
  );
}

function App() {
  const [page, setPage] = useState("workspace");
  const [query, setQuery] = useState("");
  const [selected, select] = useState("");
  const results = search(query);
  const file = results.find((item) => item.name === selected) ?? results[0];
  return (
    <main>
      <nav aria-label="Main">
        <strong>
          <img src="/mark.png" alt="" />
          Mahdero
        </strong>
        <button
          aria-current={page === "workspace"}
          onClick={() => setPage("workspace")}
        >
          <Library />
          Workspace
        </button>
        <button
          aria-current={page === "folders"}
          onClick={() => setPage("folders")}
        >
          <Folder />
          Folders
        </button>
        <button
          aria-current={page === "settings"}
          onClick={() => setPage("settings")}
        >
          <Settings />
          Settings
        </button>
        <small>{isTauri() ? "Local workspace" : "Sample workspace"}</small>
      </nav>
      {page === "folders" ? (
        <Folders />
      ) : page === "settings" ? (
        <ModelSettings />
      ) : isTauri() ? (
        <LocalWorkspace openFolders={() => setPage("folders")} />
      ) : (
        <>
          <section className="results" aria-label="Search results">
            <h1>Workspace</h1>
            <label>
              <Search />
              <input
                type="search"
                placeholder="Search sample files"
                aria-label="Search sample files"
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  select("");
                }}
              />
            </label>
            <p role="status">
              {results.length} sample {results.length === 1 ? "file" : "files"}
            </p>
            {results.map((item) => (
              <button
                key={item.name}
                aria-pressed={item === file}
                onClick={() => select(item.name)}
              >
                <FileText />
                <span>
                  {item.name}
                  <small>
                    {item.folder} · {item.date}
                  </small>
                </span>
              </button>
            ))}
          </section>
          <article aria-label="Preview">
            {file ? (
              <>
                <header>
                  <Folder size={17} />
                  Samples / {file.folder}
                </header>
                <h1>{file.name}</h1>
                <small>Modified {file.date}</small>
                <div className="preview">{file.body}</div>
              </>
            ) : (
              <p>No matches. Try a different keyword.</p>
            )}
          </article>
        </>
      )}
    </main>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
