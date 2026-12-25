# Tetra VS Code Extension

Provides Tetra syntax highlighting and connects to `Tetra lsp` for diagnostics,
hover, go-to-definition, document symbols, completion, and formatting.

## Build

```bash
cd editors/vscode
npm install
npm run compile
```

Package with `vsce package` or load the folder in VS Code Extension Development
Host. The extension invokes `Tetra lsp`; ensure `Tetra` is on `PATH` or set
`tetra.serverPath` in settings.
