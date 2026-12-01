<script lang="ts">
  import {
    Newspaper,
    RefreshCw,
    ExternalLink,
    FileText,
    Sparkles,
    Loader2,
    CheckCircle2,
  } from '@lucide/svelte';
  import { api } from '../../lib/api';
  import type { NewsArticle, NewsDigest, SecFiling } from '../../lib/types';
  import { fmtDate, fmtRelativeTime } from '../../lib/format';
  import VerdictBadge from '../VerdictBadge.svelte';

  interface Props {
    ticker: string;
    filings: SecFiling[];
  }

  let { ticker, filings }: Props = $props();

  let articles = $state<NewsArticle[]>([]);
  let latestDigest = $state<NewsDigest | null>(null);
  let loading = $state(false);
  let refreshing = $state(false);
  let refreshBanner = $state<string | null>(null);
  let error = $state<string | null>(null);

  let sentimentFilter = $state<'all' | 'bullish' | 'neutral' | 'bearish'>('all');
  let materialityFilter = $state<'all' | 'high' | 'medium' | 'low'>('all');
  let filingFilter = $state<string>('ALL');

  async function loadNews() {
    loading = true;
    error = null;
    try {
      const res = await api.getStockNews(ticker);
      articles = res.articles ?? [];
      latestDigest = res.latest_digest ?? null;
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to load news.';
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (ticker) {
      refreshBanner = null;
      loadNews();
    }
  });

  async function handleRefreshNews() {
    refreshing = true;
    error = null;
    refreshBanner = null;
    try {
      const res = await api.refreshStockNews(ticker);
      articles = res.articles ?? [];
      latestDigest = res.latest_digest ?? latestDigest;
      refreshBanner = `Pulled ${res.new_articles_count} new articles; AI analyzed ${res.analyzed_count} highlights.`;
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to refresh and analyze news.';
    } finally {
      refreshing = false;
    }
  }

  let filteredArticles = $derived.by(() => {
    return articles.filter((a) => {
      if (sentimentFilter !== 'all' && (a.sentiment ?? '').toLowerCase() !== sentimentFilter) {
        return false;
      }
      if (
        materialityFilter !== 'all' &&
        (a.materiality ?? '').toLowerCase() !== materialityFilter
      ) {
        return false;
      }
      return true;
    });
  });

  let filteredFilings = $derived.by(() => {
    if (filingFilter === 'ALL') return filings;
    return filings.filter((f) => f.form.toUpperCase().startsWith(filingFilter));
  });
</script>

