# Release checklist (Windows desktop + Monday market test)

## Version alignment

- [ ] `Cargo.toml` workspace version
- [ ] `apps/web/package.json`
- [ ] `apps/desktop/package.json`
- [ ] `apps/desktop/src-tauri/tauri.conf.json`
- [ ] Git tag `vX.Y.Z`

## Quality gates

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [ ] `cargo test --workspace --locked`
- [ ] Frontend typecheck / lint / test / build
- [ ] `.\scripts\build-desktop.ps1` produces NSIS exe
- [ ] `.\scripts\verify-desktop-release.ps1` passes
- [ ] GitHub Actions release workflow green (do not invent success)

## Runtime acceptance

- [ ] Installer installs per-user
- [ ] App starts without Rust/Node/VS Code
- [ ] Backend health OK on loopback
- [ ] Skills load from bundled resources
- [ ] SQLite persists across restart
- [ ] Ollama optional path works
- [ ] Clean shutdown — no orphan backend
- [ ] Live recommendations remain blocked

## Docs

- [ ] Release notes list known Yahoo delay / paper-trading limits
- [ ] SHA256SUMS published
- [ ] Prerelease labeled (not production trading ready)
