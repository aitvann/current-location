# AGENTS.md

Guidance for AI coding agents working in this repository.

## Project

`current-location` is a Rust CLI that resolves the "Current Working File" of the currently active
window (Hyprland). Integrating programs (zsh, NeoVim) record their location via
`current-location write`; `current-location get` walks the process tree from the active window to
find the nearest known process and prints its recorded location as JSON on stdout. See `README.md`
for the user facing description and integration examples.

## Commands

- Build: `cargo build`
- Test: `cargo test` (unit tests live in `src/tosubstr.rs`, `src/process.rs`, `src/lib.rs`)
- Lint: `cargo clippy --all-targets` (keep clean)
- Format: `cargo fmt` / check with `cargo fmt --check` (keep clean)
- Dev shell: Nix flake + direnv (`.envrc`). Shells: `pinned` (default, matches
  `rust-toolchain.toml`), `msrv`, `stable-latest`, `nightly-latest`
  (`nix develop --shell <name>`). Includes `cargo-flamegraph` and `heaptrack`.
- Profiling: `cargo build --profile profiling` (line-tables-only debuginfo).

## Toolchain

- Pinned to `nightly-2026-08-30` via `rust-toolchain.toml`. `src/lib.rs` uses nightly-only std
  features (`slice_range`); Do not introduce new nightly-only features unless a user explicitly
  asks to.

## Architecture

- `src/main.rs` --- clap CLI (`get`/`write`/`clear`). Async main uses
  `#[tokio::main(flavor = "current_thread")]` deliberately for fast startup --- do not switch to
  multi-thread.
- `src/lib.rs` --- core logic. `search()` resolves the active window PID (Hyprland, or
  `--active-pid` / `CURRENT_LOCATION_ACTIVE_PID`), builds the process tree, then calls
  `find_location_process` --- the pure algorithm (BFS for the nearest process in `KNOWN_PROCS`)
  --- and reads the registry entry. `write()`/`clear()` manage the registry. The algorithm is
  tested without real processes: tests build synthetic trees with
  `process::test_tree(&[(pid, name, ppid), ...])` and call `find_location_process` directly. Keep
  new algorithm changes covered there.
- `src/process.rs` --- builds the process tree from `/proc` (procfs). Processes that die mid-scan
  are skipped; children of PID 1 are skipped on purpose (huge, useless vec). Process names come
  from the `Name:` line of `/proc/<pid>/status`.
- `src/walk.rs` --- generic, zero-allocation-per-node BFS/DFS tree walker. `Walker` reuses one
  `VecDeque` (workhorse pattern); visitor callbacks return `ControlFlow<R, ContinueFlow>` for
  early exit (`Break`) and pruning (`Skip`).
- `src/tosubstr.rs` --- in-place `String` substring (`to_substr`) to avoid reallocation; panics on
  invalid ranges by design.

Location registry: `/tmp/current-location-<uid>/` (dir 0700, files 0600), one file per (name,
pid). Per-user by design for privacy --- keep it that way.

## Conventions

- Errors: `anyhow` with `.context()` at each layer; no custom error types.
- Performance-conscious code: prefer reusing collections over allocating (workhorse pattern in
  `walk.rs`). Release profile uses `lto = "fat"`, `codegen-units = 1` --- keep it.
- Debug output is gated behind `cfg!(debug_assertions)`.
- Commits: conventional commits (`feat(scope):`, `fix(scope):`, `chore(scope):`).

## Gotchas

- `KNOWN_PROCS` (`["zsh", "nvim"]`) in `lib.rs` is the list of processes the walker looks for; a
  new integration adds its process name here.
- `get` prints `LocationData::fallback()` JSON (with `"fallback": true`), not an error, when there
  is no active window, no known process, or no registry file --- callers depend on this behavior.

<!-- agent-lsp:rules:start -->

## agent-lsp Skills

agent-lsp provides 66 code intelligence tools and 24 workflow skills. Prefer these tools over text
search for code intelligence tasks.

**Before editing code:** call `blast_radius` for blast-radius analysis. **Before applying edits:**
call `preview_edit` to preview the diagnostic delta. **After any change:** call `get_diagnostics`,
then `run_build` and `run_tests`.

| Skill | Description |
|-----------------------------------|---------------------------------------------------------------|
| `/lsp-architecture` | Generate a structural architecture overview of a codebase: languages, package map, entry points, dependency graph, an... |
| `/lsp-concurrency-audit` | Concurrency safety audit for a type or file. Maps all fields, traces which are accessed from concurrent contexts (gor... |
| `/lsp-cross-repo` | Cross-repository analysis --- find all callers of a library symbol in one or more consumer repos. Use when refactorin... |
| `/lsp-dead-code` | Enumerate exported symbols in a file and surface those with zero references across the workspace. Use when auditing f... |
| `/lsp-docs` | Three-tier documentation lookup for any symbol --- hover → offline toolchain doc → source definition. Use when ho... |
| `/lsp-edit-export` | Safe workflow for editing exported symbols or public APIs. Use when changing a function signature, modifying a public... |
| `/lsp-edit-symbol` | Edit a named symbol without knowing its file or position. Use when you want to change a function, type, or variable b... |
| `/lsp-explore` | '"Tell me about this symbol": hover + implementations + call hierarchy + references in one pass --- for navigating un... |
| `/lsp-extract-function` | Extract a selected code block into a named function. Primary path uses the language server's extract-function code ac... |
| `/lsp-fix-all` | Apply available quick-fix code actions for all current diagnostics in a file, one at a time with re-collection betwee... |
| `/lsp-format-code` | Format a file or selection using the language server's formatter. Use before committing to apply consistent style, or... |
| `/lsp-generate` | Trigger language server code generation --- implement interface stubs, generate test skeletons, add missing methods, ... |
| `/lsp-impact` | Blast-radius analysis for a symbol or file --- shows all callers, type supertypes/subtypes, and reference count befor... |
| `/lsp-implement` | Find all concrete implementations of an interface or abstract type. Use when you need to know what types satisfy an i... |
| `/lsp-inspect` | Full code quality audit for a file, package, or directory. Supports batch mode (directory walk with --top ranking), c... |
| `/lsp-local-symbols` | Fast file-scoped symbol analysis --- find all usages of a symbol within the current file, list all symbols defined in... |
| `/lsp-onboard` | First-session project onboarding. Explores the project structure, detects build system, test runner, entry points, an... |
| `/lsp-refactor` | End-to-end safe refactor workflow --- blast-radius analysis, speculative preview, apply to disk, verify build, run af... |
| `/lsp-rename` | Two-phase safe rename across the entire workspace. Use when renaming any symbol, function, method, variable, type, or... |
| `/lsp-safe-edit` | Wrap any code edit with before/after diagnostic comparison. Speculatively previews the change first (preview_edit), t... |
| `/lsp-simulate` | Speculative code editing session --- simulate changes in memory before touching disk. Use when planning edits that mi... |
| `/lsp-test-correlation` | Find and run the tests that cover a source file. Use after editing a file to discover exactly which test files and te... |
| `/lsp-understand` | Deep-dive exploration of unfamiliar code --- given a symbol or file, builds a complete Code Map showing type info, im... |
| `/lsp-verify` | Full three-layer verification after any change --- LSP diagnostics + compiler build + test suite, ranked by severity.... |

Load full workflow instructions with `/mcp__agent-lsp__<skill>` slash commands
(e.g. `/mcp__agent-lsp__lsp-refactor`), or call the `activate_skill` tool with a skill name to
enable phase enforcement. `<!-- agent-lsp:rules:end -->`{=html}
