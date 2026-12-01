<script lang="ts">
  import {
    Plus,
    Sparkles,
    ArrowUpRight,
    Newspaper,
    Briefcase,
    Bookmark,
    FileText,
    AlertTriangle,
    Pencil,
    Trash2,
    RefreshCw,
    ExternalLink,
    Search,
  } from '@lucide/svelte';
  import { api } from '../lib/api';
  import { router } from '../lib/router.svelte';
  import type { NewsArticle, WatchlistItem } from '../lib/types';
  import {
    deltaClass,
    fmtCompactCurrency,
    fmtPercent,
    fmtPrice,
    fmtRelativeTime,
  } from '../lib/format';
  import VerdictBadge from '../components/VerdictBadge.svelte';

  interface Props {
    watchlist: WatchlistItem[];
    loadingWatchlist: boolean;
    onRefreshWatchlist: () => Promise<void>;
    onOpenAdd: (prefill?: string) => void;
    onOpenEdit: (item: WatchlistItem) => void;
  }

  let { watchlist, loadingWatchlist, onRefreshWatchlist, onOpenAdd, onOpenEdit }: Props = $props();

  let filterTab = $state<'all' | 'owned' | 'watchlist'>('all');
  let localSearch = $state('');
  let newsArticles = $state<NewsArticle[]>([]);
  let loadingNews = $state(false);
  let newsFilter = $state<'all' | 'high' | 'bullish' | 'bearish'>('all');
  let removingTicker = $state<string | null>(null);

  async function loadNewsFeed() {
    loadingNews = true;
    try {
      const feed = await api.getNewsFeed({ limit: 25 });
      newsArticles = feed.articles ?? [];
    } catch {
      newsArticles = [];
    } finally {
      loadingNews = false;
    }
  }

  $effect(() => {
    // Load global news feed on mount / whenever watchlist changes size
    void watchlist.length;
    loadNewsFeed();
  });

  let filteredWatchlist = $derived.by(() => {
    const q = localSearch.trim().toLowerCase();
    return watchlist.filter((item) => {
      if (filterTab === 'owned' && item.category !== 'owned') return false;
      if (filterTab === 'watchlist' && item.category !== 'watchlist') return false;
      if (q) {
        return (
          item.ticker.toLowerCase().includes(q) ||
          item.company_name.toLowerCase().includes(q) ||
          (item.sector ?? '').toLowerCase().includes(q)
        );
      }
      return true;
    });
  });

  let filteredNews = $derived.by(() => {
    return newsArticles.filter((a) => {
      if (newsFilter === 'high') return (a.materiality ?? '').toLowerCase() === 'high';
      if (newsFilter === 'bullish') return (a.sentiment ?? '').toLowerCase() === 'bullish';
      if (newsFilter === 'bearish') return (a.sentiment ?? '').toLowerCase() === 'bearish';
      return true;
    });
  });

  let ownedCount = $derived(watchlist.filter((w) => w.category === 'owned').length);
  let watchCount = $derived(watchlist.filter((w) => w.category !== 'owned').length);
  let reportsCount = $derived(watchlist.filter((w) => !!w.latest_report_id).length);
  let materialNewsCount = $derived(
    newsArticles.filter((a) => (a.materiality ?? '').toLowerCase() === 'high').length
  );

  async function handleDelete(item: WatchlistItem) {
    removingTicker = item.ticker;
    try {
      await api.deleteWatchlist(item.ticker);
      await onRefreshWatchlist();
    } finally {
      removingTicker = null;
    }
  }
</script>

