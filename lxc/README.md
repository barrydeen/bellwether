# Running Bellwether in an LXC Container

Bellwether ships with a single Rust binary (`bellwether-server`) serving both the REST/SSE API and the compiled Svelte frontend, backed by an embedded SQLite database. This makes it an ideal fit for lightweight Linux Containers (**Proxmox VE**, **Incus / LXD**, or native **LXC**) without needing Docker-in-LXC.

## Recommended Container Resources

| Resource | Build Phase | Runtime Only |
| --- | --- | --- |
| **OS Template** | Debian 12 (Bookworm) or Ubuntu 24.04 LTS | Debian 12 / Ubuntu 24.04 |
| **vCPU** | 2–4 cores | 1–2 cores |
| **RAM** | 2–4 GB (Rust release compilation) | 256–512 MB |
| **Disk** | 8–10 GB (includes Rust/Node toolchains) | 2 GB + SQLite growth |
| **Container Type** | Unprivileged LXC (nesting not required) | Unprivileged LXC |

---

## Option 1: Proxmox VE

### 1. Create the Debian 12 LXC container

On your Proxmox VE host shell (adjust storage pool `local-lvm`, bridge `vmbr0`, and container ID `120` to match your environment):

```bash
# Ensure Debian 12 template is downloaded
pveam update
pveam download local debian-12-standard_12.7-1_amd64.tar.zst

# Create an unprivileged container
pct create 120 local:vztmpl/debian-12-standard_12.7-1_amd64.tar.zst \
  --hostname bellwether \
  --cores 4 \
  --memory 4096 \
  --swap 1024 \
  --rootfs local-lvm:10 \
  --net0 name=eth0,bridge=vmbr0,ip=dhcp \
  --unprivileged 1 \
  --onboot 1 \
  --start 1
```

### 2. Copy or clone Bellwether into the container and run the installer

Enter the container shell:

```bash
pct enter 120
```

Inside the container, clone the repository (or push your local checkout with `pct push` / `scp`) and run `lxc/install.sh`:

```bash
apt-get update && apt-get install -y git
git clone https://github.com/bellwether-research/bellwether.git /tmp/bellwether-src
cd /tmp/bellwether-src

bash lxc/install.sh \
  --llm-url "http://192.168.1.50:11434/v1" \
  --llm-model "" \
  --sec-user-agent "BellwetherResearch/0.1 (you@example.com)"
```

> **Tip**: Leave `--llm-model` empty to auto-discover the first model served by your OpenAI-compatible endpoint, or configure/change it later in the Bellwether **Settings** UI.

---

## Option 2: Incus / LXD

```bash
# 1. Launch a Debian 12 container
incus launch images:debian/12 bellwether

# 2. Push your local Bellwether checkout into the container (or git clone inside)
incus file push -r /path/to/bellwether bellwether/root/

# 3. Run the automated installer inside the container
incus exec bellwether -- bash /root/bellwether/lxc/install.sh \
  --llm-url "http://192.168.1.50:11434/v1" \
  --sec-user-agent "BellwetherResearch/0.1 (you@example.com)"

# 4. (Optional) Expose port 8080 on the Incus host
incus config device add bellwether http proxy \
  listen=tcp:0.0.0.0:8080 \
  connect=tcp:127.0.0.1:8080
```

---

## Option 3: Plain Linux LXC

```bash
lxc-create -n bellwether -t download -- -d debian -r bookworm -a amd64
lxc-start -n bellwether
lxc-attach -n bellwether -- bash -c '
  apt-get update && apt-get install -y git
  git clone https://github.com/bellwether-research/bellwether.git /tmp/bellwether-src
  cd /tmp/bellwether-src && bash lxc/install.sh
'
```

---

## Configuration, Operations & Backups

### Runtime Configuration
Edit `/etc/bellwether/bellwether.env` and restart the service:

```bash
nano /etc/bellwether/bellwether.env
systemctl restart bellwether
```

You can also change LLM endpoint settings, API keys, model selection, SEC User-Agent, and news refresh interval directly from the **Settings** view in the web UI (stored in SQLite).

### Service Logs & Status

```bash
systemctl status bellwether
journalctl -u bellwether -f
curl -s http://127.0.0.1:8080/api/health
```

### Backing Up Data
All watchlists, financial snapshots, research reports, news highlights, and settings live in a single SQLite database at `/var/lib/bellwether/bellwether.db`:

```bash
# Safe online backup (install sqlite3 if needed)
sqlite3 /var/lib/bellwether/bellwether.db ".backup '/root/bellwether-backup-$(date +%F).db'"
```

### Upgrading
Re-run `lxc/install.sh` against an updated checkout. Existing `/etc/bellwether/bellwether.env` and `/var/lib/bellwether/bellwether.db` files are preserved automatically.
