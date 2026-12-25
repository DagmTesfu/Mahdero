# Mahdero

A local desktop workspace for finding files, inspecting matches and reviewing proposed copies.

## Sprint 1

The workspace searches six synthetic records by filename and body. Try “TCP” or “project”. Settings tests the installed Ollama model with a fixed prompt. The demo has no access to personal folders.

Use Node 24 and run `npm ci`, then `npm run dev` for the browser preview. Run `npm test` for search checks. On Windows, install Rust stable MSVC, Visual Studio C++ Build Tools with the Windows SDK, and WebView2. Run `npm run desktop` for the native window or `npm run package` for a release executable. The model check uses Ollama on port 11434 with llama3.2:3b.

## MVP checkpoints

1. Desktop shell, sample search, preview and local runtime check. Verify the Windows build before proceeding.
2. Folder selection and revocation. Test exclusions, traversal and links before reading real files.
3. Incremental local SQLite FTS5 index, supported document parsers, refresh and error reporting.
4. Local answers with verified excerpts, source references and keyword fallback.
5. Review exact copy plans, conflicts and approval. Reject expired or changed plans.
6. Exclusive copies, activity history, recovery and undo for unchanged copies.
7. Windows packaging, accessibility, performance and safety checks.
8. Alpha release and feedback.

## Security boundaries

The renderer and document contents are untrusted. The only application command accepts no user parameters. It sends a fixed prompt to loopback with a timeout, without proxies or redirects. The renderer has no filesystem or shell grants.

Future folder permissions and file operations belong in Rust. Reject paths outside granted roots and links that escape them. Revalidate grants and file identity at execution. Bind approval to the exact plan, journal each copy and preserve originals. Treat model output as proposals and verify all cited evidence against the index.
