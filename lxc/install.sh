#!/usr/bin/env bash
# Bellwether Automated Installer for Debian / Ubuntu LXC Containers
#
# Usage:
#   Run inside a Debian 12+ or Ubuntu 22.04+ LXC container as root:
#     bash lxc/install.sh
#
#   Or pass options / environment variables:
#     LLM_BASE_URL="http://192.168.1.50:11434/v1" \
#     LLM_MODEL="llama3.3" \
#     SEC_USER_AGENT="BellwetherResearch/0.1 (you@example.com)" \
#     bash lxc/install.sh
#
#   Options:
#     --src <dir>             Path to existing Bellwether source directory
#     --repo <url>            Git repository URL to clone if --src is not local
#     --branch <branch>       Git branch to checkout (default: main)
#     --port <port>           HTTP listen port (default: 8080)
#     --llm-url <url>         OpenAI-compatible LLM base URL
#     --llm-api-key <key>     Optional LLM API key
#     --llm-model <model>     Optional LLM model ID (leave blank for auto-discovery)
#     --sec-user-agent <ua>   SEC EDGAR compliant User-Agent string
#     --skip-build            Reuse existing binaries/dist if already built
#     -h, --help              Show this help message

set -euo pipefail

# Defaults (overridable via env vars or CLI flags)
BELLWETHER_REPO="${BELLWETHER_REPO:-}"
BELLWETHER_BRANCH="${BELLWETHER_BRANCH:-main}"
BELLWETHER_SRC="${BELLWETHER_SRC:-}"
PORT="${PORT:-8080}"
LLM_BASE_URL="${LLM_BASE_URL:-http://127.0.0.1:11434/v1}"
LLM_API_KEY="${LLM_API_KEY:-}"
LLM_MODEL="${LLM_MODEL:-}"
SEC_USER_AGENT="${SEC_USER_AGENT:-BellwetherResearch/0.1 (research@bellwether.local)}"
NEWS_REFRESH_HOURS="${NEWS_REFRESH_HOURS:-24}"
SKIP_BUILD=0

INSTALL_DIR="/opt/bellwether"
SRC_DIR="/opt/bellwether/src"
STATIC_DIR="/opt/bellwether/static"
DATA_DIR="/var/lib/bellwether"
CONFIG_DIR="/etc/bellwether"
ENV_FILE="${CONFIG_DIR}/bellwether.env"
SERVICE_FILE="/etc/systemd/system/bellwether.service"
BIN_PATH="/usr/local/bin/bellwether-server"

log()  { printf '\033[1;34m[bellwether]\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m[warn]\033[0m %s\n' "$*" >&2; }
die()  { printf '\033[1;31m[error]\033[0m %s\n' "$*" >&2; exit 1; }

usage() {
    sed -n '2,25p' "$0" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --src)            BELLWETHER_SRC="$2"; shift 2 ;;
        --repo)           BELLWETHER_REPO="$2"; shift 2 ;;
        --branch)         BELLWETHER_BRANCH="$2"; shift 2 ;;
        --port)           PORT="$2"; shift 2 ;;
        --llm-url)        LLM_BASE_URL="$2"; shift 2 ;;
        --llm-api-key)    LLM_API_KEY="$2"; shift 2 ;;
        --llm-model)      LLM_MODEL="$2"; shift 2 ;;
        --sec-user-agent) SEC_USER_AGENT="$2"; shift 2 ;;
        --skip-build)     SKIP_BUILD=1; shift ;;
        -h|--help)        usage; exit 0 ;;
        *)                die "Unknown argument: $1 (use --help for usage)" ;;
    esac
done

if [[ "${EUID}" -ne 0 ]]; then
    die "This installer must be run as root inside the LXC container (try: sudo bash $0)."
fi

if ! command -v apt-get >/dev/null 2>&1; then
    die "Unsupported OS: apt-get not found. This script targets Debian 12+ and Ubuntu 22.04+ LXC containers."
fi

# Detect local source tree if script is executed from inside a cloned repo
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CANDIDATE_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
if [[ -z "${BELLWETHER_SRC}" && -f "${CANDIDATE_ROOT}/backend/Cargo.toml" && -f "${CANDIDATE_ROOT}/frontend/package.json" ]]; then
    BELLWETHER_SRC="${CANDIDATE_ROOT}"
