---
description: |
  How to work with docs_mcp_server's crates documentation database: keeping it up-to-date with the
  project's dependencies and searching it for the API documentation of a crate. Intended for use
  whenever the API documentation of a crate used in the project is needed, and is mandatory right
  after adding new dependencies (crates) to the project (usually by running `cargo add` or editing
  Cargo.toml directly).
name: docs-mcp-server-crates
---

`docs_mcp_server` MCP is the tool for accessing documentation of crates used in this project. This
skill describes how to use it properly for accessing API documentation of Rust crates.

## Updating Documentation Database

Keeping the database in sync with the dependencies of the current workspace is the agent's task.
It is very important to keep the database up-to-date.

### When To Update

1.  `docs_mcp_server` has no documentation about a crate used in this project;
2.  The moment after adding new crates to the project (literally the very next command after
    `cargo add <crate_name>`);
3.  Whenever the need is unclear. The script is non-destructive, so running it never harms.

### When Not To Update

1.  The desired crate is not yet listed as a dependency in `Cargo.toml` (a workspace may hold
    several of them); adding it there comes first.

### Update Instructions

To update the database with up-to-date documentation the following snippet must be executed:

``` sh
./update-crate-docs.sh
```

The skill's script must be run directly, no need to read it first. It populates `docs_mcp_server`
with up-to-date docs for every crate dependency of the current workspace.

Redirecting its output must be avoided: the output is short and very informative. It prints a
`Scraped <crate>:<version>` line for every crate, whether newly scraped or already indexed.

Documentation for a needed crate that is still missing from `docs_mcp_server` after the run must
be reported to the user immediately.

## Finding Relevant Documentation

Crates are indexed under the library name `cargo_crates__<crate>` (e.g. `cargo_crates__tokio` for
the crate `tokio`); that name must be used when querying `docs_mcp_server` for a crate's
documentation.
