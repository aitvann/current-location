#!/usr/bin/env bash
# update-crate-docs.sh — detect the toolchain environment for the current project
# and update crate docs accordingly.
#
# Requirements (external commands):
#   Preinstalled but not POSIX (present on most Linux/macOS by default):
#     - stat          (uses GNU syntax `stat -c %s`; on macOS/BSD use `stat -f %z`)
#   Not preinstalled (must be installed separately):
#     - jq            JSON parsing
#     - nix           (nix environment only)
#     - rustup        (rustup environment only)
#     - cargo         (build step; provided by rustup or the nix shell)
#     - docs-mcp-server  the tool that indexes the docs

set -euo pipefail

# Print usage and a detailed description of what the script does
usage() {
    cat <<'EOF'
update-crate-docs.sh — generate JSON docs for every crate in the workspace
and index them into the docs-mcp-server document store.

Usage:
  update-crate-docs.sh [--skip-build] [-v | --verbose] [-- docs-mcp-server flags...]

Arguments:
  --skip-build
      Skip the `cargo doc` generation step and index whatever JSON files
      already exist in <root>/target/doc/. Useful for re-running only the
      docs-mcp-server scrape step (e.g. with different flags) without
      rebuilding the docs.
  --
      Delimiter. Everything after it is passed verbatim as extra flags to
      every `docs-mcp-server scrape` invocation (see below).
  -v, --verbose
      Repeatable (also accepted as -vv and -vvv). Controls output verbosity. At all levels the
      script prints "[<n>/<total>]" before each crate and "Scraped <crate>:<version>" for every
      crate, whether newly scraped or already indexed; with -v a "Scraping <crate>:<version>"
      line (carrying the count) is shown before each scrape:
        (none)  errors only; cargo doc and docs-mcp-server receive --quiet
        -v      the script's progress messages are shown
        -vv     normal output of the commands run is shown
        -vvv    the commands receive --verbose (debug output)
  -h, --help
      Show this help and exit.

docs-mcp-server flags (after --):
  Forwarded unchanged to each per-crate
  `docs-mcp-server scrape cargo_crates__<crate> file://<json> --version <ver> ...` call.
  Examples:
    --replace        Rebuild a library version that already exists
    --quiet          Disable all logging except errors
    --verbose        Enable verbose (debug) logging
    --max-pages N    Limit the number of pages scraped per crate
    --store-path P   Use a custom document store directory

What the script does:
  1. Finds the project root by walking up from the current directory looking
     for flake.nix, shell.nix, Cargo.toml or .git (falls back to the current
     directory if none is found).
  2. Detects the toolchain environment (only needed for the build step,
     so not enforced with --skip-build):
       - "nix"     if flake.nix or shell.nix exists at the root
       - "rustup"  if rustup is on PATH
       - otherwise it aborts with an error.
  3. Refuses to run if CARGO_TARGET_DIR is set: both the build step (cargo
     doc output) and the scrape step (docs-mcp-server input) rely on the
     fixed <root>/target/doc/ path.
  4. Generates JSON docs (unless --skip-build) with a nightly toolchain:
       cargo -Z unstable-options doc --workspace --all-features \
           --document-private-items --output-format json
     This writes one JSON file per crate (the workspace members and all
     their dependencies) to <root>/target/doc/<crate>.json.
       - nix env:    runs inside `nix develop .#nightly-latest` (the flake's
                     nightly devshell)
       - rustup env: installs the nightly toolchain if missing, then runs
                     via `rustup run nightly`
  5. Creates <root>/target/doc/ if missing (cargo doc does not create it
     when build artifacts already exist).
  6. For every <root>/target/doc/*.json file (level 1, no recursion):
       - derives the crate name from the file name (tokio.json -> tokio)
       - reads crate_version from the JSON
       - indexes it (a scrape failing with "already exists" is treated as
         success: that crate version is already indexed)
           DOCS_MCP_SCRAPER_SECURITY_FILE_ACCESS_ALLOWED_ROOTS=<root>/target/doc \
           docs-mcp-server scrape cargo_crates__<crate> file://<root>/target/doc/<crate>.json \
               --version <crate_version> <flags after ->
EOF
}

# Parse args: script flags before `--`, docs-mcp-server flags after it
# (e.g. update-crate-docs.sh --skip-build -v -- --dry-run)
skip_build=0
verbose=0
docs_mcp_flags=()
while [[ $# -gt 0 ]]; do
    case "$1" in
    --)
        shift
        docs_mcp_flags=("$@")
        break
        ;;
    --skip-build)
        skip_build=1
        shift
        ;;
    -v | -vv | -vvv)
        verbose=$((verbose + ${#1} - 1))
        shift
        ;;
    --verbose)
        verbose=$((verbose + 1))
        shift
        ;;
    -h | --help)
        usage
        exit 0
        ;;
    *)
        echo "Error: unknown flag: $1 (see --help)" >&2
        exit 1
        ;;
    esac
done

# 0-1: --quiet, 2: normal output, 3+: --verbose
if [[ "$verbose" -ge 3 ]]; then
    verbosity_args=(--verbose)
elif [[ "$verbose" -ge 2 ]]; then
    verbosity_args=()
else
    verbosity_args=(--quiet)
fi

# Markers that identify a project root
root_candidates=(flake.nix shell.nix Cargo.toml .git)

# Resolve project root (directory containing one of root_candidates,
# walking up from the current directory; defaults to pwd if / is reached).
find_project_root() {
    local dir candidate
    dir="$(pwd)"
    while [[ "$dir" != "/" ]]; do
        for candidate in "${root_candidates[@]}"; do
            if [[ -e "$dir/$candidate" ]]; then
                printf '%s\n' "$dir"
                return 0
            fi
        done
        dir="$(dirname "$dir")"
    done
    printf '%s\n' "$(pwd)"
}

root="$(find_project_root)"

# Generate JSON docs (requires a nightly toolchain)
cargo_doc_args=(-Z unstable-options doc --workspace --all-features --document-private-items --output-format json)

# Detect the environment
detect_env() {
    if [[ -n "${root:-}" && (-f "$root/flake.nix" || -f "$root/shell.nix") ]]; then
        echo "nix"
    elif command -v rustup >/dev/null 2>&1; then
        echo "rustup"
    else
        echo "unknown"
    fi
}

env="$(detect_env)"

if [[ "$verbose" -ge 1 ]]; then
    echo "Environment: ${env}"
fi

# The docs path is fixed to <root>/target/doc
if [[ -n "${CARGO_TARGET_DIR:-}" ]]; then
    echo "Error: CARGO_TARGET_DIR is not supported (currently: ${CARGO_TARGET_DIR})" >&2
    exit 1
fi

docs_path="${root}/target/doc"

# `cargo doc` does not create doc/ if build artifacts already exist
mkdir -p "${docs_path}"

# The environment only matters for the build step; with --skip-build the
# scrape step runs regardless of it.
if [[ "$skip_build" -eq 0 ]]; then
    case "$env" in
    nix)
        cd "$root"
        nix develop --quiet --quiet .#nightly-latest --command bash -c 'cargo "$@"' _ "${verbosity_args[@]}" "${cargo_doc_args[@]}"
        ;;
    rustup)
        # rustup: ensure the nightly toolchain is installed, then run through it.
        toolchains="$(rustup toolchain list 2>/dev/null || true)"
        if ! [[ "$toolchains" == *nightly* ]]; then
            rustup toolchain install nightly
        fi
        rustup run nightly cargo "${verbosity_args[@]}" "${cargo_doc_args[@]}"
        ;;
    *)
        echo "Error: unknown environment (no flake.nix/shell.nix found, no rustup on PATH)" >&2
        exit 1
        ;;
    esac
fi

# Format bytes as human-readable size
format_size() {
    local bytes=$1
    if ((bytes >= 1073741824)); then
        awk "BEGIN {printf \"%.1f GB\", $bytes/1073741824}"
    elif ((bytes >= 1048576)); then
        awk "BEGIN {printf \"%.1f MB\", $bytes/1048576}"
    elif ((bytes >= 1024)); then
        awk "BEGIN {printf \"%.1f KB\", $bytes/1024}"
    else
        echo "${bytes} B"
    fi
}

# Format a duration in seconds as e.g. "1h 23m 45s" (zero units omitted)
format_duration() {
    local seconds=$1
    local h=$((seconds / 3600))
    local m=$((seconds % 3600 / 60))
    local s=$((seconds % 60))
    local parts=()
    if ((h > 0)); then parts+=("${h}h"); fi
    if ((m > 0)); then parts+=("${m}m"); fi
    parts+=("${s}s")
    local IFS=' '
    printf '%s\n' "${parts[*]}"
}

# Index every doc file (level 1 only, no recursion; dir may not exist).
# A scrape failing with "already exists" means the crate version is already
# indexed: treat it as success and move on.
shopt -s nullglob
doc_files=("${docs_path}/"*.json)
shopt -u nullglob

# Scrape rate: measured at ~8.2 KB/s (82.3 MB in 2h 51m 41s); rounded down to 8 so the
# estimate errs on the safe side.
readonly SCRAPE_RATE_KB_PER_S=8

# Get already-indexed crate:version pairs from docs-mcp-server and load them
# into an associative set. Each lookup below is then O(1) instead of a linear
# grep over the whole list (which made the estimate O(n * M), ~O(n^2) when the
# number of indexed versions M is on the order of the number of doc files n).
indexed_crates=$(docs-mcp-server list --output json --quiet --no-logo 2>/dev/null |
    jq -r '.[] | .name as $n | .versions[] | "\($n):\(.version)"' 2>/dev/null || true)

declare -A indexed=()
while IFS= read -r line; do
    if [[ -n "$line" ]]; then
        indexed["$line"]=1
    fi
done <<<"$indexed_crates"

# Check if a crate:version is already indexed (O(1) set membership)
is_indexed() {
    [[ -n "${indexed[$1]:-}" ]]
}

total_crates=${#doc_files[@]}
total_size=0
total_estimate_seconds=0
for f in "${doc_files[@]}"; do
    [[ -f "$f" ]] || continue
    size=$(stat -c %s "$f")
    total_size=$((total_size + size))
    cn=$(basename "$f" .json)
    cv=$(jq --raw-output .crate_version "$f")
    if is_indexed "cargo_crates__${cn}:${cv}"; then
        # Already indexed: ~1s to check
        total_estimate_seconds=$((total_estimate_seconds + 1))
    else
        total_estimate_seconds=$((total_estimate_seconds + size / (1024 * SCRAPE_RATE_KB_PER_S)))
    fi
done
echo "Crates total: ${total_crates}, total size: $(format_size "$total_size"), estimated time: ~$(format_duration "$total_estimate_seconds")"

scrape_index=0
for f in "${doc_files[@]}"; do
    [[ -f "$f" ]] || continue

    crate_name="$(basename "$f" .json)"
    crate_version=$(cat "${f}" | jq --raw-output .crate_version)

    file_size=$(stat -c %s "$f")
    scrape_index=$((scrape_index + 1))
    # The count is printed with a trailing space and no newline: the Scraping line
    # (verbose) or the Scraped line completes it on the same line.
    printf '[%d/%d] ' "$scrape_index" "$total_crates"
    if [[ "$verbose" -ge 1 ]]; then
        printf 'Scraping %s:%s (%s)\n' "$crate_name" "$crate_version" "$(format_size "$file_size")"
    fi

    scrape_rc=0
    scrape_output=$(DOCS_MCP_SCRAPER_SECURITY_FILE_ACCESS_ALLOWED_ROOTS="$docs_path" \
        docs-mcp-server \
        scrape \
        "cargo_crates__${crate_name}" \
        "file://${f}" \
        --version \
        "${crate_version}" \
        "${verbosity_args[@]}" \
        "${docs_mcp_flags[@]}" 2>&1) || scrape_rc=$?

    if [[ "$scrape_rc" -ne 0 && "$scrape_output" != *"already exists"* ]]; then
        # Terminate the dangling count when the Scraping line was not printed.
        [[ "$verbose" -ge 1 ]] || printf '\n'
        printf '%s\n' "$scrape_output" >&2
        echo "Error: failed to scrape ${crate_name}" >&2
        continue
    fi

    # A scrape failing with "already exists" is a success: the crate version is
    # already indexed, so it is reported like a fresh scrape. Its error output is
    # not shown.
    if [[ "$verbose" -ge 2 && "$scrape_rc" -eq 0 && -n "$scrape_output" ]]; then
        printf '%s\n' "$scrape_output"
    fi

    echo "Scraped ${crate_name}:${crate_version} ($(format_size "$file_size"))"
done
