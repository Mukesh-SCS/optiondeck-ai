# GitHub Actions

## Workflows

| Workflow | File | Purpose |
|---|---|---|
| CI | `.github/workflows/ci.yml` | fmt, clippy, tests, frontend build on push/PR |
| Release Windows | `.github/workflows/release-windows.yml` | NSIS installer + prerelease assets |

## CI

Runs on `windows-latest` for Rust and frontend jobs. Unit tests must not require live Yahoo, paid APIs or Ollama.

## Release

Triggered by `v*` tags or manual `workflow_dispatch`.

Produces:

- NSIS Setup.exe
- `SHA256SUMS.txt`
- `RELEASE_NOTES.md`

Publishes a **prerelease** only when the installer artifact exists.

## Local parity

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --locked
cd apps/web; npm ci; npm run typecheck; npm run lint; npm test; npm run build
.\scripts\build-desktop.ps1
```

## Signing

Optional Authenticode signing via GitHub Actions secrets can be added later. Early betas may ship unsigned — document that fact; never claim a signature that was not verified.
