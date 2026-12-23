# TetraMesh Desktop (PhaseLink Dashboard)

Tauri 2.x shell + React/TypeScript frontend for the TetraMesh PhaseLink Dashboard
(Sections 24-31, 41 of `Tetra_Mesh__Architecture.md`).

## Layout

```
desktop/
├── src/                     # React + TypeScript frontend
│   ├── components/          # PhaseExplorer, ResourceMonitor, WorkloadControl,
│   │                        # ConnectionControl, AdaptiveTransport, MainDashboard
│   ├── hooks/               # useDashboardState (10Hz poll, Section 26.4)
│   ├── lib/                 # tauri invoke wrappers, types, formatters
│   ├── App.tsx
│   ├── main.tsx
│   └── styles.css
├── src-tauri/               # Tauri shell (thin launcher over tetramesh-desktop)
│   ├── Cargo.toml
│   ├── build.rs
│   ├── tauri.conf.json
│   ├── icons/
│   └── src/main.rs
├── package.json
├── tsconfig.json
├── tsconfig.node.json
└── vite.config.ts
```

The Rust **backend** (dashboard state model + command handlers) lives in
`crates/tetramesh-desktop` and is always compilable and unit-tested without a
WebView toolchain. The Tauri shell is deliberately thin.

## Prerequisites

- Node.js 18+ and npm
- The Tauri system WebView dependencies:
  - **Linux:** `webkit2gtk-4.1`, `libayatana-appindicator3`, `librsvg2-dev`
    (see <https://tauri.app/start/prerequisites/>)
  - **Windows:** WebView2 (preinstalled on Windows 11 / recent Windows 10)
- Rust toolchain (workspace root)

## Develop

```bash
cd desktop
npm install
npm run tauri dev
```

`beforeDevCommand` starts Vite on port 1420 and `devUrl` points the WebView at it.

## Build

```bash
cd desktop
npm run tauri build
```

Bundles per `tauri.conf.json` (`targets: "all"`): `.msi`/`.exe` on Windows,
`.AppImage`/`.deb` on Linux (Milestone M16, Section 42.3).

## Icons

`src-tauri/icons/icon.png` is a **placeholder**. Replace it with a real icon and
regenerate the platform icon set with:

```bash
npm run tauri icon path/to/tetramesh-icon.png
```

## Testing the backend without a WebView

All backend logic is unit-tested directly:

```bash
cargo test -p tetramesh-desktop
```
