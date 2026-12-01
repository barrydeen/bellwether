# Contributing to Bellwether

Thank you for your interest in contributing to **Bellwether**! We welcome bug reports, feature suggestions, documentation improvements, financial modeling enhancements, and pull requests from the community.

Please read our [Code of Conduct](CODE_OF_CONDUCT.md) before participating.

---

## Development Setup

### Prerequisites

- **Rust** (stable toolchain via [rustup](https://rustup.rs/))
- **Node.js** 20+ and **npm**
- An OpenAI-compatible LLM endpoint for testing AI features (e.g., local [Ollama](https://ollama.com/), vLLM, llama.cpp, LM Studio, OpenAI, or OpenRouter)

### 1. Fork & Clone

```bash
git clone https://github.com/barrydeen/bellwether.git
cd bellwether
cp .env.example .env
```

Edit `.env` to set your local LLM endpoint and a descriptive `SEC_USER_AGENT` (per SEC EDGAR fair-access rules, e.g., `BellwetherResearch/0.1 (you@example.com)`). Never commit `.env` or SQLite database files.

### 2. Run the Rust Backend

```bash
cd backend
cargo run --bin bellwether-server
```

The Axum server listens on `http://0.0.0.0:8080` and initializes `data/bellwether.db` automatically via embedded `sqlx` migrations.

### 3. Run the Svelte 5 Frontend

In a separate terminal:

```bash
cd frontend
npm install
npm run dev
```

Vite serves the UI at `http://localhost:5173` and proxies `/api/*` requests to `http://127.0.0.1:8080`.

---

## Repository Structure

```text
bellwether/
├── backend/
│   ├── Cargo.toml                     # Cargo workspace root
│   └── crates/
│       ├── bellwether-data/           # SEC EDGAR XBRL/filings, Yahoo/Stooq prices, RSS news, ratios & DCF engine
│       └── bellwether-server/         # Axum REST/SSE API, SQLite persistence, LLM client, multi-agent research team
├── frontend/                          # Svelte 5 + Vite + Tailwind CSS + Apache ECharts SPA
├── lxc/                               # Debian/Ubuntu LXC installer, systemd unit & Proxmox/Incus guide
├── Dockerfile                         # Multi-stage production container image
└── docker-compose.yml                 # Docker Compose deployment
```

---

## Testing & Quality Checks

Before opening a pull request, please verify that all checks pass locally with zero errors:

```bash
# 1. Backend formatting, unit tests, and workspace build
cd backend
cargo fmt --check
cargo test
cargo build --bin bellwether-server

# 2. Frontend type checking and production bundle
cd ../frontend
npm run check
npm run build
```

> **Note on live SEC/market integration tests**: Tests in `bellwether-data` that query public SEC EDGAR or market endpoints respect SEC rate limits and require outbound HTTPS access. Please be mindful not to hammer SEC.gov endpoints in tight loops.

If you modify Docker or LXC packaging files, also validate:

```bash
docker compose config --quiet
bash -n lxc/install.sh
```

---

## Pull Request Guidelines

1. **Keep changes focused**: Prefer small, self-contained PRs addressing one bug or feature at a time.
2. **Preserve deterministic finance math**: Financial calculations (ratios, CAGRs, DCF, sensitivity matrices, multiples) belong in `bellwether-data` with unit tests — never ask an LLM to invent financial numbers.
3. **Keep data sources public & key-free**: Core data ingestion must rely on credible public sources (SEC EDGAR, public market feeds, public RSS) without requiring paid proprietary data API keys.
4. **Update documentation**: Update `README.md`, `.env.example`, `docker-compose.yml`, and `CHANGELOG.md` whenever you add configuration options or API endpoints.
5. **No secrets or personal data**: Double-check `git diff` to ensure no API keys, `.env` files, database dumps, or private LAN IPs are included.

### Reporting Bugs & Requesting Features

- For bugs, open an issue using the [Bug Report template](.github/ISSUE_TEMPLATE/bug_report.md).
- For new features or valuation models, use the [Feature Request template](.github/ISSUE_TEMPLATE/feature_request.md).
- For security vulnerabilities, please follow [SECURITY.md](SECURITY.md) instead of opening a public issue.
