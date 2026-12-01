# Changelog

All notable changes to **Bellwether** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-01

### Added

- **Public Financial Data & Valuation Engine (`bellwether-data`)**:
  - SEC EDGAR XBRL Company Facts & Submissions client with polite rate limiting (`<= 8 req/sec`), GAAP tag alias normalization, multi-year annual (up to 10 years) and quarterly statement extraction, and clean 10-K/10-Q HTML excerpt parsing.
  - Yahoo Finance public chart API price client (live quotes, 1Y daily & 5Y weekly history) with automatic Stooq CSV fallback.
  - Public news aggregation from Google News RSS, Yahoo Finance RSS, and SEC 8-K filings with title/URL deduplication.
  - Deterministic financial ratios engine (Profitability Margins, ROE/ROA/ROIC, Leverage & Liquidity, Valuation Multiples) and 1Y/3Y/5Y CAGRs.
  - Valuation engine featuring auto-calibrated Base/Bull/Bear DCF models, interactive custom DCF recalculation, 5×5 WACC vs. Terminal Growth sensitivity matrix, Reverse DCF implied growth solver, Multiples valuation, and Graham Number.
- **Backend API & Multi-Agent Research Server (`bellwether-server`)**:
  - Axum REST + Server-Sent Events (SSE) server backed by embedded SQLite (`sqlx`) with automatic schema initialization and static SPA serving.
  - Six-stage multi-agent Equity Research Team (Data & Filings Gatherer, Business & Moat Analyst, Financial & Valuation Analyst, Risk & Bear Case Analyst, News & Catalyst Analyst, and Chief Research Officer) streaming live progress via SSE and saving standardized Markdown + structured reports.
  - Background Daily News scheduler and AI highlight/digest analyzer (sentiment, materiality, category, key takeaways).
  - Universal OpenAI-compatible LLM client with `/v1/models` auto-discovery and reasoning-model `<think>` handling.
  - **Per-Task / Per-Agent Model Routing**: Assign dedicated models per research specialist agent and daily news summarizer via `POST /api/settings/models`, `PUT /api/settings`, or `LLM_MODEL_*` environment variables, with per-stage `model_used` attribution in jobs and reports.
- **Institutional Research Terminal UI (`frontend/`)**:
  - Svelte 5 + TypeScript + Tailwind CSS v4 + Apache ECharts SPA with dark/light themes, tabular numerals, and global SEC ticker search.
  - Research Desk / Watchlist Dashboard (Owned vs. Watchlist tracking + Daily News Highlights feed).
  - Stock Research Workspace with 5 tabs: Overview & Financials, Financial Ratios Over Time, Valuation & Interactive DCF (Football Field + 5×5 Sensitivity Heatmap), Deep Research Reports (live SSE tracker + print/Markdown export), and Daily News & SEC Filings.
  - Settings view with live `/v1/models` discovery, connection testing, and Per-Agent Model Routing controls.
- **Deployment & Open-Source Packaging**:
  - Multi-stage `Dockerfile` (Node 22 → Rust → Debian slim) and `docker-compose.yml` with persistent `/data` volume and healthcheck.
  - Debian/Ubuntu LXC automated installer (`lxc/install.sh`), unprivileged-safe systemd unit (`lxc/bellwether.service`), and Proxmox VE / Incus / Linux LXC guide (`lxc/README.md`).
  - MIT License and standard open-source community documentation (`README.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `CHANGELOG.md`, and GitHub issue/PR templates).
