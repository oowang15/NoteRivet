# Tool reference

[Setup](../README.md) · [한국어](ko.md)

## Run a local example

From the directory containing the installed executable, start `MEM_DB=./demo.sqlite3 MEM_PICKER=off MEM_EMBED=off ./mem`. It reads one JSON object per line on standard input. Send these lines in order in a fresh demo database. The first note gets ID 1. On an existing store, read the actual ID instead. Use end-of-file to stop.

```jsonl
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"example","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"remember","arguments":{"text":"The sample booklet has a teal cover.","subject":"booklet","kind":"decision","verdict":"accepted","source":{"who":"demo team","when":"2026-01-15","where":"design-notes:3"}}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"find","arguments":{"query":"cover","need":"colour","subject":"booklet"}}}
```

Look for `result.structuredContent.memory.source.where` in the last response. The example does not delete anything.

## Records

- `remember` requires `text`, `subject`, `kind` (`taste`, `decision`, `standard`, `fact`), `verdict` (`accepted`, `rejected`, `none`), and `source`. Include `who`, `when` (YYYY-MM-DD) and `where`. Optional `quote` is for verbatim words only; `sha` is a hexadecimal digest. `supersedes` takes an active ID of the same subject, dated no later than the new note. Replacement retires the old row; it does not erase it.
- `find` requires `query` and `need`. `subject` and `kind` are exact filters. In word-only mode, put the words to match in `query`; `need` describes what you want but is not a second word filter. With vectors, both fields inform the embedding. Up to 20 candidates are considered. `confidence` is not a calibrated probability. Check the returned source yourself. `memory: null` means no match, not proof of absence.
- `forget` takes an integer `id`. It deletes the row, source and vector and checks that the ID is absent from the live store. Copies, snapshots, backups, other rows and client logs are outside that guarantee.

## What can see the data?

By default the server uses standard input/output and local word search. `MEM_DB` defaults to `memory.sqlite3` in the working directory. Prefer an absolute path inside a directory only you can access. New Unix databases use mode 0600. The file is not encrypted. The input guard only catches some sensitive patterns. A client with access can read, change or delete records; do not share a store across trust boundaries.

`--http PORT` instead exposes a local, unauthenticated HTTP endpoint on `127.0.0.1` at `/mcp`. Port `0` chooses a free port and prints the endpoint to stderr. Use POST with `Content-Type: application/json`. Host must match the loopback authority and Origin, if supplied, must match the local origin. There is no GET event stream. Do not expose it through a tunnel or use it as a multi-user service.

`--legacy` is a separate text-only compatibility mode with a different store format and `legacy.sqlite3` default. It does not require sources. Do not use it for the examples above.

## Optional helpers

No helper is needed for the example. Enabling one can disclose note text or incur costs. Only configure trusted programs. Set `MEM_PICKER=off` and `MEM_EMBED=off` to explicitly disable both, even if a socket path is set.

- `MEM_EMBED` and `MEM_PICKER` accept a JSON array containing a program and literal arguments, not a shell expression. A program reads one JSON line and returns a single JSON object. An embedder reads `{"text":"…"}` and returns `{"vec":[…]}` with 1024 normalized components. On Unix, if `MEM_EMBED` is unset, `MEM_EMBED_SOCKET` can point to an explicitly configured socket. Missing embeddings are not backfilled.
- A picker reads `task: "find"`, `query`, `need` and `candidates` and returns an existing `id` or `null` plus `confidence` from 0 to 1. With `MEM_CONSENSUS=2`, a positive selection is checked again with reversed order. A failed picker falls back to local scoring. `--picker` is an optional adapter, not the server: it requires `MEM_PICKER_PORT` and `MEM_PICKER_MODEL` and sends a request to a separately operated loopback chat-completions gateway. That gateway may forward requests elsewhere. It is never selected automatically.
- `MEM_ENABLE_CHECK=1` enables an advisory `check` tool. It compares a `subject` and `text` with active non-fact notes for that subject or `*`. The picker receives `task: "check"`, `subject`, `text` and `rules` and can return `checks` with `id`, `status` and `why`. Without a picker it reports `unsure`. A suggestion is not approval or grounds for automatic rejection.
