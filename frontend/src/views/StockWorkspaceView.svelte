<script lang="ts">
  import {
    RefreshCw,
    Sparkles,
    BookmarkPlus,
    BookmarkCheck,
    BarChart3,
    TrendingUp,
    Calculator,
    Bot,
    Newspaper,
    Loader2,
    AlertCircle,
    ArrowLeft,
  } from '@lucide/svelte';
  import { api } from '../lib/api';
  import { router, type StockTab } from '../lib/router.svelte';
  import type {
    FinancialsResponse,
    SecFiling,
    StockOverview,
    ValuationResponse,
    WatchlistItem,
  } from '../lib/types';
  import {
    deltaClass,
    fmtCompactCurrency,
    fmtMultiple,
    fmtPercent,
    fmtPrice,
  } from '../lib/format';
  import OverviewTab from '../components/stock/OverviewTab.svelte';
  import RatiosTab from '../components/stock/RatiosTab.svelte';
  import ValuationTab from '../components/stock/ValuationTab.svelte';
  import ResearchTab from '../components/stock/ResearchTab.svelte';
  import NewsTab from '../components/stock/NewsTab.svelte';

  interface Props {
    ticker: string;
    activeTab: StockTab;
    watchlist: WatchlistItem[];
    onOpenAdd: (ticker: string) => void;
    onOpenEdit: (item: WatchlistItem) => void;
    onWatchlistChanged: () => Promise<void>;
  }

  let {
    ticker,
    activeTab,
    watchlist,
    onOpenAdd,
    onOpenEdit,
    onWatchlistChanged,
  }: Props = $props();

  let overview = $state<StockOverview | null>(null);
  let financials = $state<FinancialsResponse | null>(null);
  let valuation = $state<ValuationResponse | null>(null);
  let loading = $state(true);
  let refreshing = $state(false);
  let error = $state<string | null>(null);

  let researchTabRef = $state<{ launchResearch: () => Promise<void> } | null>(null);

  let trackedItem = $derived(
    watchlist.find((w) => w.ticker.toUpperCase() === ticker.toUpperCase()) ?? null
  );

  let filings = $derived<SecFiling[]>(overview?.recent_filings ?? []);

  let sectorText = $derived(overview?.sector || 'US Public Equity');

  let currentPrice = $derived(overview?.quote?.price ?? null);
  let changePct = $derived(overview?.quote?.change_pct ?? null);
  let exchangeLabel = $derived(overview?.quote?.exchange || overview?.exchanges?.[0] || null);

  async function loadAllData(sym: string) {
    loading = true;
    error = null;
    try {
      const [ov, fin, val] = await Promise.all([
        api.getOverview(sym),
        api.getFinancials(sym).catch(() => null),
        api.getValuation(sym).catch(() => null),
      ]);
      if (sym !== ticker) return;
      overview = ov;
      financials = fin;
      valuation = val;
    } catch (err) {
      if (sym !== ticker) return;
      error = err instanceof Error ? err.message : `Failed to load ${sym} data from SEC EDGAR.`;
      overview = null;
      financials = null;
      valuation = null;
    } finally {
      if (sym === ticker) loading = false;
    }
  }

  $effect(() => {
    const sym = ticker;
    if (sym) {
      void loadAllData(sym);
    }
  });

  async function handleRefreshSec() {
    refreshing = true;
    error = null;
    try {
      const res = await api.refreshStock(ticker);
      overview = res.overview;
      financials = res.financials;
      valuation = res.valuation;
      await onWatchlistChanged();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to refresh SEC & market data.';
    } finally {
      refreshing = false;
    }
  }

  function handleRunDeepResearch() {
    router.setStockTab('research');
    setTimeout(() => {
      researchTabRef?.launchResearch();
    }, 80);
  }

  const tabs: { id: StockTab; label: string; icon: typeof BarChart3 }[] = [
    { id: 'overview', label: 'Overview & Financials', icon: BarChart3 },
    { id: 'ratios', label: 'Financial Ratios', icon: TrendingUp },
    { id: 'valuation', label: 'Valuation & DCF', icon: Calculator },
    { id: 'research', label: 'Deep Research (AI)', icon: Bot },
    { id: 'news', label: 'News & SEC Filings', icon: Newspaper },
  ];
