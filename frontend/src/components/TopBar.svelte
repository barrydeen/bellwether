<script lang="ts">
  import {
    Search,
    Sun,
    Moon,
    Plus,
    TrendingUp,
    Settings,
    LayoutDashboard,
    Loader2,
  } from '@lucide/svelte';
  import { api } from '../lib/api';
  import { router } from '../lib/router.svelte';
  import { theme } from '../lib/theme.svelte';
  import type { TickerSearchResult } from '../lib/types';

  interface Props {
    onQuickAdd: (ticker: string) => void;
    llmConfigured: boolean;
  }

  let { onQuickAdd, llmConfigured }: Props = $props();

  let query = $state('');
  let results = $state<TickerSearchResult[]>([]);
  let loading = $state(false);
  let open = $state(false);
  let selectedIndex = $state(0);
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  let searchContainer = $state<HTMLDivElement | null>(null);

  function resultName(r: TickerSearchResult): string {
    return r.company_name || '';
  }

  function handleInput() {
    const q = query.trim();
    if (debounceTimer) clearTimeout(debounceTimer);
    if (!q) {
      results = [];
      open = false;
      loading = false;
      return;
    }

    loading = true;
    open = true;
    debounceTimer = setTimeout(async () => {
      try {
        const res = await api.searchStocks(q);
        results = res.slice(0, 8);
        selectedIndex = 0;
      } catch {
        results = [];
      } finally {
        loading = false;
      }
    }, 180);
  }

  function selectTicker(ticker: string) {
    query = '';
    results = [];
    open = false;
    router.goStock(ticker);
  }

  function handleKeydown(e: KeyboardEvent) {
    if (!open) {
      if (e.key === 'Enter' && query.trim()) {
        selectTicker(query.trim().toUpperCase());
      }
      return;
    }
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      selectedIndex = Math.min(selectedIndex + 1, Math.max(0, results.length - 1));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      selectedIndex = Math.max(0, selectedIndex - 1);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (results[selectedIndex]) {
        selectTicker(results[selectedIndex].ticker);
      } else if (query.trim()) {
        selectTicker(query.trim().toUpperCase());
      }
    } else if (e.key === 'Escape') {
      open = false;
    }
  }

  function handleWindowClick(e: MouseEvent) {
    if (searchContainer && !searchContainer.contains(e.target as Node)) {
      open = false;
    }
  }
</script>

<svelte:window onclick={handleWindowClick} />

<header
  class="no-print h-14 sticky top-0 z-30 bg-[var(--bg-surface)]/95 backdrop-blur hairline-b px-4 lg:px-6 flex items-center justify-between gap-4"
