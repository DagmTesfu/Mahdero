# Mahdero

A local desktop workspace for finding files, inspecting matches and reviewing proposed copies.

## Sprints 1–5

For a copy plan, enable **Allow this folder as a copy destination** when granting folder access. Select up to 20 keyword results, choose **Plan copies**, select a destination and name a new folder. Review each exact path before rejecting or approving. Approval requires a second native confirmation. Plans expire after five minutes and stay in memory. Mahdero rechecks permissions, source fingerprints and destination conflicts before recording approval. Sprint 6 adds execution.

The browser preview searches six synthetic records. The Windows workspace searches approved files by path and content. Settings tests the installed Ollama model with a fixed prompt.

**Keywords** searches the local indexes without Ollama. Choose **Ask AI**, enter a question and select **Ask Mahdero** to send the question and up to six short passages to the local Ollama service. The model selects passage numbers. Mahdero verifies each selection against the active index and shows the original text with numbered file citations. Missing evidence, invalid output or a changed index yields no answer. Cancel a request or switch modes to return to keyword search. Launch the desktop executable with `--offline` to disable all model requests for that session.

Open **Folders**, optionally enter names to exclude, choose a folder and confirm the native prompt. Select **Index folder**, then open **Workspace** to search. **Refresh index** reuses unchanged files and removes stale entries. Each grant has its own in-memory SQLite FTS5 database. **Revoke access** cancels indexing and drops that database. Closing the app clears every grant and index.

The scanner accepts visible folders on fixed local drives. It verifies directory identity and file handles, skips links, hidden and system entries, credential locations and excluded names, and limits each scan to 10,000 entries and 32 levels. It supports UTF-8 text, Markdown, common source files, text PDFs and DOCX up to 50 MB per file. The document worker receives only bytes and has a 20-second timeout. Unreadable, empty and unsupported files are reported in Folders. Search shows up to 100 results with excerpts. Each approval is independent.

Use Node 24 and run `npm ci`, then `npm run dev` for the browser preview. Run `npm test` for search checks. On Windows, install Rust stable MSVC, Visual Studio C++ Build Tools with the Windows SDK, and WebView2. Run `npm run desktop` for the native window or `npm run package` for a release executable. The model check uses Ollama on port 11434 with llama3.2:3b.

## MVP checkpoints

1. Desktop shell, sample search, preview and local runtime check. Verify the Windows build before proceeding.
2. Folder selection and revocation. Run `cargo test --manifest-path src-tauri/Cargo.toml --locked` on Windows to check exclusions, traversal, junctions, replacement and revocation.
3. Incremental local SQLite FTS5 index, supported document parsers, refresh and error reporting.
4. Local answers with verified excerpts, source references and keyword fallback.
5. Review exact copy plans, conflicts and approval. Reject expired or changed plans.
6. Exclusive copies, activity history, recovery and undo for unchanged copies.
7. Windows packaging, accessibility, performance and safety checks.
8. Alpha release and feedback.

## Security boundaries

The renderer and document contents are untrusted. The model command sends a fixed prompt to loopback with a timeout, without proxies or redirects. Only the native picker supplies a root. The renderer can request a listing or revocation by grant ID and has no filesystem or shell grants.

Future folder permissions and file operations belong in Rust. Reject paths outside granted roots and links that escape them. Revalidate grants and file identity at execution. Bind approval to the exact plan, journal each copy and preserve originals. Treat model output as proposals and verify all cited evidence against the index.