fi

log "Installing system packages..."
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    git \
    gnupg \
    build-essential \
    pkg-config \
    libssl-dev \
    tzdata

# Install Node.js 22.x if missing or older than v20
install_node() {
    local need_node=0
    if ! command -v node >/dev/null 2>&1; then
        need_node=1
    else
        local major
        major="$(node -v | sed 's/^v//' | cut -d. -f1)"
        if [[ "${major}" -lt 20 ]]; then
            need_node=1
        fi
    fi

    if [[ "${need_node}" -eq 1 ]]; then
        log "Installing Node.js 22.x from NodeSource..."
        mkdir -p /etc/apt/keyrings
        curl -fsSL https://deb.nodesource.com/gpgkey/nodesource-repo.gpg.key \
            | gpg --dearmor --yes -o /etc/apt/keyrings/nodesource.gpg
        echo "deb [signed-by=/etc/apt/keyrings/nodesource.gpg] https://deb.nodesource.com/node_22.x nodistro main" \
            > /etc/apt/sources.list.d/nodesource.list
        apt-get update -qq
        apt-get install -y --no-install-recommends nodejs
    else
        log "Using existing Node.js $(node -v)."
    fi
}

# Install Rust stable toolchain via rustup if cargo is missing
install_rust() {
    if [[ -f "${HOME}/.cargo/env" ]]; then
        # shellcheck disable=SC1091
        source "${HOME}/.cargo/env"
    fi

    if ! command -v cargo >/dev/null 2>&1; then
        log "Installing Rust stable toolchain via rustup..."
        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
            | sh -s -- -y --profile minimal --default-toolchain stable
        # shellcheck disable=SC1091
        source "${HOME}/.cargo/env"
    else
        log "Using existing Rust $(rustc --version)."
    fi
}

# Prepare source tree
prepare_source() {
    mkdir -p "${INSTALL_DIR}"

    if [[ -n "${BELLWETHER_SRC}" ]]; then
        log "Using local source directory: ${BELLWETHER_SRC}"
        if [[ "${BELLWETHER_SRC}" != "${SRC_DIR}" ]]; then
            rm -rf "${SRC_DIR}"
            mkdir -p "${SRC_DIR}"
            cp -a "${BELLWETHER_SRC}/." "${SRC_DIR}/"
        fi
    elif [[ -n "${BELLWETHER_REPO}" ]]; then
        if [[ -d "${SRC_DIR}/.git" ]]; then
            log "Updating existing checkout in ${SRC_DIR}..."
            git -C "${SRC_DIR}" fetch origin "${BELLWETHER_BRANCH}"
            git -C "${SRC_DIR}" checkout "${BELLWETHER_BRANCH}"
            git -C "${SRC_DIR}" pull --ff-only origin "${BELLWETHER_BRANCH}"
        else
            log "Cloning ${BELLWETHER_REPO} (branch: ${BELLWETHER_BRANCH})..."
            rm -rf "${SRC_DIR}"
            git clone --depth 1 --branch "${BELLWETHER_BRANCH}" "${BELLWETHER_REPO}" "${SRC_DIR}"
        fi
    else
        die "Could not locate Bellwether source tree. Run this script from a cloned Bellwether repo, or pass --src <path> or --repo <git-url>."
    fi

    [[ -f "${SRC_DIR}/backend/Cargo.toml" ]] || die "Missing backend/Cargo.toml in ${SRC_DIR}"
    [[ -f "${SRC_DIR}/frontend/package.json" ]] || die "Missing frontend/package.json in ${SRC_DIR}"
}

build_frontend() {
    log "Building Svelte frontend..."
    pushd "${SRC_DIR}/frontend" >/dev/null
    if [[ -f package-lock.json ]]; then
        npm ci
    else
        npm install
    fi
    npm run build
    popd >/dev/null

    [[ -d "${SRC_DIR}/frontend/dist" ]] || die "Frontend build did not produce frontend/dist"
    rm -rf "${STATIC_DIR}"
    mkdir -p "${STATIC_DIR}"
    cp -a "${SRC_DIR}/frontend/dist/." "${STATIC_DIR}/"
}

