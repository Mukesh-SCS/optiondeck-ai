# Skill Architecture

## Separation of concerns

1. **Deterministic Rust** (`crates/skill-engine`) — indicators, scanner, MTF, regime, entry, exit geometry, risk, decision, SQLite lifecycle.
2. **Structured I/O schemas** — serde types for hits, plans, decisions, eligibility.
3. **Optional Ollama reasoning** — bounded prompts from `skills/*/SKILL.md` explain results only.

SKILL.md files never execute commands, access credentials, bypass risk, or submit orders.

## Registry

`SkillRegistry::load_from_dir("skills")` parses YAML frontmatter:

- name, version, description
- required_inputs, preconditions
- permitted_tools (shell/broker/order/credential forbidden)
- dependencies, failure_conditions, output_schema
- markdown body → Ollama guidance

## Pipeline order

```text
Market Data → Scanner → Entry → Exit Plan → Risk → Decision
```

Canonical evaluation timeframes (configurable): 1h context, 15m trend, 5m setup, optional 1m entry. Chart UI timeframe does not redefine the strategy engine.

## Safety

- Incomplete candles cannot confirm setups
- Confirmed underlying setup ≠ confirmed options trade
- Missing verified options quotes → `live_options_eligibility = BLOCKED`
- Ollama failure does not stop quantitative engine
- Frontend flags cannot override risk guardian
