---
name: trader-news
version: "1.0.0"
description: >-
  Monitors official Fed RSS and permitted financial headlines for SPY relevance.
  Deduplicates, stores first-observed timestamps, and never invents articles.
permitted_tools:
  - fetch_news_rss
  - list_news
  - economic_calendar
forbidden_tools:
  - place_order
  - shell_exec
  - arbitrary_network
output_schema: NewsItemList
---

# Trader News (OptionDesk native)

Adapted from day-trader-skill `trader-news` (MIT) for SPY research — Rust runtime.

## Required inputs

- Symbol context (default SPY)
- Provider health
- Relevance threshold

## Rules

- Headlines are leads, not facts.
- Never invent articles when providers fail.
- Distinguish publication time from first-observed / retrieval time.
- Yahoo Finance RSS is unofficial and may be delayed.
- Do not create bullish/bearish trade signals from headlines alone.
- Event proximity increases caution only.

## Outputs

- Normalized `NewsItem` records
- SPY relevance score
- Provider health snapshot

## Failure states

- Provider HTTP error → record unhealthy, continue quantitative engine
- Invalid XML → skip provider, do not fabricate items