build_backend() {
    log "Building Rust release binary (bellwether-server)..."
    pushd "${SRC_DIR}/backend" >/dev/null
    if [[ -f Cargo.lock ]]; then
        cargo build --release --bin bellwether-server --locked || cargo build --release --bin bellwether-server
    else
        cargo build --release --bin bellwether-server
    fi
    popd >/dev/null

    local built_bin="${SRC_DIR}/backend/target/release/bellwether-server"
    [[ -x "${built_bin}" ]] || die "Expected binary not found at ${built_bin}"
    install -m 0755 "${built_bin}" "${BIN_PATH}"
}

setup_user_and_dirs() {
    if ! id -u bellwether >/dev/null 2>&1; then
        log "Creating system user 'bellwether'..."
        useradd --system --home-dir "${INSTALL_DIR}" --shell /usr/sbin/nologin --user-group bellwether
    fi

    mkdir -p "${INSTALL_DIR}" "${STATIC_DIR}" "${DATA_DIR}" "${CONFIG_DIR}"
    chown -R bellwether:bellwether "${INSTALL_DIR}" "${DATA_DIR}"
    chmod 0750 "${DATA_DIR}"
}

write_env_file() {
    if [[ -f "${ENV_FILE}" ]]; then
        log "Preserving existing configuration at ${ENV_FILE}."
        return
    fi

    log "Writing initial configuration to ${ENV_FILE}..."
    cat > "${ENV_FILE}" <<EOF
# Bellwether runtime configuration (sourced by bellwether.service)
PORT=${PORT}
DATABASE_URL=sqlite://${DATA_DIR}/bellwether.db?mode=rwc
STATIC_DIR=${STATIC_DIR}

# OpenAI-compatible LLM endpoint (Ollama, vLLM, llama.cpp, LM Studio, OpenAI, OpenRouter)
LLM_BASE_URL=${LLM_BASE_URL}
LLM_API_KEY=${LLM_API_KEY}
LLM_MODEL=${LLM_MODEL}

# SEC EDGAR fair-access User-Agent (AppName/Version (contact@domain))
SEC_USER_AGENT=${SEC_USER_AGENT}

# Daily news auto-refresh interval (hours)
NEWS_REFRESH_HOURS=${NEWS_REFRESH_HOURS}
RUST_LOG=info,bellwether_server=info,bellwether_data=info
EOF
    chown root:bellwether "${ENV_FILE}"
    chmod 0640 "${ENV_FILE}"
}

install_service() {
    log "Installing systemd service at ${SERVICE_FILE}..."
    if [[ -f "${SRC_DIR}/lxc/bellwether.service" ]]; then
        install -m 0644 "${SRC_DIR}/lxc/bellwether.service" "${SERVICE_FILE}"
    else
        die "Missing ${SRC_DIR}/lxc/bellwether.service"
    fi

    systemctl daemon-reload
    systemctl enable bellwether.service
    systemctl restart bellwether.service
}

verify_health() {
    log "Waiting for Bellwether health check on http://127.0.0.1:${PORT}/api/health ..."
    local attempt
    for attempt in $(seq 1 20); do
        if curl -fsS "http://127.0.0.1:${PORT}/api/health" >/dev/null 2>&1; then
            local ip
            ip="$(hostname -I 2>/dev/null | awk '{print $1}')"
            log "Bellwether is up and healthy!"
            printf '\n'
            printf '  Web UI:       http://%s:%s\n' "${ip:-localhost}" "${PORT}"
            printf '  Config file:  %s\n' "${ENV_FILE}"
            printf '  SQLite DB:    %s/bellwether.db\n' "${DATA_DIR}"
            printf '  Logs:         journalctl -u bellwether -f\n'
            printf '\n'
            return 0
        fi
        sleep 1
    done

    warn "Health check did not respond within 20s. Inspect logs with: journalctl -u bellwether -n 50 --no-pager"
    return 1
}

prepare_source
if [[ "${SKIP_BUILD}" -eq 0 ]]; then
    install_node
    install_rust
    build_frontend
    build_backend
else
    log "Skipping build (--skip-build)."
fi
setup_user_and_dirs
write_env_file
install_service
verify_health