<div class="p-5 lg:p-7 max-w-[1600px] mx-auto space-y-6">
  <!-- Header Row -->
  <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
    <div>
      <h1 class="text-xl font-semibold tracking-tight text-[var(--text-primary)]">
        Research Desk
      </h1>
      <p class="text-xs text-[var(--text-secondary)] mt-0.5">
        Institutional equity monitoring, SEC EDGAR fundamentals, and multi-agent AI coverage.
      </p>
    </div>
    <div class="flex items-center gap-2">
      <button
        onclick={() => {
          onRefreshWatchlist();
          loadNewsFeed();
        }}
        class="btn-secondary"
        disabled={loadingWatchlist}
      >
        <RefreshCw class="w-3.5 h-3.5 {loadingWatchlist ? 'animate-spin' : ''}" />
        Refresh
      </button>
      <button onclick={() => onOpenAdd()} class="btn-primary">
        <Plus class="w-4 h-4" />
        Add Ticker
      </button>
    </div>
  </div>

  <!-- Portfolio Summary Strip -->
  <div class="grid grid-cols-2 lg:grid-cols-4 gap-3.5">
    <div class="card p-4 flex items-start justify-between">
      <div>
        <div class="text-[11px] font-medium uppercase tracking-wider text-[var(--text-muted)]">
          Owned Positions
        </div>
        <div class="text-2xl font-semibold mono-num text-[var(--text-primary)] mt-1">
          {ownedCount}
        </div>
        <div class="text-[11px] text-[var(--text-secondary)] mt-0.5">Active portfolio holdings</div>
      </div>
      <div class="p-2 rounded-md bg-[var(--accent-primary-soft)] text-[var(--accent-primary)]">
        <Briefcase class="w-4 h-4" />
      </div>
    </div>

    <div class="card p-4 flex items-start justify-between">
      <div>
        <div class="text-[11px] font-medium uppercase tracking-wider text-[var(--text-muted)]">
          Watchlist Coverage
        </div>
        <div class="text-2xl font-semibold mono-num text-[var(--text-primary)] mt-1">
          {watchCount}
        </div>
        <div class="text-[11px] text-[var(--text-secondary)] mt-0.5">
          {watchlist.length} total tracked equities
        </div>
      </div>
      <div class="p-2 rounded-md bg-[var(--bg-elevated)] text-[var(--text-secondary)]">
        <Bookmark class="w-4 h-4" />
      </div>
    </div>

    <div class="card p-4 flex items-start justify-between">
      <div>
        <div class="text-[11px] font-medium uppercase tracking-wider text-[var(--text-muted)]">
          AI Research Reports
        </div>
        <div class="text-2xl font-semibold mono-num text-[var(--text-primary)] mt-1">
          {reportsCount}
        </div>
        <div class="text-[11px] text-[var(--text-secondary)] mt-0.5">
          Companies with active verdict
        </div>
      </div>
      <div class="p-2 rounded-md bg-[var(--accent-emerald-soft)] text-[var(--accent-emerald)]">
        <FileText class="w-4 h-4" />
      </div>
    </div>

    <div class="card p-4 flex items-start justify-between">
      <div>
        <div class="text-[11px] font-medium uppercase tracking-wider text-[var(--text-muted)]">
          Material News Alerts
        </div>
        <div class="text-2xl font-semibold mono-num text-[var(--text-primary)] mt-1">
          {materialNewsCount}
        </div>
        <div class="text-[11px] text-[var(--text-secondary)] mt-0.5">
          High-materiality developments
        </div>
      </div>
      <div class="p-2 rounded-md bg-[var(--accent-amber-soft)] text-[var(--accent-amber)]">
        <AlertTriangle class="w-4 h-4" />
      </div>
    </div>
  </div>

  <!-- Main Content Grid: Watchlist Table (left) + Daily News Highlights (right) -->
  <div class="grid grid-cols-1 xl:grid-cols-12 gap-5 items-start">
    <!-- Watchlist & Holdings Table -->
    <section class="xl:col-span-8 card overflow-hidden">
      <div
        class="px-4 py-3 hairline-b flex flex-col sm:flex-row sm:items-center justify-between gap-3"
      >
        <!-- Filter Tabs -->
        <div class="flex items-center gap-1 bg-[var(--bg-elevated)] p-1 rounded-md border border-[var(--border-subtle)] w-fit">
          {#each [
            { id: 'all', label: `All (${watchlist.length})` },
            { id: 'owned', label: `Owned (${ownedCount})` },
            { id: 'watchlist', label: `Watchlist (${watchCount})` },
          ] as t}
            <button
              onclick={() => (filterTab = t.id as 'all' | 'owned' | 'watchlist')}
              class="px-2.5 py-1 rounded text-xs font-medium transition-colors cursor-pointer {filterTab ===
              t.id
                ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
            >
              {t.label}
            </button>
          {/each}
        </div>

        <!-- Inline Filter -->
        <div class="relative w-full sm:w-56">
          <Search class="w-3.5 h-3.5 text-[var(--text-muted)] absolute left-2.5 top-1/2 -translate-y-1/2" />
          <input
            type="text"
            bind:value={localSearch}
            placeholder="Filter tracked tickers..."
            class="w-full bg-[var(--bg-input)] border border-[var(--border-subtle)] rounded-md pl-8 pr-3 py-1 text-xs text-[var(--text-primary)] placeholder:text-[var(--text-muted)] outline-none focus:border-[var(--accent-primary)]"
          />
        </div>
      </div>

      {#if loadingWatchlist && watchlist.length === 0}
        <div class="p-10 text-center text-xs text-[var(--text-muted)]">
          Loading portfolio and watchlist...
        </div>
      {:else if watchlist.length === 0}
        <div class="p-12 text-center space-y-3">
          <div class="w-10 h-10 rounded-full bg-[var(--bg-elevated)] border border-[var(--border-subtle)] mx-auto flex items-center justify-center text-[var(--text-muted)]">
            <Briefcase class="w-5 h-5" />
          </div>
          <div>
            <h3 class="text-sm font-medium text-[var(--text-primary)]">Your Research Desk is empty</h3>
            <p class="text-xs text-[var(--text-secondary)] mt-1 max-w-sm mx-auto">
              Add any US public company ticker (e.g. GOOGL, AAPL, MSFT, NVDA) to pull live SEC EDGAR
              financials, interactive DCF valuation, and multi-agent AI research.
            </p>
          </div>
          <div class="flex items-center justify-center gap-2 pt-1">
            <button onclick={() => onOpenAdd('GOOGL')} class="btn-primary">
              <Plus class="w-3.5 h-3.5" />
              Track GOOGL
            </button>
            <button onclick={() => onOpenAdd()} class="btn-secondary">Add Custom Ticker</button>
          </div>
        </div>
      {:else if filteredWatchlist.length === 0}
        <div class="p-8 text-center text-xs text-[var(--text-muted)]">
          No tracked stocks match the current filter.
        </div>
      {:else}
        <div class="overflow-x-auto">
          <table class="w-full text-left border-collapse">
            <thead>
              <tr class="hairline-b text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)] bg-[var(--bg-elevated)]/50">
                <th class="py-2.5 pl-4 pr-3">Security</th>
                <th class="py-2.5 px-3 text-right">Price</th>
                <th class="py-2.5 px-3 text-right">1D Chg</th>
                <th class="py-2.5 px-3 text-right">Mkt Cap</th>
                <th class="py-2.5 px-3">AI Verdict</th>
                <th class="py-2.5 px-3 text-right">Fair Value</th>
                <th class="py-2.5 pl-3 pr-4 text-right">Actions</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-[var(--border-subtle)] text-xs">
              {#each filteredWatchlist as item (item.ticker)}
                <tr class="hover:bg-[var(--bg-hover)]/50 transition-colors group">
                  <td class="py-3 pl-4 pr-3">
                    <button
                      onclick={() => router.goStock(item.ticker)}
                      class="text-left group/btn cursor-pointer"
                    >
                      <div class="flex items-center gap-2">
                        <span class="mono-num font-semibold text-[var(--text-primary)] group-hover/btn:text-[var(--accent-primary)] transition-colors">
                          {item.ticker}
                        </span>
                        <VerdictBadge type="category" value={item.category} />
                      </div>
                      <div class="text-[11px] text-[var(--text-secondary)] truncate max-w-[200px] mt-0.5">
                        {item.company_name}
                      </div>
                      {#if item.shares_owned}
                        <div class="text-[10px] mono-num text-[var(--text-muted)] mt-0.5">
                          {item.shares_owned} sh {item.avg_cost ? `@ ${fmtPrice(item.avg_cost)}` : ''}
                        </div>
                      {/if}
                    </button>
                  </td>
                  <td class="py-3 px-3 text-right mono-num font-medium text-[var(--text-primary)]">
                    {fmtPrice(item.cached_price)}
                  </td>
                  <td class="py-3 px-3 text-right mono-num font-medium {deltaClass(item.cached_change_pct)}">
                    {fmtPercent(item.cached_change_pct, 2, true)}
                  </td>
                  <td class="py-3 px-3 text-right mono-num text-[var(--text-secondary)]">
                    {fmtCompactCurrency(item.cached_market_cap)}
                  </td>
                  <td class="py-3 px-3">
                    {#if item.latest_verdict}
                      <div class="flex flex-col items-start gap-0.5">
                        <VerdictBadge type="verdict" value={item.latest_verdict} />
                        {#if item.latest_conviction}
                          <span class="text-[10px] text-[var(--text-muted)]">
                            {item.latest_conviction} conviction
                          </span>
                        {/if}
                      </div>
                    {:else}
                      <span class="text-[11px] text-[var(--text-muted)]">Not researched</span>
                    {/if}
                  </td>
                  <td class="py-3 px-3 text-right mono-num">
                    {#if item.latest_fair_value}
                      <div class="font-medium text-[var(--text-primary)]">
                        {fmtPrice(item.latest_fair_value)}
                      </div>
                      {#if item.latest_upside_pct !== null}
                        <div class="text-[10px] {deltaClass(item.latest_upside_pct)}">
                          {fmtPercent(item.latest_upside_pct, 1, true)}
                        </div>
                      {/if}
                    {:else}
                      <span class="text-[var(--text-muted)]">—</span>
                    {/if}
                  </td>
                  <td class="py-3 pl-3 pr-4 text-right">
                    <div class="inline-flex items-center justify-end gap-1">
                      <button
                        onclick={() => router.goStock(item.ticker, 'research')}
                        class="px-2 py-1 rounded text-[11px] font-medium bg-[var(--accent-primary-soft)] text-[var(--accent-primary)] hover:bg-[var(--accent-primary)] hover:text-white transition-colors flex items-center gap-1 cursor-pointer"
                        title="Launch / View Deep Research"
                      >
                        <Sparkles class="w-3 h-3" />
                        <span class="hidden sm:inline">Research</span>
                      </button>
                      <button
                        onclick={() => router.goStock(item.ticker, 'overview')}
                        class="p-1.5 rounded text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] cursor-pointer"
                        title="Open Stock Desk"
                      >
                        <ArrowUpRight class="w-3.5 h-3.5" />
                      </button>
                      <button
                        onclick={() => onOpenEdit(item)}
                        class="p-1.5 rounded text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] cursor-pointer"
                        title="Edit Position"
                      >
                        <Pencil class="w-3.5 h-3.5" />
                      </button>
                      <button
                        onclick={() => handleDelete(item)}
                        disabled={removingTicker === item.ticker}
                        class="p-1.5 rounded text-[var(--text-muted)] hover:text-[var(--accent-crimson)] hover:bg-[var(--accent-crimson-soft)] cursor-pointer disabled:opacity-40"
                        title="Remove from Desk"
                      >
                        <Trash2 class="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>

    <!-- Daily News Highlights Feed -->
    <aside class="xl:col-span-4 card overflow-hidden flex flex-col">
      <div class="px-4 py-3 hairline-b flex items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <Newspaper class="w-4 h-4 text-[var(--accent-primary)]" />
          <h2 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
            Daily News Highlights
          </h2>
        </div>
        <div class="flex items-center gap-1">
          {#each [
            { id: 'all', label: 'All' },
            { id: 'high', label: 'Material' },
            { id: 'bullish', label: 'Bull' },
            { id: 'bearish', label: 'Bear' },
          ] as nf}
            <button
              onclick={() => (newsFilter = nf.id as 'all' | 'high' | 'bullish' | 'bearish')}
              class="px-1.5 py-0.5 rounded text-[10px] font-medium transition-colors cursor-pointer {newsFilter ===
              nf.id
                ? 'bg-[var(--accent-primary-soft)] text-[var(--accent-primary)]'
                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'}"
            >
              {nf.label}
            </button>
          {/each}
        </div>
      </div>

      <div class="divide-y divide-[var(--border-subtle)] max-h-[600px] overflow-y-auto">
        {#if loadingNews && newsArticles.length === 0}
          <div class="p-8 text-center text-xs text-[var(--text-muted)]">
            Loading AI news highlights...
          </div>
        {:else if filteredNews.length === 0}
          <div class="p-8 text-center space-y-1.5">
            <p class="text-xs font-medium text-[var(--text-secondary)]">No analyzed news yet</p>
            <p class="text-[11px] text-[var(--text-muted)]">
              Open a tracked company and click "Refresh & Analyze News" to generate AI daily highlights.
            </p>
          </div>
        {:else}
          {#each filteredNews as article (article.id)}
            <div class="p-3.5 hover:bg-[var(--bg-hover)]/40 transition-colors space-y-2">
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-1.5 flex-wrap">
                  <button
                    onclick={() => router.goStock(article.ticker, 'news')}
                    class="mono-num text-[11px] font-semibold px-1.5 py-0.5 rounded bg-[var(--bg-elevated)] border border-[var(--border-subtle)] text-[var(--text-primary)] hover:border-[var(--accent-primary)] cursor-pointer"
                  >
                    {article.ticker}
                  </button>
                  {#if article.sentiment}
                    <VerdictBadge type="sentiment" value={article.sentiment} />
                  {/if}
                  {#if article.materiality && article.materiality.toLowerCase() !== 'low'}
                    <VerdictBadge type="materiality" value={article.materiality} />
                  {/if}
                </div>
                <span class="text-[10px] text-[var(--text-muted)] shrink-0">
                  {fmtRelativeTime(article.published_at || article.created_at)}
                </span>
              </div>

              <a
                href={article.url}
                target="_blank"
                rel="noopener noreferrer"
                class="block text-xs font-medium text-[var(--text-primary)] hover:text-[var(--accent-primary)] leading-snug group"
              >
                {article.title}
                <ExternalLink class="w-3 h-3 inline-block ml-1 opacity-40 group-hover:opacity-100" />
              </a>

              {#if article.ai_highlight}
                <p class="text-[11px] text-[var(--text-secondary)] leading-relaxed bg-[var(--bg-elevated)]/70 border border-[var(--border-subtle)] rounded px-2.5 py-1.5">
                  {article.ai_highlight}
                </p>
              {/if}

              <div class="flex items-center justify-between text-[10px] text-[var(--text-muted)]">
                <span class="truncate">{article.source}</span>
                {#if article.category}
                  <span class="uppercase tracking-wider">{article.category}</span>
                {/if}
              </div>
            </div>
          {/each}
        {/if}
      </div>
    </aside>
  </div>
</div>
