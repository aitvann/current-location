---
description: |
  How to keep docs_mcp_server's (MCP) crates documentation database up-to-date. Intended for use
  right after adding new dependencies (crates) to the project (usually by running `cargo add` or
  editing Cargo.toml directly), so that newly added crates receive up-to-date API documentation.
name: docs-mcp-server-crates
---

`docs_mcp_server` MCP is the tool for accessing documentation of crates used in this project.
Keeping the database in sync with the dependencies of the current workspace is the agent's task;
this skill describes how.

## When to use

1.  `docs_mcp_server` has no documentation about a crate used in this project;
2.  The moment after adding new crates to the project (literally the very next command after
    `cargo add <crate_name>`);
3.  Whenever the need is unclear. The script is non-destructive, so running it never harms.

## When not to use

1.  The desired crate is not yet listed as a dependency in `Cargo.toml` (a workspace may hold
    several of them); adding it there comes first.

## Instructions

The skill's script `./update-crate-docs.sh` must be run directly, no need to read it first. It
populates `docs_mcp_server` with up-to-date docs for every crate dependency of the current
workspace.

Redirecting its output must be avoided: the output is short and very informative. It prints new
crates added to `docs_mcp_server` (crates that were scraped previously are not printed).

Documentation for a needed crate that is still missing from `docs_mcp_server` after the run must
be reported to the user immediately.
