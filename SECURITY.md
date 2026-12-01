# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| `0.1.x` (`main`) | Yes |

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues.

Instead, report vulnerabilities privately using **GitHub Security Advisories**:

1. Visit [https://github.com/barrydeen/bellwether/security/advisories/new](https://github.com/barrydeen/bellwether/security/advisories/new).
2. Provide a clear description of the vulnerability, steps to reproduce, potential impact, and any suggested mitigation.

We aim to acknowledge security reports within 72 hours and provide an initial assessment and remediation plan promptly.

---

## Local-First Security Model & Deployment Notes

Bellwether is designed primarily as a **self-hosted, single-user or trusted-LAN research workstation**:

- **No Built-in User Authentication**: Bellwether does not ship with multi-user authentication out of the box. Do **not** expose port `8080` directly to the public internet without placing it behind a reverse proxy with TLS and authentication (e.g., Caddy, Nginx + OAuth2 Proxy, Cloudflare Access, or Tailscale/WireGuard VPN).
- **LLM API Keys & Local SQLite Storage**:
  - Runtime settings — including `llm_api_key` if you configure a hosted provider — are stored in your local SQLite database (`data/bellwether.db` or `/var/lib/bellwether/bellwether.db`) and/or `.env` / `/etc/bellwether/bellwether.env`.
  - Keep filesystem permissions restricted (`chmod 600 .env`, `chmod 640 /etc/bellwether/bellwether.env`, `chmod 750 /var/lib/bellwether`) and never commit `.env` or `.db` files to version control.
- **Outbound Network Access & SSRF Awareness**:
  - Because `LLM_BASE_URL` is configurable via the Settings API (`PUT /api/settings`, `POST /api/settings/models`, `POST /api/settings/test-llm`), anyone with access to the Bellwether UI/API can direct outbound HTTP requests to arbitrary URLs. Restrict network access to trusted users only.
- **HTML / Markdown Rendering**:
  - AI-generated Markdown reports are sanitized with `DOMPurify` before rendering in the browser. Always keep frontend dependencies (`marked`, `dompurify`) updated.
- **SEC EDGAR Compliance**:
  - Set `SEC_USER_AGENT` to a valid contact identifier rather than reusing default values in shared deployments.
