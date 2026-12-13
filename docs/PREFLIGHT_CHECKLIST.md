# Preflight checklist

Run: `.\scripts\preflight.ps1`

- [ ] Rust toolchain present (dev) / or using NSIS desktop build (end user)
- [ ] Node.js present (dev browser workflow)
- [ ] `configs/default.toml` exists
- [ ] `skills/` present
- [ ] Ollama optional at `http://127.0.0.1:11434` with `qwen3:4b-instruct`
- [ ] No paid API keys required
- [ ] `MARKET_DATA_MODE` not set to simulated unless intentional
- [ ] Port 8080 free for browser workflow (desktop uses ephemeral port)
