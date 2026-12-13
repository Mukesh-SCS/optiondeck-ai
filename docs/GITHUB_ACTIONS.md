# GitHub Actions

## Root cause (v0.2.0-beta.1)

| Run | Result | Actual cause |
|---|---|---|
| Release / Build Windows NSIS | failure at Checkout | `actions/checkout@v4` → `fatal: mismatched algorithms: client sha1; server sha256` |
| CI / Rust + Frontend | failure at Checkout | `couldn't find remote ref` for 64-char SHA-256 commit |

Repository object format: **sha256** (`git rev-parse --show-object-format`).

## Fix

- `actions/checkout@v6.0.3` with `GIT_DEFAULT_HASH: sha256`
- Post-checkout verification that object format is `sha256` and `HEAD == GITHUB_SHA` (full identifier, not truncated)
- Frontend production assets verified before Tauri packaging
- Native PowerShell failures propagate via `$LASTEXITCODE`

Do not rewrite tag `v0.2.0-beta.1`. Ship corrections as `v0.2.0-beta.2` after CI is green.
