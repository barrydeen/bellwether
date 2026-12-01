<script lang="ts">
  import {
    LayoutDashboard,
    Settings,
    TrendingUp,
    Bookmark,
    Briefcase,
    Activity,
    Plus,
  } from '@lucide/svelte';
  import { router } from '../lib/router.svelte';
  import type { WatchlistItem } from '../lib/types';
  import { deltaClass, fmtPercent } from '../lib/format';

  interface Props {
    watchlist: WatchlistItem[];
    llmConfigured: boolean;
    onOpenAdd: () => void;
  }

  let { watchlist, llmConfigured, onOpenAdd }: Props = $props();

  let owned = $derived(watchlist.filter((w) => w.category === 'owned'));
  let watching = $derived(watchlist.filter((w) => w.category !== 'owned'));
  let activeTicker = $derived(router.current.name === 'stock' ? router.current.ticker : null);
</script>

<aside
  class="no-print w-60 shrink-0 hidden lg:flex flex-col h-screen sticky top-0 bg-[var(--bg-surface)] hairline-r select-none"
>
  <!-- Brand Header -->
  <button
    onclick={() => router.goDashboard()}
    class="flex items-center gap-2.5 px-4 h-14 hairline-b text-left hover:bg-[var(--bg-hover)]/50 transition-colors cursor-pointer"
  >
    <div
      class="w-7 h-7 rounded-md bg-[var(--accent-primary)] flex items-center justify-center text-white shadow-sm"
    >
      <TrendingUp class="w-4 h-4 stroke-[2.25]" />
    </div>
    <div class="min-w-0">
      <div class="text-sm font-semibold tracking-tight text-[var(--text-primary)] leading-tight">
        BELLWETHER
      </div>
      <div class="text-[10px] uppercase tracking-[0.14em] text-[var(--text-muted)] font-medium">
        Equity Research Desk
      </div>
    </div>
  </button>

  <!-- Primary Nav -->
  <nav class="p-2.5 space-y-0.5 hairline-b">
    <button
      onclick={() => router.goDashboard()}
      class="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-md text-[13px] font-medium transition-colors cursor-pointer {router
        .current.name === 'dashboard'
        ? 'bg-[var(--accent-primary-soft)] text-[var(--accent-primary)]'
        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
    >
      <LayoutDashboard class="w-4 h-4 shrink-0" />
      <span>Research Desk</span>
    </button>

    <button
      onclick={() => router.goSettings()}
      class="w-full flex items-center justify-between gap-2.5 px-2.5 py-2 rounded-md text-[13px] font-medium transition-colors cursor-pointer {router
        .current.name === 'settings'
        ? 'bg-[var(--accent-primary-soft)] text-[var(--accent-primary)]'
        : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
    >
      <span class="flex items-center gap-2.5">
        <Settings class="w-4 h-4 shrink-0" />
        <span>Settings & LLM</span>
      </span>
      <span
        class="w-2 h-2 rounded-full {llmConfigured
          ? 'bg-[var(--accent-emerald)]'
          : 'bg-[var(--accent-amber)]'}"
        title={llmConfigured ? 'LLM Endpoint Configured' : 'LLM Not Configured'}
      ></span>
    </button>
  </nav>

  <!-- Tracked Tickers Quick Jump -->
  <div class="flex-1 overflow-y-auto px-2.5 py-3 space-y-4">
    <div>
      <div class="flex items-center justify-between px-2 mb-1.5">
        <span class="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] flex items-center gap-1.5">
          <Briefcase class="w-3 h-3" />
          Owned ({owned.length})
        </span>
        <button
          onclick={onOpenAdd}
          class="text-[var(--text-muted)] hover:text-[var(--text-primary)] p-0.5 rounded hover:bg-[var(--bg-hover)] cursor-pointer"
          title="Add Ticker"
        >
          <Plus class="w-3.5 h-3.5" />
        </button>
      </div>

      {#if owned.length === 0}
        <p class="px-2 text-[11px] text-[var(--text-muted)]">No positions tracked</p>
      {:else}
        <div class="space-y-0.5">
          {#each owned as item (item.ticker)}
            <button
              onclick={() => router.goStock(item.ticker)}
              class="w-full flex items-center justify-between px-2 py-1.5 rounded-md text-left transition-colors cursor-pointer {activeTicker ===
              item.ticker
                ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] ring-1 ring-[var(--border-strong)]'
                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
            >
              <div class="min-w-0 pr-2">
                <div class="text-xs font-semibold mono-num text-[var(--text-primary)]">
                  {item.ticker}
                </div>
                <div class="text-[11px] text-[var(--text-muted)] truncate">
                  {item.company_name}
                </div>
              </div>
              <div class="text-right shrink-0">
                {#if item.cached_change_pct !== null}
                  <div class="text-[11px] font-medium mono-num {deltaClass(item.cached_change_pct)}">
                    {fmtPercent(item.cached_change_pct, 2, true)}
                  </div>
                {/if}
              </div>
            </button>
          {/each}
        </div>
      {/if}
    </div>

    <div>
      <div class="flex items-center justify-between px-2 mb-1.5">
        <span class="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)] flex items-center gap-1.5">
          <Bookmark class="w-3 h-3" />
          Watchlist ({watching.length})
        </span>
      </div>

      {#if watching.length === 0}
        <p class="px-2 text-[11px] text-[var(--text-muted)]">No watchlist tickers</p>
      {:else}
        <div class="space-y-0.5">
          {#each watching as item (item.ticker)}
            <button
              onclick={() => router.goStock(item.ticker)}
              class="w-full flex items-center justify-between px-2 py-1.5 rounded-md text-left transition-colors cursor-pointer {activeTicker ===
              item.ticker
                ? 'bg-[var(--bg-elevated)] text-[var(--text-primary)] ring-1 ring-[var(--border-strong)]'
                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
            >
              <div class="min-w-0 pr-2">
                <div class="text-xs font-semibold mono-num text-[var(--text-primary)]">
                  {item.ticker}
                </div>
                <div class="text-[11px] text-[var(--text-muted)] truncate">
                  {item.company_name}
                </div>
              </div>
              <div class="text-right shrink-0">
                {#if item.cached_change_pct !== null}
                  <div class="text-[11px] font-medium mono-num {deltaClass(item.cached_change_pct)}">
                    {fmtPercent(item.cached_change_pct, 2, true)}
                  </div>
                {/if}
              </div>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  </div>

  <!-- Footer Status -->
  <div class="px-3.5 py-2.5 hairline-t flex items-center justify-between text-[11px] text-[var(--text-muted)]">
    <span class="flex items-center gap-1.5">
      <Activity class="w-3.5 h-3.5 text-[var(--accent-emerald)]" />
      <span>SEC EDGAR Live</span>
    </span>
    <span class="mono-num">v0.1</span>
  </div>
</aside>
