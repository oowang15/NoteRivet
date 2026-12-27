# NoteRivet

[한국어](docs/ko.md) · [Tool inputs and privacy](docs/tools.md) · [Apache-2.0](LICENSE) · [Notice](NOTICE)

NoteRivet is a local MCP server that lets AI clients save a decision and later retrieve **one matching note with its source, or no match**.

The executable and command are still called `mem`.

**What changed in a small experiment?** With a retrieved note, factual recall rose from **32 to 119 correct out of 120**. Rule application and arithmetic did not improve (**31 to 30 out of 120**). These are pooled answers from three small models on fictional projects, with an optional embedding service, **not** scores for the default word search or for the clients below. [How we counted](#what-the-numbers-mean)

It does not record conversations automatically, train your model, verify a source, or make decisions for you. The database is **not encrypted**.

## 30-second setup on Linux

From the repository root, with `target/release/mem` already built, install it in a **new** private directory. [Building from source](#build-from-source) takes extra time. Stop if the directory already exists.

```sh
mkdir -m 700 "$HOME/.decision-mem" && install -m 700 target/release/mem "$HOME/.decision-mem/mem" && cd "$HOME/.decision-mem"
```

Run **one** line from that directory. Each registers `mem` in that client's user settings. Use an unused registration name. To share notes, register another client from the same directory.

```sh
claude mcp add -s user -t stdio mem -e MEM_PICKER=off MEM_EMBED=off "MEM_DB=$PWD/mem.db" -- "$PWD/mem"
codex mcp add mem --env MEM_PICKER=off --env MEM_EMBED=off --env "MEM_DB=$PWD/mem.db" -- "$PWD/mem"
gemini mcp add -s user mem "$PWD/mem" -e MEM_PICKER=off -e MEM_EMBED=off -e "MEM_DB=$PWD/mem.db"
agy mcp add -e MEM_PICKER=off -e MEM_EMBED=off -e "MEM_DB=$PWD/mem.db" mem -- "$PWD/mem"
```

In order: **Claude Code**, **Codex CLI**, **Gemini CLI**, **Antigravity CLI**. These commands keep both optional helpers off. The client can still send tool results to its own model. Use trusted clients only and keep credentials out of notes.

## Try it in two conversations

1. **Save:** “Use `remember` to store ‘The sample booklet has a teal cover.’ Set subject `booklet`, kind `decision`, verdict `accepted`, and source: who `demo team`, when `2026-01-15`, where `design-notes:3`. Tell me the ID.”
2. **In a fresh conversation:** “Use `find` with subject `booklet`, query `cover`, need `colour`. Show the source if found.” Expect the saved note and `design-notes:3`. A missing match is not evidence of a different choice.
3. **Correct or remove:** A new note can replace an active note of the same subject using `supersedes` and its ID. `forget` permanently deletes one ID. Deleting the replacement does not restore the old decision.

## Build from source

Use a current stable Rust toolchain with Cargo, a C compiler and a linker. SQLite is bundled. In the source directory:

```sh
RUSTFLAGS="--remap-path-prefix=$HOME=." CFLAGS="-ffile-prefix-map=$HOME=." cargo build --release --locked -j 6
cargo test --locked -j 6
```

The first command remaps the build user's home path in compiler output. Inspect any binary before sharing it; these flags do not cover every possible build directory. The executable is `target/release/mem`. No client configuration is necessary to run the tests. For a local demo without client registration, see [the protocol examples](docs/tools.md).

## What the numbers mean

An earlier build was tested on 100 Korean four-choice questions about 20 fictional projects. Qwen3-0.6B, Llama-3.2-1B-Instruct and Qwen3-1.7B each answered the same questions with and without retrieved notes. All three received the same retrieval results and did not exchange answers. Scoring used a single answer letter, not a conversation.

| Type | Questions × models | Without notes | With retrieval |
|---|---:|---:|---:|
| Remember a fact or its latest revision | 40 × 3 | 32 | 119 |
| Apply a rule or calculate a quantity | 40 × 3 | 31 | 30 |
| Answer already in the question | 20 × 3 | 43 | 43 |

The search used a project filter, only four active candidates per project, BGE-M3 embeddings plus word matching, and no model picker. The original retrieval also supplied an irrelevant note on 16 of 20 self-contained questions. Mean time rose from 44.8 to 132.8 ms per answer when separately measured retrieval time was added; startup and transfer were excluded.

These are repeated answers on a small synthetic exercise, not 300 independent real-world tasks. The questions and records were constructed together. The experimental data is not part of this repository. A later retrieval-only check did not rescore model answers. No result here demonstrates better reasoning or a speed advantage.
