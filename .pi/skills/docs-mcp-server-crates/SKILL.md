---
description: |
  How to keep docs_mcp_server's (MCP) crates documentation database up-to-date. Use right after
  adding new dependencies (crates) to the project (usually by running `cargo add` or editing
  Cargo.toml directly) to receive up-to-date API documentation for newly added crates.
name: docs-mcp-server-crates
---

`docs_mcp_server` MCP is the tool for accessing documentation of crates used in this project. But
it's the agents task to keep the database in sync with dependencies used in this workspace. Here
is how to do it.

This skill helps populate `docs_mcp_server` with up-to-date docs for every crate dependency of
current workspace.

## When to use

1.  `docs_mcp_server` does not have a documentation about a crate used in this project;
2.  The moment after adding new crates to the project (literary the very next command after
    `cargo add <crate_name>`);
3.  Whenever you are unsure. The script is non-destructive so running it will never harm.

## When not to use

1.  The create you want to use is not listed in `Cargo.toml` (there could be multiple of them in
    the workspace) as a dependency yet. Add it there first.

## Instructions

Run this skill's script: `./update-crate-docs.sh` (NEVER READ IT, JUST RUN). You SHALL never
redirect it's output, the output is short and information is very useful. When launched with no
additional arguments the script will print new crates added to `docs_mcp_server` (it does not
print crates that are already scraped).

After running the script, if the documentation for a crate you need is still missing from
`docs_mcp_server`, report it to the user immediately.