</script>

<div class="p-5 lg:p-7 max-w-[1600px] mx-auto space-y-5">
  <!-- Back breadcrumb -->
  <div class="no-print flex items-center gap-2 text-xs text-[var(--text-muted)]">
    <button
      onclick={() => router.goDashboard()}
      class="inline-flex items-center gap-1 hover:text-[var(--text-primary)] cursor-pointer transition-colors"
    >
      <ArrowLeft class="w-3.5 h-3.5" />
      Research Desk
    </button>
    <span>/</span>
    <span class="mono-num font-semibold text-[var(--text-primary)]">{ticker}</span>
  </div>

  <!-- Stock Workspace Header Card -->
  <section class="no-print card overflow-hidden">
    <div class="p-5 space-y-4">
      <div class="flex flex-col xl:flex-row xl:items-start justify-between gap-4">
        <!-- Company Identity -->
        <div class="space-y-1.5 min-w-0">
          <div class="flex items-center gap-2.5 flex-wrap">
            <span
              class="mono-num text-base font-bold px-2.5 py-0.5 rounded-md bg-[var(--accent-primary-soft)] text-[var(--accent-primary)] border border-[var(--accent-primary)]/30"
            >
              {ticker}
            </span>
            <h1 class="text-xl font-bold tracking-tight text-[var(--text-primary)] truncate">
              {overview?.company_name || trackedItem?.company_name || ticker}
            </h1>
            {#if overview?.cik}
              <span class="mono-num text-[11px] px-2 py-0.5 rounded bg-[var(--bg-elevated)] text-[var(--text-muted)] border border-[var(--border-subtle)]">
                CIK {overview.cik}
              </span>
            {/if}
          </div>
          <div class="flex items-center gap-2 text-xs text-[var(--text-secondary)] flex-wrap">
            <span>{sectorText}</span>
            {#if exchangeLabel}
              <span class="text-[var(--border-strong)]">•</span>
              <span class="mono-num">{exchangeLabel}</span>
            {/if}
            {#if overview?.pe_ratio}
              <span class="text-[var(--border-strong)]">•</span>
              <span class="mono-num text-[var(--text-muted)]">P/E {fmtMultiple(overview.pe_ratio, 1)}</span>
            {/if}
            {#if overview?.ev_to_ebitda}
              <span class="text-[var(--border-strong)]">•</span>
              <span class="mono-num text-[var(--text-muted)]">EV/EBITDA {fmtMultiple(overview.ev_to_ebitda, 1)}</span>
            {/if}
          </div>
        </div>

        <!-- Quick Actions (top-right) -->
        <div class="flex flex-wrap items-center gap-2 shrink-0">
          <button
            onclick={handleRefreshSec}
            disabled={refreshing || loading}
            class="btn-secondary text-xs py-1.5 px-3"
          >
            <RefreshCw class="w-3.5 h-3.5 {refreshing ? 'animate-spin' : ''}" />
            <span>{refreshing ? 'Refreshing...' : 'Refresh SEC Data'}</span>
          </button>

          <button
            onclick={() => (trackedItem ? onOpenEdit(trackedItem) : onOpenAdd(ticker))}
            class="btn-secondary text-xs py-1.5 px-3"
          >
            {#if trackedItem}
              <BookmarkCheck class="w-3.5 h-3.5 text-[var(--accent-emerald)]" />
              <span>{trackedItem.category === 'owned' ? 'Owned' : 'Watchlist'}</span>
            {:else}
              <BookmarkPlus class="w-3.5 h-3.5" />
              <span>Add Watchlist</span>
            {/if}
          </button>

          <button
            onclick={handleRunDeepResearch}
            class="btn-primary text-xs py-1.5 px-3"
          >
            <Sparkles class="w-3.5 h-3.5" />
            <span>Run Deep Research Team</span>
          </button>
        </div>
      </div>

      <!-- Market Metrics Strip -->
      <div class="flex flex-wrap items-center gap-6 pt-1">
        <div>
          <div class="text-[10px] uppercase tracking-wider text-[var(--text-muted)]">Price</div>
          <div class="flex items-baseline gap-2">
            <span class="text-2xl font-bold mono-num text-[var(--text-primary)]">
              {fmtPrice(currentPrice)}
            </span>
            {#if changePct !== null}
              <span class="text-xs font-semibold mono-num {deltaClass(changePct)}">
                {fmtPercent(changePct, 2, true)}
              </span>
            {/if}
          </div>
        </div>

        <div class="pl-6 border-l border-[var(--border-subtle)]">
          <div class="text-[10px] uppercase tracking-wider text-[var(--text-muted)]">Market Cap</div>
          <div class="text-base font-semibold mono-num text-[var(--text-primary)]">
            {fmtCompactCurrency(overview?.market_cap)}
          </div>
        </div>

        <div class="pl-6 border-l border-[var(--border-subtle)]">
          <div class="text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
            Enterprise Value
          </div>
          <div class="text-base font-semibold mono-num text-[var(--text-primary)]">
            {fmtCompactCurrency(overview?.enterprise_value)}
          </div>
        </div>

        {#if overview?.quote?.fifty_two_week_low && overview?.quote?.fifty_two_week_high}
          <div class="pl-6 border-l border-[var(--border-subtle)] hidden sm:block">
            <div class="text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
              52-Week Range
            </div>
            <div class="text-sm font-medium mono-num text-[var(--text-secondary)]">
              {fmtPrice(overview.quote.fifty_two_week_low)} – {fmtPrice(overview.quote.fifty_two_week_high)}
            </div>
          </div>
        {/if}
      </div>
    </div>

    <!-- Dedicated Full-Width Navigation Tab Bar -->
    <div class="px-5 py-2.5 hairline-t bg-[var(--bg-elevated)]/40 flex flex-wrap items-center gap-1.5">
      {#each tabs as tab}
        {@const Icon = tab.icon}
        <button
          onclick={() => router.setStockTab(tab.id)}
          class="px-3.5 py-1.5 rounded-md text-xs font-medium whitespace-nowrap flex items-center gap-1.5 transition-colors cursor-pointer {activeTab ===
          tab.id
            ? 'bg-[var(--accent-primary)] text-white shadow-xs'
            : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
        >
          <Icon class="w-3.5 h-3.5" />
          <span>{tab.label}</span>
        </button>
      {/each}
    </div>
  </section>

  <!-- Loading / Error / Tab Content -->
  {#if loading}
    <div class="card p-16 text-center space-y-3">
      <Loader2 class="w-6 h-6 animate-spin text-[var(--accent-primary)] mx-auto" />
      <div class="text-xs font-medium text-[var(--text-primary)]">
        Pulling SEC EDGAR XBRL filings & market data for {ticker}...
      </div>
      <p class="text-[11px] text-[var(--text-muted)]">
        Computing 10-year financial statements, ratios, and DCF valuation scenarios.
      </p>
    </div>
  {:else if error}
    <div class="card p-8 border-[var(--accent-crimson)]/40 bg-[var(--accent-crimson-soft)] text-center space-y-3">
      <AlertCircle class="w-6 h-6 text-[var(--accent-crimson)] mx-auto" />
      <div class="text-sm font-semibold text-[var(--accent-crimson)]">
        Unable to load data for {ticker}
      </div>
      <p class="text-xs text-[var(--text-secondary)] max-w-md mx-auto">{error}</p>
      <button onclick={() => loadAllData(ticker)} class="btn-secondary text-xs">
        Retry Fetch
      </button>
    </div>
  {:else}
    {#if activeTab === 'overview'}
      <OverviewTab {overview} {financials} />
    {:else if activeTab === 'ratios'}
      <RatiosTab {financials} />
    {:else if activeTab === 'valuation'}
      <ValuationTab {ticker} {overview} {valuation} />
    {:else if activeTab === 'research'}
      <ResearchTab
        bind:this={researchTabRef}
        {ticker}
        onReportGenerated={onWatchlistChanged}
      />
    {:else if activeTab === 'news'}
      <NewsTab {ticker} {filings} />
    {/if}
  {/if}
</div>