<div class="space-y-5">
  <!-- Header Action Strip -->
  <div class="card p-4 flex flex-col sm:flex-row sm:items-center justify-between gap-3">
    <div class="flex items-center gap-3">
      <div class="w-9 h-9 rounded-lg bg-[var(--accent-primary-soft)] text-[var(--accent-primary)] flex items-center justify-center shrink-0">
        <Newspaper class="w-5 h-5" />
      </div>
      <div>
        <h2 class="text-sm font-semibold text-[var(--text-primary)]">
          Daily News Intelligence & SEC Filings
        </h2>
        <p class="text-xs text-[var(--text-secondary)]">
          Public RSS headlines, 8-K events, and concise AI-generated materiality & sentiment highlights.
        </p>
      </div>
    </div>

    <button onclick={handleRefreshNews} disabled={refreshing} class="btn-primary shrink-0">
      {#if refreshing}
        <Loader2 class="w-3.5 h-3.5 animate-spin" />
        Pulling & Analyzing...
      {:else}
        <RefreshCw class="w-3.5 h-3.5" />
        Refresh & Analyze News
      {/if}
    </button>
  </div>

  {#if refreshBanner}
    <div class="px-4 py-2.5 rounded-lg text-xs bg-[var(--accent-emerald-soft)] text-[var(--accent-emerald)] border border-[var(--accent-emerald)]/30 flex items-center gap-2">
      <CheckCircle2 class="w-4 h-4 shrink-0" />
      <span>{refreshBanner}</span>
    </div>
  {/if}

  {#if error}
    <div class="px-4 py-2.5 rounded-lg text-xs bg-[var(--accent-crimson-soft)] text-[var(--accent-crimson)] border border-[var(--accent-crimson)]/30">
      {error}
    </div>
  {/if}

  <!-- Daily AI Digest Card -->
  {#if latestDigest}
    <section class="card overflow-hidden border-[var(--accent-primary)]/35">
      <div class="px-5 py-3 hairline-b bg-[var(--accent-primary-soft)]/50 flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <Sparkles class="w-4 h-4 text-[var(--accent-primary)]" />
          <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
            Daily AI News Digest — {fmtDate(latestDigest.digest_date)}
          </h3>
        </div>
        <VerdictBadge type="sentiment" value={latestDigest.sentiment} size="md" />
      </div>

      <div class="p-5 space-y-3">
        <p class="text-sm text-[var(--text-primary)] leading-relaxed">{latestDigest.summary}</p>
        {#if latestDigest.key_takeaways && latestDigest.key_takeaways.length > 0}
          <div class="pt-1">
            <div class="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-2">
              Key Takeaways
            </div>
            <ul class="space-y-1.5 text-xs text-[var(--text-secondary)] list-disc pl-5">
              {#each latestDigest.key_takeaways as point}
                <li>{point}</li>
              {/each}
            </ul>
          </div>
        {/if}
      </div>
    </section>
  {/if}

  <!-- 2-Column Layout: News Articles (left) + SEC Filings (right) -->
  <div class="grid grid-cols-1 xl:grid-cols-12 gap-5 items-start">
    <!-- News Articles List -->
    <section class="xl:col-span-7 card overflow-hidden">
      <div class="px-4 py-3 hairline-b flex flex-wrap items-center justify-between gap-2">
        <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
          News Coverage ({filteredArticles.length})
        </h3>
        <div class="flex flex-wrap items-center gap-2">
          <div class="flex items-center gap-1 bg-[var(--bg-elevated)] p-0.5 rounded border border-[var(--border-subtle)]">
            {#each ['all', 'bullish', 'neutral', 'bearish'] as s}
              <button
                onclick={() => (sentimentFilter = s as typeof sentimentFilter)}
                class="px-2 py-0.5 rounded text-[11px] font-medium capitalize cursor-pointer {sentimentFilter ===
                s
                  ? 'bg-[var(--bg-surface)] text-[var(--text-primary)]'
                  : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'}"
              >
                {s}
              </button>
            {/each}
          </div>

          <select
            bind:value={materialityFilter}
            class="bg-[var(--bg-elevated)] border border-[var(--border-subtle)] rounded px-2 py-1 text-[11px] text-[var(--text-secondary)] outline-none cursor-pointer"
          >
            <option value="all">All Materiality</option>
            <option value="high">High Materiality</option>
            <option value="medium">Medium Materiality</option>
            <option value="low">Low Materiality</option>
          </select>
        </div>
      </div>

      {#if loading && articles.length === 0}
        <div class="p-10 text-center text-xs text-[var(--text-muted)]">Loading articles...</div>
      {:else if filteredArticles.length === 0}
        <div class="p-10 text-center space-y-2">
          <p class="text-xs font-medium text-[var(--text-secondary)]">
            {articles.length === 0
              ? `No news pulled for ${ticker} yet.`
              : 'No articles match the selected filters.'}
          </p>
          {#if articles.length === 0}
            <button onclick={handleRefreshNews} disabled={refreshing} class="btn-secondary text-xs">
              <RefreshCw class="w-3.5 h-3.5" />
              Pull & Analyze News Now
            </button>
          {/if}
        </div>
      {:else}
        <div class="divide-y divide-[var(--border-subtle)]">
          {#each filteredArticles as article (article.id)}
            <div class="p-4 hover:bg-[var(--bg-hover)]/35 transition-colors space-y-2">
              <div class="flex items-start justify-between gap-3">
                <a
                  href={article.url}
                  target="_blank"
                  rel="noopener noreferrer"
                  class="text-sm font-medium text-[var(--text-primary)] hover:text-[var(--accent-primary)] leading-snug group"
                >
                  {article.title}
                  <ExternalLink class="w-3.5 h-3.5 inline-block ml-1 opacity-40 group-hover:opacity-100" />
                </a>
                <span class="text-[11px] text-[var(--text-muted)] whitespace-nowrap shrink-0">
                  {fmtRelativeTime(article.published_at || article.created_at)}
                </span>
              </div>

              {#if article.ai_highlight}
                <div class="text-xs text-[var(--text-secondary)] leading-relaxed bg-[var(--bg-elevated)]/70 border border-[var(--border-subtle)] rounded-md px-3 py-2">
                  <span class="text-[10px] font-semibold uppercase tracking-wider text-[var(--accent-primary)] mr-1.5">
                    AI Highlight
                  </span>
                  {article.ai_highlight}
                </div>
              {:else if article.raw_snippet}
                <p class="text-xs text-[var(--text-muted)] line-clamp-2">{article.raw_snippet}</p>
              {/if}

              <div class="flex items-center justify-between gap-2 flex-wrap pt-0.5">
                <div class="flex items-center gap-1.5 flex-wrap">
                  {#if article.sentiment}
                    <VerdictBadge type="sentiment" value={article.sentiment} />
                  {/if}
                  {#if article.materiality}
                    <VerdictBadge type="materiality" value={article.materiality} />
                  {/if}
                  {#if article.category}
                    <span class="text-[10px] px-2 py-0.5 rounded bg-[var(--bg-elevated)] text-[var(--text-secondary)] border border-[var(--border-subtle)] uppercase tracking-wider">
                      {article.category}
                    </span>
                  {/if}
                </div>
                <span class="text-[11px] text-[var(--text-muted)]">{article.source}</span>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>

    <!-- SEC EDGAR Filings Table -->
    <section class="xl:col-span-5 card overflow-hidden">
      <div class="px-4 py-3 hairline-b flex items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <FileText class="w-4 h-4 text-[var(--accent-primary)]" />
          <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
            SEC EDGAR Filings ({filteredFilings.length})
          </h3>
        </div>
        <div class="flex items-center gap-1">
          {#each ['ALL', '10-K', '10-Q', '8-K', 'DEF'] as f}
            <button
              onclick={() => (filingFilter = f)}
              class="px-1.5 py-0.5 rounded text-[10px] font-medium cursor-pointer {filingFilter === f
                ? 'bg-[var(--accent-primary-soft)] text-[var(--accent-primary)]'
                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'}"
            >
              {f === 'DEF' ? 'DEF 14A' : f}
            </button>
          {/each}
        </div>
      </div>

      {#if filteredFilings.length === 0}
        <div class="p-8 text-center text-xs text-[var(--text-muted)]">
          No SEC filings available for this filter.
        </div>
      {:else}
        <div class="overflow-x-auto max-h-[640px] overflow-y-auto">
          <table class="w-full text-left border-collapse text-xs">
            <thead class="sticky top-0 bg-[var(--bg-elevated)] hairline-b text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
              <tr>
                <th class="py-2 pl-4 pr-2">Form</th>
                <th class="py-2 px-2">Filed</th>
                <th class="py-2 px-2">Description</th>
                <th class="py-2 pl-2 pr-4 text-right">SEC.gov</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-[var(--border-subtle)]">
              {#each filteredFilings.slice(0, 40) as filing (filing.accession_number + filing.form)}
                <tr class="hover:bg-[var(--bg-hover)]/40 transition-colors">
                  <td class="py-2.5 pl-4 pr-2">
                    <span
                      class="mono-num text-[11px] font-semibold px-1.5 py-0.5 rounded border {filing.form.startsWith('10-K')
                        ? 'bg-[var(--accent-primary-soft)] text-[var(--accent-primary)] border-[var(--accent-primary)]/30'
                        : filing.form.startsWith('10-Q')
                          ? 'bg-[var(--accent-emerald-soft)] text-[var(--accent-emerald)] border-[var(--accent-emerald)]/30'
                          : 'bg-[var(--bg-elevated)] text-[var(--text-secondary)] border-[var(--border-subtle)]'}"
                    >
                      {filing.form}
                    </span>
                  </td>
                  <td class="py-2.5 px-2 mono-num text-[11px] text-[var(--text-secondary)] whitespace-nowrap">
                    {filing.filing_date}
                  </td>
                  <td class="py-2.5 px-2 text-[11px] text-[var(--text-secondary)] max-w-[180px] truncate">
                    {filing.primary_doc_description || filing.primary_document || filing.accession_number}
                  </td>
                  <td class="py-2.5 pl-2 pr-4 text-right">
                    <a
                      href={filing.document_url || filing.filing_index_url}
                      target="_blank"
                      rel="noopener noreferrer"
                      class="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--accent-primary)] hover:underline"
                    >
                      Open
                      <ExternalLink class="w-3 h-3" />
                    </a>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>
  </div>
</div>
