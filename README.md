# Bellwether

**Open-source institutional-grade AI equity research platform — powered by public SEC EDGAR filings, deterministic valuation models, and your own OpenAI-compatible LLM.**

[![License: MIT](https://img.shields.io/badge/License-MIT-emerald.svg)](LICENSE)
[![Backend: Rust](https://img.shields.io/badge/Backend-Rust%20%2B%20Axum%20%2B%20SQLite-orange.svg)](backend/)
[![Frontend: Svelte 5](https://img.shields.io/badge/Frontend-Svelte%205%20%2B%20ECharts-ff3e00.svg)](frontend/)
[![Deploy: Docker & LXC](https://img.shields.io/badge/Deploy-Docker%20%7C%20LXC-2496ed.svg)](docker-compose.yml)

Bellwether combines verified public financial data with a coordinated multi-agent AI research team so individual investors, analysts, and hobbyists can research any US public company without paying for proprietary data terminals or cloud SaaS subscriptions.

---

## Key Features

- **100% Public, Credible Data Sources (Zero Paid Data API Keys)**
  - **SEC EDGAR XBRL & Submissions API**: Multi-year annual (up to 10 years) and quarterly financial statements, company metadata, and full-text 10-K / 10-Q filing excerpts (Business, Risk Factors, MD&A) with direct links to official SEC.gov filings.
  - **Market Pricing**: Live quotes, daily changes, 52-week ranges, and 1Y daily / 5Y weekly historical price series via Yahoo Finance public chart API with automatic Stooq CSV fallback.
  - **Public News & Material Events**: Aggregated and deduplicated Google News RSS, Yahoo Finance RSS, and SEC 8-K filings.
- **Interactive Financial Dashboards & Ratio Trends**
  - Publication-quality Apache ECharts visualizations for Revenue, Operating Income, Net Income, Operating Cash Flow vs. CapEx & Free Cash Flow, Balance Sheet strength (Cash vs. Debt & Equity), and Stock Price history.
  - Multi-year ratio tracking across Profitability Margins (Gross, Operating, Net, FCF), Capital Returns (ROE, ROA, ROIC), Leverage & Liquidity (Debt/Equity, Current Ratio, Net Debt/EBITDA, Interest Coverage), and Valuation Multiples (P/E, EV/EBITDA, EV/Revenue, P/FCF, P/B, FCF Yield) plus 1Y/3Y/5Y CAGRs.
- **Deterministic Institutional Valuation Suite**
  - Auto-calibrated **Base, Bull, and Bear DCF** scenarios grounded in historical revenue growth and FCF margins.
  - **Interactive DCF Sandbox**: Adjust 5-year revenue growth, target FCF margin, WACC, and terminal growth live to recalculate intrinsic value, margin of safety, and a **5×5 WACC vs. Terminal Growth Sensitivity Heatmap**.
  - **Reverse DCF Implied Growth**, **Multiples Valuation** (P/E, EV/EBITDA, P/FCF), **Graham Number**, and a **Valuation Football Field** range chart.
- **Multi-Agent AI Equity Research Team**
  - Orchestrates six specialized research stages with real-time Server-Sent Events (SSE) progress streaming:
    1. **Data & Filings Gatherer** *(deterministic)* — refreshes SEC XBRL financials, ratios, valuation models, 10-K/10-Q excerpts, and recent news/8-Ks.
    2. **Business & Moat Analyst** — evaluates business model, competitive moat, and growth drivers from real SEC filings.
    3. **Financial & Valuation Analyst** — audits multi-year financial quality, capital allocation, DCF scenarios, and multiples.
    4. **Risk & Bear Case Analyst** — stress-tests 10-K risk factors, balance sheet leverage, and key watch items.
    5. **News & Catalyst Analyst** — synthesizes recent headlines and 8-K events into near-term catalysts.
    6. **Chief Research Officer (Lead Editor)** — synthesizes all sections into a standardized Equity Research Report with Executive Summary, Verdict (`Strong Buy` / `Buy` / `Hold` / `Watch` / `Caution` / `Avoid`), Conviction, and Fair Value Estimate, exportable as Markdown or print-ready PDF.
- **Daily News Highlights & Portfolio Watchlist**
  - Track **Owned** holdings (with optional shares and average cost) and **Watchlist** tickers.
  - Background scheduler periodically pulls fresh public news and generates concise 1–2 sentence AI highlights, sentiment (`bullish` / `neutral` / `bearish`), materiality (`high` / `medium` / `low`), and daily digests.
- **Bring Your Own OpenAI-Compatible LLM & Per-Agent Model Routing**
  - Works out of the box with local **Ollama**, **vLLM**, **llama.cpp**, **LM Studio**, or hosted **OpenAI** / **OpenRouter** endpoints, with live `/v1/models` discovery and clean handling of reasoning/thinking models.
  - **Per-Task Model Routing**: Assign different models to each specialist agent and summarization task in **Settings** (or via env vars) — e.g., route flagship/reasoning models to the Chief Research Officer and Financial/Moat/Risk analysts, and a fast/economical model to high-volume Daily News summarization.

---

## Architecture

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│                              Bellwether (Port 8080)                          │
│                                                                              │
│  ┌────────────────────────────────────┐   ┌───────────────────────────────┐  │
│  │   Svelte 5 + TypeScript + ECharts  │   │  Rust / Axum Backend Server   │  │
│  │   (Static SPA served at / )        │◄─►│  REST + SSE API (/api/*)      │  │
│  └────────────────────────────────────┘   │  • Multi-Agent Research Team  │  │
│                                           │  • Daily News Scheduler       │  │
│                                           │  • OpenAI-Compat LLM Client   │  │
│                                           └──────┬───────────────┬────────┘  │
│                                                  │               │           │
│                                    ┌─────────────▼────┐   ┌──────▼────────┐  │
│                                    │ bellwether-data  │   │ SQLite (sqlx) │  │
│                                    │ • SEC EDGAR XBRL │   │ /data/        │  │
│                                    │ • Yahoo / Stooq  │   │ bellwether.db │  │
│                                    │ • RSS + 8-K Feed │   └───────────────┘  │
│                                    │ • Ratios & DCF   │                      │
│                                    └──────────────────┘                      │
└───────────────────────────────────────┬──────────────────────────┬───────────┘
                                        │                          │
                          ┌─────────────▼─────────────┐  ┌─────────▼──────────┐
                          │ Public Financial Sources  │  │ OpenAI-Compat LLM  │
                          │ SEC.gov • Yahoo • Stooq   │  │ Ollama • vLLM •    │
                          │ Google News & Yahoo RSS   │  │ llama.cpp • OpenAI │
                          └───────────────────────────┘  └────────────────────┘
```

### Repository Layout

```text
bellwether/
├── backend/
│   ├── Cargo.toml                     # Rust workspace root
│   └── crates/
│       ├── bellwether-data/           # SEC EDGAR, market prices, news RSS, ratios & DCF engine
│       └── bellwether-server/         # Axum API, SQLite persistence, LLM client, multi-agent team
├── frontend/                          # Svelte 5 + Vite + Tailwind CSS + Apache ECharts SPA
├── lxc/                               # Debian/Ubuntu LXC installer, systemd unit & Proxmox/Incus guide
├── Dockerfile                         # Multi-stage Node -> Rust -> Debian slim production image
├── docker-compose.yml                 # One-command Docker Compose deployment
├── .env.example                       # Configuration template
└── LICENSE                            # MIT License
```

---

## Quick Start with Docker

The fastest way to run Bellwether is via Docker Compose. A single container builds and serves both the Rust API and the compiled Svelte UI on port `8080`, storing all data in a persistent `/data` volume.

```bash
# 1. Clone the repository
git clone https://github.com/barrydeen/bellwether.git
cd bellwether

# 2. Create your environment file and set your LLM endpoint & SEC User-Agent
cp .env.example .env
# Edit .env (e.g., set LLM_BASE_URL, LLM_API_KEY, LLM_MODEL, SEC_USER_AGENT)

# 3. Build and start Bellwether
docker compose up -d --build
```

Open **http://localhost:8080** in your browser.

> **Connecting to a local LLM running on the Docker host**: `docker-compose.yml` maps `host.docker.internal` to the host gateway automatically, so `LLM_BASE_URL=http://host.docker.internal:11434/v1` connects directly to Ollama (or any local OpenAI-compatible server listening on the host).

Check container status and logs:

```bash
docker compose logs -f bellwether
curl -s http://localhost:8080/api/health
```

---

## Quick Start with LXC (Proxmox VE / Incus / Linux LXC)

Bellwether runs natively inside a lightweight Debian 12 or Ubuntu 24.04 LXC container with a dedicated `systemd` service and zero Docker overhead.

Inside a fresh Debian/Ubuntu LXC container as `root`:

```bash
apt-get update && apt-get install -y git
git clone https://github.com/barrydeen/bellwether.git /tmp/bellwether-src
cd /tmp/bellwether-src

bash lxc/install.sh \
  --llm-url "http://192.168.1.50:11434/v1" \
  --sec-user-agent "BellwetherResearch/0.1 (you@example.com)"
```

See **[lxc/README.md](lxc/README.md)** for full step-by-step **Proxmox VE**, **Incus / LXD**, and **Linux LXC** setup, backups, and upgrade instructions.

---

## Local Development

### Prerequisites
- **Rust** (stable toolchain with `cargo`)
- **Node.js** 20+ and `npm`

### 1. Start the Rust Backend

```bash
cp .env.example .env
# Optionally export variables from .env or pass inline:
cd backend
LLM_BASE_URL="http://localhost:11434/v1" \
SEC_USER_AGENT="BellwetherResearch/0.1 (you@example.com)" \
cargo run --bin bellwether-server
```

The backend listens on `http://0.0.0.0:8080` and automatically initializes `data/bellwether.db` with embedded SQLite migrations.

### 2. Start the Svelte Dev Server

In a second terminal:

```bash
cd frontend
npm install
npm run dev
```

Vite serves the UI (typically on `http://localhost:5173`) and proxies `/api/*` requests directly to `http://127.0.0.1:8080`.

### 3. Run Tests & Production Build

```bash
# Rust unit and integration tests
cd backend && cargo test

# Frontend type checks and production bundle (outputs to frontend/dist)
cd frontend && npm run build
```

To run the full production single-binary mode locally:

```bash
STATIC_DIR="$(pwd)/frontend/dist" cargo run --manifest-path backend/Cargo.toml --release --bin bellwether-server
```

---

## OpenAI-Compatible LLM Setup

Bellwether connects to any server implementing the standard OpenAI `/v1/models` and `/v1/chat/completions` endpoints. You can configure it via environment variables or update and test it live inside the **Settings** view (`/settings`).

| Provider | Example `LLM_BASE_URL` | `LLM_API_KEY` | `LLM_MODEL` |
| --- | --- | --- | --- |
| **Ollama** | `http://localhost:11434/v1` | *(leave empty)* | `qwen2.5:14b` / `llama3.3` / *(blank for auto)* |
| **vLLM / SGLang** | `http://your-gpu-host:8000/v1` | *(optional)* | *(leave blank to auto-discover from `/v1/models`)* |
| **llama.cpp server** | `http://localhost:8080/v1` | *(leave empty)* | *(leave blank to auto-discover)* |
| **LM Studio** | `http://localhost:1234/v1` | `lm-studio` | *(leave blank to auto-discover)* |
| **OpenAI** | `https://api.openai.com/v1` | `sk-...` | `gpt-4o` / `gpt-4o-mini` |
| **OpenRouter** | `https://openrouter.ai/api/v1` | `sk-or-...` | `anthropic/claude-3.5-sonnet` |

> **Tip**: Leaving `LLM_MODEL` empty (or `"auto"`) automatically selects the first model returned by `GET {LLM_BASE_URL}/models`.

### Per-Agent / Per-Task Model Routing

When your OpenAI-compatible endpoint serves multiple models (e.g., OpenRouter, OpenAI, LiteLLM, Ollama, or multi-model vLLM gateways), you can route each specialist agent and summarization task to a dedicated model in **Settings → Agent Model Routing** (`/settings`) — populated live from `/v1/models` with an optional custom model ID fallback — or pre-configure defaults via environment variables:

| Task Key | Environment Variable | Agent / Task | Recommended Tier |
| --- | --- | --- | --- |
| `business_moat` | `LLM_MODEL_BUSINESS_MOAT` | Business & Moat Analyst (10-K/10-Q qualitative analysis) | Complex Analysis |
| `financial_valuation` | `LLM_MODEL_FINANCIAL_VALUATION` | Financial & Valuation Analyst (ratios, DCF & financials) | Complex Analysis |
| `risk_bear` | `LLM_MODEL_RISK_BEAR` | Risk & Bear Case Analyst (adversarial risk analysis) | Complex Analysis |
| `news_catalyst` | `LLM_MODEL_NEWS_CATALYST` | News & Catalyst Analyst (research report catalysts) | Balanced / Fast |
| `chief_editor` | `LLM_MODEL_CHIEF_EDITOR` | Chief Research Officer (executive synthesis, verdict & fair value) | Flagship Synthesis |
| `news_summarizer` | `LLM_MODEL_NEWS_SUMMARIZER` | Daily News & Digest Summarizer (high-volume headline highlights) | Fast / Economical |

Any task left blank inherits the global default `LLM_MODEL`. Research pipeline stages and generated reports record which model ran each specialist stage.

---

## Configuration Reference

| Variable | Default | Description |
| --- | --- | --- |
| `PORT` | `8080` | HTTP port the server binds to (`0.0.0.0:$PORT`). |
| `DATABASE_URL` | `sqlite://data/bellwether.db?mode=rwc` | SQLite connection URI (Docker uses `sqlite:///data/bellwether.db?mode=rwc`). |
| `STATIC_DIR` | *(unset locally; `/app/static` in Docker)* | Directory containing compiled Svelte static assets (`frontend/dist`). |
| `LLM_BASE_URL` | `http://localhost:11434/v1` | Base URL for an OpenAI-compatible `/v1` API. |
| `LLM_API_KEY` | *(empty)* | Optional Bearer API key for the LLM endpoint. |
| `LLM_MODEL` | *(empty / auto)* | Global default model ID; auto-discovered from `/v1/models` if unset or `auto`. |
| `LLM_MODEL_BUSINESS_MOAT` | *(inherits `LLM_MODEL`)* | Optional model override for the Business & Moat Analyst agent. |
| `LLM_MODEL_FINANCIAL_VALUATION` | *(inherits `LLM_MODEL`)* | Optional model override for the Financial & Valuation Analyst agent. |
| `LLM_MODEL_RISK_BEAR` | *(inherits `LLM_MODEL`)* | Optional model override for the Risk & Bear Case Analyst agent. |
| `LLM_MODEL_NEWS_CATALYST` | *(inherits `LLM_MODEL`)* | Optional model override for the News & Catalyst Analyst agent. |
| `LLM_MODEL_CHIEF_EDITOR` | *(inherits `LLM_MODEL`)* | Optional model override for the Chief Research Officer (Lead Editor) agent. |
| `LLM_MODEL_NEWS_SUMMARIZER` | *(inherits `LLM_MODEL`)* | Optional model override for Daily News highlights & digest summarization. |
| `SEC_USER_AGENT` | `BellwetherResearch/0.1 (research@bellwether.local)` | User-Agent sent to `sec.gov` (see SEC Compliance below). |
| `NEWS_REFRESH_HOURS` | `24` | Background news refresh interval in hours for watched/owned tickers. |
| `RUST_LOG` | `info,bellwether_server=info,bellwether_data=info` | Tracing log filter level. |

---

## API Overview

| Method & Endpoint | Description |
| --- | --- |
| `GET /api/health` | Service health and version check |
| `GET/PUT /api/settings`, `POST /api/settings/models`, `POST /api/settings/test-llm` | Read/update settings (including `agent_models`), discover `/v1/models`, and test LLM connectivity |
| `GET/POST /api/watchlist`, `PATCH/DELETE /api/watchlist/:ticker` | Manage owned holdings and watchlist items |
| `GET /api/stocks/search?q=...` | Search US public companies by ticker or name (SEC EDGAR directory) |
| `GET /api/stocks/:ticker/overview`, `POST .../refresh` | Company profile, quote, price history, and SEC filings list |
| `GET /api/stocks/:ticker/financials` | Multi-year normalized annual/quarterly statements, ratios, and CAGRs |
| `GET /api/stocks/:ticker/valuation`, `POST .../valuation/dcf` | Auto-calibrated Base/Bull/Bear DCF, multiples, sensitivity grid, and live custom DCF |
| `POST /api/stocks/:ticker/research` | Launch a multi-agent AI deep research job |
| `GET /api/stocks/:ticker/research/jobs/:job_id` (`.../stream`) | Poll or stream (SSE) live research team progress |
| `GET /api/stocks/:ticker/reports`, `GET /api/reports/:id` | List historical research reports and fetch full structured + Markdown reports |
| `GET /api/stocks/:ticker/news`, `POST .../news/refresh`, `GET /api/news/feed` | Retrieve or refresh daily AI news highlights and digests |

---

## SEC EDGAR Fair-Access Compliance

SEC.gov requires automated clients accessing EDGAR APIs (`www.sec.gov` and `data.sec.gov`) to declare a descriptive `User-Agent` header containing an application name and valid contact email address, and to keep request rates below 10 requests per second.

- Bellwether includes a built-in rate limiter (<= 8 req/sec) and local caching.
- Before deploying, set `SEC_USER_AGENT` in `.env`, `docker-compose.yml`, `/etc/bellwether/bellwether.env`, or the **Settings** page to your own contact identifier, for example:
  ```text
  SEC_USER_AGENT="BellwetherResearch/0.1 (your-name@yourdomain.com)"
  ```

---

## Contributing & Community

Contributions are welcome! Please review our community documentation before getting started:

- **[Contributing Guide](CONTRIBUTING.md)** — local setup, testing commands, and PR guidelines
- **[Code of Conduct](CODE_OF_CONDUCT.md)** — community standards (Contributor Covenant v2.1)
- **[Security Policy](SECURITY.md)** — vulnerability reporting and self-hosted security notes
- **[Changelog](CHANGELOG.md)** — version history and release notes

---

## Disclaimer

Bellwether is open-source financial research software provided for educational and informational purposes only. Nothing generated by Bellwether — including financial calculations, DCF valuations, news highlights, or AI-generated research reports — constitutes investment, legal, or tax advice. Always verify source SEC filings and consult a qualified financial advisor before making investment decisions.

## License

Licensed under the [MIT License](LICENSE) — Copyright © 2026 Bellwether Contributors.