>
  <!-- Mobile Brand & Nav -->
  <div class="flex lg:hidden items-center gap-2">
    <button
      onclick={() => router.goDashboard()}
      class="w-7 h-7 rounded-md bg-[var(--accent-primary)] flex items-center justify-center text-white cursor-pointer"
      title="Research Desk"
    >
      <TrendingUp class="w-4 h-4" />
    </button>
    <button
      onclick={() => router.goDashboard()}
      class="p-1.5 rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer"
      title="Dashboard"
    >
      <LayoutDashboard class="w-4 h-4" />
    </button>
    <button
      onclick={() => router.goSettings()}
      class="p-1.5 rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer"
      title="Settings"
    >
      <Settings class="w-4 h-4" />
    </button>
  </div>

  <!-- Global Ticker Quick Search -->
  <div bind:this={searchContainer} class="relative flex-1 max-w-xl">
    <div class="relative flex items-center">
      <Search class="w-4 h-4 text-[var(--text-muted)] absolute left-3 pointer-events-none" />
      <input
        type="text"
        bind:value={query}
        oninput={handleInput}
        onfocus={() => {
          if (query.trim() && results.length > 0) open = true;
        }}
        onkeydown={handleKeydown}
        placeholder="Jump to US ticker or company (e.g. GOOGL, AAPL, MSFT, NVDA)..."
        class="w-full bg-[var(--bg-input)] border border-[var(--border-subtle)] focus:border-[var(--accent-primary)] rounded-md pl-9 pr-9 py-1.5 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] outline-none transition-colors"
      />
      {#if loading}
        <Loader2 class="w-4 h-4 text-[var(--text-muted)] animate-spin absolute right-3" />
      {/if}
    </div>

    {#if open}
      <div
        class="absolute left-0 right-0 mt-1.5 bg-[var(--bg-surface)] border border-[var(--border-strong)] rounded-lg shadow-xl overflow-hidden z-50"
      >
        {#if results.length === 0 && !loading}
          <div class="px-3.5 py-3 text-xs text-[var(--text-muted)] flex items-center justify-between">
            <span>No SEC matches for "{query.trim()}"</span>
            {#if query.trim().length <= 6}
              <button
                onclick={() => selectTicker(query.trim().toUpperCase())}
                class="text-[var(--accent-primary)] hover:underline font-medium cursor-pointer"
              >
                Open {query.trim().toUpperCase()} anyway →
              </button>
            {/if}
          </div>
        {:else}
          <div class="divide-y divide-[var(--border-subtle)]">
            {#each results as r, idx (r.ticker + r.cik)}
              <div
                class="flex items-center justify-between px-3 py-2 text-left transition-colors {idx ===
                selectedIndex
                  ? 'bg-[var(--bg-hover)]'
                  : 'hover:bg-[var(--bg-hover)]/60'}"
              >
                <button
                  onclick={() => selectTicker(r.ticker)}
                  class="flex-1 flex items-center gap-3 min-w-0 text-left cursor-pointer"
                >
                  <span
                    class="mono-num text-xs font-semibold px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] border border-[var(--border-subtle)] text-[var(--text-primary)] shrink-0"
                  >
                    {r.ticker}
                  </span>
                  <div class="min-w-0">
                    <div class="text-xs font-medium text-[var(--text-primary)] truncate">
                      {resultName(r)}
                    </div>
                    <div class="text-[10px] mono-num text-[var(--text-muted)]">
                      CIK {r.cik}
                    </div>
                  </div>
                </button>
                <button
                  onclick={(e) => {
                    e.stopPropagation();
                    open = false;
                    query = '';
                    onQuickAdd(r.ticker);
                  }}
                  class="ml-2 px-2 py-1 rounded text-[11px] font-medium bg-[var(--bg-elevated)] hover:bg-[var(--accent-primary)] hover:text-white text-[var(--text-secondary)] border border-[var(--border-subtle)] flex items-center gap-1 transition-colors cursor-pointer shrink-0"
                  title="Add to Watchlist / Owned"
                >
                  <Plus class="w-3 h-3" />
                  Track
                </button>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </div>

  <!-- Right Controls -->
  <div class="flex items-center gap-2 shrink-0">
    <button
      onclick={() => router.goSettings()}
      class="hidden sm:inline-flex items-center gap-1.5 px-2.5 py-1 rounded-md text-xs border border-[var(--border-subtle)] bg-[var(--bg-elevated)] hover:border-[var(--border-strong)] transition-colors cursor-pointer"
      title="Configure OpenAI-compatible LLM Endpoint"
    >
      <span
        class="w-1.5 h-1.5 rounded-full {llmConfigured
          ? 'bg-[var(--accent-emerald)]'
          : 'bg-[var(--accent-amber)]'}"
      ></span>
      <span class="text-[var(--text-secondary)]">
        {llmConfigured ? 'AI Ready' : 'Setup LLM'}
      </span>
    </button>

    <button
      onclick={() => theme.toggle()}
      class="p-2 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:border-[var(--border-strong)] transition-colors cursor-pointer"
      title={theme.isDark ? 'Switch to Light Theme' : 'Switch to Dark Theme'}
      aria-label="Toggle color theme"
    >
      {#if theme.isDark}
        <Sun class="w-4 h-4" />
      {:else}
        <Moon class="w-4 h-4" />
      {/if}
    </button>
  </div>
</header>
