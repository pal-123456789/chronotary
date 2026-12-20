# Editors

`chronotary-lsp` is a standard LSP 3.17 server over stdio (synchronous, no tokio).
Build it from the repository with:

```text
cargo install --path crates/chronotary-lsp --locked
```

The server handles workflow YAML, Kubernetes `CronJob` manifests and crontabs that the
editor sends with `textDocument/didOpen`, `textDocument/didChange`,
`textDocument/didSave` and `textDocument/didClose`. It does not walk the filesystem:
only open buffers are scanned, with the scanner's 1 MiB per-document cap and a cap of
200 open documents. There is no network access.

Capabilities: full text sync, UTF-16 positions, hover, and quick-fix code actions.
Hover shows the English sentence, the next five runs (local time with the zone
abbreviation and UTC), the evidence line and lint notes. Code actions are offered only
after an exact equality proof:

- CP004 in a Kubernetes/robfig document: `Make the OR portable: 1-31/2` (replaces the
  day-of-month field). A crontab gets the diagnostic only.
- CP003 where the day-of-month field covers 1-31: `Remove the redundant day-of-month`.
- SC004 for an unquoted cron value in a workflow: `Quote the cron string`.

Unrecognized methods receive `MethodNotFound`; malformed messages are logged to stderr
and the server continues.

Optional `initializationOptions`:

```json
{
  "runtimeCrontab": "cronie",
  "assumeK8sZone": "UTC",
  "failOn": "warning"
}
```

`runtimeCrontab` selects the runtime for crontab buffers, `assumeK8sZone` is used for a
`CronJob` without `spec.timeZone`, and `failOn` is the lowest severity shown in hover
lint notes.

## Neovim

With Neovim's built-in LSP client (`vim.lsp.start`, 0.8 or newer):

```lua
vim.lsp.start{cmd={"chronotary-lsp"}, filetypes={"yaml","crontab"}}
```

Add the same call to a `FileType` autocmd if the buffer is opened after startup.

## Helix

Add the server and the language entries to `languages.toml`:

```toml
[language-server.chronotary-lsp]
command = "chronotary-lsp"

[[language]]
name = "yaml"
language-servers = ["chronotary-lsp"]

[[language]]
name = "crontab"
language-servers = ["chronotary-lsp"]
```

## VS Code

VS Code has no built-in generic stdio LSP client. Use a generic LSP client extension
from the marketplace (for example `vscode-glspc`; this is a name, not an endorsement)
and configure its server command as `chronotary-lsp` for `yaml` and `crontab` files.
