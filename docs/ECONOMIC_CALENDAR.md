# Economic calendar

## Sources

- FOMC decision dates seeded from published Fed calendar (https://www.federalreserve.gov/monetarypolicy/fomccalendars.htm)
- BLS ICS parser for `bls.ics`-style VEVENT (https://www.bls.gov/schedule/news_release/bls.ics) — optional live fetch
- BEA schedule — documented for future adapter

## Rules

- `consensus_value` is **always null** unless a verified official source supplies it
- No AI-invented releases or postponements
- Proximity warnings are caution-only, not trade signals
