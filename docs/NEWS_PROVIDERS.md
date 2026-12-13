# News providers

| ID | URL | Reliability | Notes |
|----|-----|-------------|-------|
| fed_monetary | https://www.federalreserve.gov/feeds/press_monetary.xml | Official | Verified HTTP 200 |
| fed_all | https://www.federalreserve.gov/feeds/press_all.xml | Official | Board press releases |
| yahoo_spy | Yahoo Finance SPY headline RSS | Unofficial | May be delayed; not real-time |

Polling: 300s background + `POST /api/news/refresh`. Conditional `If-None-Match` / `If-Modified-Since` when providers send ETag/Last-Modified.

Storage: `data/news.db` (gitignored runtime). Idempotent upserts preserve `first_observed_at`.
