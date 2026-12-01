<script lang="ts">
  import {
    Sparkles,
    Play,
    Download,
    Printer,
    CheckCircle2,
    Loader2,
    AlertCircle,
    Clock,
    FileText,
    Bot,
    ChevronDown,
    SlidersHorizontal,
  } from '@lucide/svelte';
  import { onDestroy } from 'svelte';
  import { api } from '../../lib/api';
  import { router } from '../../lib/router.svelte';
  import type {
    ResearchJob,
    ResearchReport,
    ResearchReportSummary,
  } from '../../lib/types';
  import { deltaClass, fmtDate, fmtPercent, fmtPrice } from '../../lib/format';
  import VerdictBadge from '../VerdictBadge.svelte';
  import MarkdownReport from '../MarkdownReport.svelte';

  interface Props {
    ticker: string;
    onReportGenerated?: () => void;
  }

  let { ticker, onReportGenerated }: Props = $props();

  let reports = $state<ResearchReportSummary[]>([]);
  let selectedReportId = $state<string | null>(null);
  let activeReport = $state<ResearchReport | null>(null);
  let loadingReports = $state(false);
  let loadingReportDetail = $state(false);

  let activeJob = $state<ResearchJob | null>(null);
  let launching = $state(false);
  let jobError = $state<string | null>(null);

  let activeSectionTab = $state<string>('full');

  let eventSource: EventSource | null = null;
  let pollInterval: ReturnType<typeof setInterval> | null = null;

  function cleanupStreams() {
    if (eventSource) {
      eventSource.close();
      eventSource = null;
    }
    if (pollInterval) {
      clearInterval(pollInterval);
      pollInterval = null;
    }
  }

  onDestroy(() => {
    cleanupStreams();
  });

  async function loadReports(selectNewest = true) {
    loadingReports = true;
    try {
      const list = await api.getReports(ticker);
      reports = list ?? [];
      if (selectNewest && reports.length > 0) {
        await loadReportById(reports[0].id);
      } else if (reports.length === 0) {
        selectedReportId = null;
        activeReport = null;
      }
    } catch {
      reports = [];
    } finally {
      loadingReports = false;
    }
  }

  async function loadReportById(id: string) {
    selectedReportId = id;
    loadingReportDetail = true;
    activeSectionTab = 'full';
    try {
      activeReport = await api.getReport(id);
    } catch {
      activeReport = null;
    } finally {
      loadingReportDetail = false;
    }
  }

  $effect(() => {
    // Re-load whenever ticker changes
    const t = ticker;
    if (!t) return;
    cleanupStreams();
    activeJob = null;
    jobError = null;
    loadReports(true);
  });

  async function handleJobUpdate(job: ResearchJob) {
    activeJob = job;
    if (job.status === 'completed') {
      cleanupStreams();
      await loadReports(false);
      if (job.report_id) {
        await loadReportById(job.report_id);
      } else if (reports.length > 0) {
        await loadReportById(reports[0].id);
      }
      onReportGenerated?.();
    } else if (job.status === 'failed') {
      cleanupStreams();
      jobError = job.error || 'Research pipeline failed.';
    }
  }

  function startPolling(t: string, jobId: string) {
    if (pollInterval) clearInterval(pollInterval);
    pollInterval = setInterval(async () => {
      try {
        const job = await api.getResearchJob(t, jobId);
        await handleJobUpdate(job);
      } catch {
        // retry on next tick
      }
    }, 2500);
  }

  export async function launchResearch() {
    if (launching || (activeJob && (activeJob.status === 'queued' || activeJob.status === 'running'))) {
      return;
    }
    cleanupStreams();
    launching = true;
    jobError = null;
    try {
      const job = await api.startResearch(ticker);
      activeJob = job;

      // Connect SSE with automatic polling fallback
      try {
        eventSource = api.streamResearchJob(
          ticker,
          job.id,
          (updated) => {
            void handleJobUpdate(updated);
          },
          () => {
            // If SSE closes or errors before terminal state, fall back to polling
            if (eventSource) {
              eventSource.close();
              eventSource = null;
            }
            if (activeJob && (activeJob.status === 'queued' || activeJob.status === 'running')) {
              startPolling(ticker, job.id);
            }
          }
        );
      } catch {
        startPolling(ticker, job.id);
      }
    } catch (err) {
      jobError = err instanceof Error ? err.message : 'Failed to start research job.';
    } finally {
      launching = false;
    }
  }

  function downloadMarkdown() {
    if (!activeReport) return;
    const content = activeReport.markdown_report || activeReport.executive_summary || '';
    const blob = new Blob([content], { type: 'text/markdown;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    const datePart = (activeReport.created_at || '').slice(0, 10) || 'report';
    a.download = `Bellwether_${activeReport.ticker}_Research_${datePart}.md`;
    a.click();
    URL.revokeObjectURL(url);
  }

  function printPdf() {
    window.print();
  }

  let isRunning = $derived(
    launching || activeJob?.status === 'queued' || activeJob?.status === 'running'
  );
</script>

<div class="space-y-5">
  <!-- Action & History Bar -->
  <div class="no-print card p-4 flex flex-col md:flex-row md:items-center justify-between gap-3">
    <div class="flex items-center gap-3">
      <div class="w-9 h-9 rounded-lg bg-[var(--accent-primary-soft)] text-[var(--accent-primary)] flex items-center justify-center shrink-0">
        <Bot class="w-5 h-5" />
      </div>
      <div>
        <div class="flex items-center gap-2.5 flex-wrap">
          <h2 class="text-sm font-semibold text-[var(--text-primary)]">
            Multi-Agent Equity Research Team
          </h2>
          <button
            onclick={() => router.goSettings()}
            class="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--accent-primary)] hover:underline cursor-pointer"
          >
            <SlidersHorizontal class="w-3 h-3" />
            Configure agent models
          </button>
        </div>
        <p class="text-xs text-[var(--text-secondary)]">
          6 coordinated AI specialists analyze SEC 10-K/10-Q filings, financials, DCF valuation, risks,
          and catalysts.
        </p>
      </div>
    </div>

    <div class="flex flex-wrap items-center gap-2">
      {#if reports.length > 0}
        <div class="relative">
          <select
            value={selectedReportId ?? ''}
            onchange={(e) => loadReportById((e.target as HTMLSelectElement).value)}
            class="input-field py-1.5 pr-8 text-xs w-auto min-w-[190px] appearance-none cursor-pointer"
          >
            {#each reports as r (r.id)}
              <option value={r.id}>
                {fmtDate(r.created_at)} — {r.verdict}
              </option>
            {/each}
          </select>
          <ChevronDown class="w-3.5 h-3.5 text-[var(--text-muted)] absolute right-2.5 top-1/2 -translate-y-1/2 pointer-events-none" />
        </div>
      {/if}

      <button onclick={launchResearch} disabled={isRunning} class="btn-primary">
        {#if isRunning}
          <Loader2 class="w-4 h-4 animate-spin" />
          Researching...
        {:else}
          <Play class="w-3.5 h-3.5 fill-current" />
          Launch Research Team
        {/if}
      </button>
    </div>
  </div>

  {#if jobError}
    <div
      class="no-print card p-4 border-[var(--accent-crimson)]/40 bg-[var(--accent-crimson-soft)] text-xs text-[var(--accent-crimson)] flex items-start gap-2.5"
    >
      <AlertCircle class="w-4 h-4 shrink-0 mt-0.5" />
      <div>
        <div class="font-semibold">Research Pipeline Error</div>
        <p class="mt-0.5">{jobError}</p>
      </div>
    </div>
  {/if}

  <!-- Live Multi-Agent Pipeline Tracker -->
  {#if activeJob}
    <section class="no-print card overflow-hidden border-[var(--accent-primary)]/40">
      <div class="px-5 py-3.5 hairline-b flex items-center justify-between gap-3 bg-[var(--bg-elevated)]/60">
        <div class="flex items-center gap-2.5">
          {#if activeJob.status === 'completed'}
            <CheckCircle2 class="w-4 h-4 text-[var(--accent-emerald)]" />
          {:else if activeJob.status === 'failed'}
            <AlertCircle class="w-4 h-4 text-[var(--accent-crimson)]" />
          {:else}
            <Loader2 class="w-4 h-4 animate-spin text-[var(--accent-primary)]" />
          {/if}
          <span class="text-xs font-semibold text-[var(--text-primary)]">
            {activeJob.status === 'completed'
              ? 'Research Team Completed Report'
              : activeJob.status === 'failed'
                ? 'Research Pipeline Halted'
                : `Running Stage: ${activeJob.current_stage || 'Initializing...'}`}
          </span>
        </div>
        <span class="mono-num text-xs font-semibold text-[var(--accent-primary)]">
          {Math.round(activeJob.progress_pct ?? 0)}%
        </span>
      </div>

      <!-- Progress Bar -->
      <div class="h-1 bg-[var(--bg-elevated)] w-full">
        <div
          class="h-full transition-all duration-500 {activeJob.status === 'failed'
            ? 'bg-[var(--accent-crimson)]'
            : activeJob.status === 'completed'
              ? 'bg-[var(--accent-emerald)]'
              : 'bg-[var(--accent-primary)]'}"
          style="width: {Math.max(4, Math.min(100, activeJob.progress_pct ?? 0))}%;"
        ></div>
      </div>

      <!-- Specialist Stages Grid -->
      {#if activeJob.stages && activeJob.stages.length > 0}
        <div class="p-4 grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
          {#each activeJob.stages as stage, i (stage.id || stage.name)}
            <div
              class="rounded-md p-3 border text-xs transition-colors {stage.status === 'running'
                ? 'bg-[var(--accent-primary-soft)] border-[var(--accent-primary)]/40'
                : stage.status === 'completed'
                  ? 'bg-[var(--bg-elevated)]/60 border-[var(--accent-emerald)]/30'
                  : stage.status === 'failed'
                    ? 'bg-[var(--accent-crimson-soft)] border-[var(--accent-crimson)]/40'
                    : 'bg-[var(--bg-surface)] border-[var(--border-subtle)] opacity-70'}"
            >
              <div class="flex items-center justify-between gap-2">
                <span class="font-semibold text-[var(--text-primary)] flex items-center gap-1.5">
                  <span class="mono-num text-[10px] text-[var(--text-muted)]">0{i + 1}</span>
                  {stage.name}
                </span>
                {#if stage.status === 'completed'}
                  <CheckCircle2 class="w-3.5 h-3.5 text-[var(--accent-emerald)] shrink-0" />
                {:else if stage.status === 'running'}
                  <Loader2 class="w-3.5 h-3.5 animate-spin text-[var(--accent-primary)] shrink-0" />
                {:else if stage.status === 'failed'}
                  <AlertCircle class="w-3.5 h-3.5 text-[var(--accent-crimson)] shrink-0" />
                {:else}
                  <Clock class="w-3.5 h-3.5 text-[var(--text-muted)] shrink-0" />
                {/if}
              </div>
              <div class="flex items-center justify-between gap-2 mt-0.5">
                <span class="text-[11px] text-[var(--text-muted)] truncate">{stage.agent_role}</span>
                {#if stage.model_used}
                  <span
                    class="mono-num text-[10px] px-1.5 py-0.5 rounded bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-[var(--text-secondary)] truncate max-w-[140px]"
                    title={`Model: ${stage.model_used}`}
                  >
                    {stage.model_used}
                  </span>
                {/if}
              </div>
              {#if stage.summary}
                <p class="text-[11px] text-[var(--text-secondary)] mt-1.5 line-clamp-2">
                  {stage.summary}
                </p>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </section>
  {/if}

  <!-- Standardized Report Viewer -->
  {#if loadingReports || loadingReportDetail}
    <div class="card p-12 text-center text-xs text-[var(--text-muted)]">
      Loading research report...
    </div>
  {:else if !activeReport}
    <div class="card p-14 text-center space-y-3">
      <div class="w-11 h-11 rounded-full bg-[var(--bg-elevated)] border border-[var(--border-subtle)] mx-auto flex items-center justify-center text-[var(--accent-primary)]">
        <Sparkles class="w-5 h-5" />
      </div>
      <div>
        <h3 class="text-sm font-semibold text-[var(--text-primary)]">
          No Deep Research Report for {ticker} yet
        </h3>
        <p class="text-xs text-[var(--text-secondary)] mt-1 max-w-md mx-auto">
          Launch the AI Research Team to synthesize SEC 10-K/10-Q filings, multi-year fundamentals,
          DCF valuation sensitivity, risk factors, and recent news catalysts into an institutional report.
        </p>
      </div>
      <div class="pt-1">
        <button onclick={launchResearch} disabled={isRunning} class="btn-primary">
          <Sparkles class="w-4 h-4" />
          Generate {ticker} Research Report
        </button>
      </div>
    </div>
  {:else}
    <article class="space-y-5 print-full">
      <!-- Executive Summary Hero Card -->
      <div class="card overflow-hidden">
        <div class="p-5 lg:p-6 hairline-b bg-gradient-to-r from-[var(--bg-elevated)]/80 to-transparent">
          <div class="flex flex-col lg:flex-row lg:items-start justify-between gap-4">
            <div class="space-y-2">
              <div class="flex items-center gap-2 flex-wrap">
                <span class="text-[10px] font-semibold uppercase tracking-[0.14em] text-[var(--accent-primary)]">
                  BELLWETHER EQUITY RESEARCH
                </span>
                <span class="text-[var(--border-strong)]">•</span>
                <span class="text-xs text-[var(--text-muted)]">{fmtDate(activeReport.created_at)}</span>
                <span class="text-[var(--border-strong)]">•</span>
                <span class="text-[11px] mono-num text-[var(--text-muted)]">
                  Model: {activeReport.model_used}
                </span>
              </div>

              <h2 class="text-xl font-bold tracking-tight text-[var(--text-primary)]">
                {activeReport.company_name} ({activeReport.ticker})
              </h2>

              <div class="flex items-center gap-2 flex-wrap pt-0.5">
                <VerdictBadge type="verdict" value={activeReport.verdict} size="md" />
                {#if activeReport.conviction}
                  <VerdictBadge
                    type="conviction"
                    value={`${activeReport.conviction} Conviction`}
                    size="md"
                  />
                {/if}
              </div>
            </div>

            <!-- Valuation Metrics Box + Export Controls -->
            <div class="flex flex-col sm:flex-row items-stretch sm:items-center gap-3">
              <div class="grid grid-cols-3 gap-3 bg-[var(--bg-surface)] border border-[var(--border-subtle)] rounded-lg px-4 py-2.5">
                <div>
                  <div class="text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
                    Fair Value
                  </div>
                  <div class="text-base font-bold mono-num text-[var(--text-primary)]">
                    {fmtPrice(activeReport.fair_value_estimate)}
                  </div>
                </div>
                <div class="pl-3 border-l border-[var(--border-subtle)]">
                  <div class="text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
                    Price @ Report
                  </div>
                  <div class="text-base font-semibold mono-num text-[var(--text-secondary)]">
                    {fmtPrice(activeReport.current_price_at_report)}
                  </div>
                </div>
                <div class="pl-3 border-l border-[var(--border-subtle)]">
                  <div class="text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
                    Implied Upside
                  </div>
                  <div class="text-base font-bold mono-num {deltaClass(activeReport.upside_pct)}">
                    {fmtPercent(activeReport.upside_pct, 1, true)}
                  </div>
                </div>
              </div>

              <div class="no-print flex items-center gap-1.5">
                <button
                  onclick={downloadMarkdown}
                  class="btn-secondary px-3 py-2 text-xs"
                  title="Download Markdown Report"
                >
                  <Download class="w-3.5 h-3.5" />
                  <span>MD</span>
                </button>
                <button
                  onclick={printPdf}
                  class="btn-secondary px-3 py-2 text-xs"
                  title="Print / Export PDF"
                >
                  <Printer class="w-3.5 h-3.5" />
                  <span>PDF</span>
                </button>
              </div>
            </div>
          </div>
        </div>

        <!-- Executive Summary Body -->
        {#if activeReport.executive_summary}
          <div class="p-5 lg:p-6">
            <div class="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)] mb-2">
              Executive Summary
            </div>
            <MarkdownReport markdown={activeReport.executive_summary} />
          </div>
        {/if}
      </div>

      <!-- Structured Section Tabs -->
      <div class="card overflow-hidden">
        <div class="no-print px-4 py-2.5 hairline-b flex flex-wrap items-center gap-1.5 bg-[var(--bg-elevated)]/40">
          <button
            onclick={() => (activeSectionTab = 'full')}
            class="px-2.5 py-1.5 rounded-md text-xs font-medium whitespace-nowrap transition-colors cursor-pointer flex items-center gap-1.5 {activeSectionTab ===
            'full'
              ? 'bg-[var(--accent-primary)] text-white'
              : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
          >
            <FileText class="w-3.5 h-3.5" />
            Full Report
          </button>

          {#each activeReport.sections ?? [] as sec (sec.id || sec.title)}
            <button
              onclick={() => (activeSectionTab = sec.id || sec.title)}
              class="px-2.5 py-1.5 rounded-md text-xs font-medium whitespace-nowrap transition-colors cursor-pointer {activeSectionTab ===
              (sec.id || sec.title)
                ? 'bg-[var(--accent-primary)] text-white'
                : 'text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]'}"
            >
              {sec.title}
            </button>
          {/each}
        </div>

        <div class="p-5 lg:p-7">
          {#if activeSectionTab === 'full'}
            {#if activeReport.markdown_report}
              <MarkdownReport markdown={activeReport.markdown_report} />
            {:else}
              <div class="space-y-8">
                {#each activeReport.sections ?? [] as sec (sec.id || sec.title)}
                  <section class="pb-6 hairline-b last:border-b-0">
                    <div class="flex items-center justify-between gap-2 mb-3 flex-wrap">
                      <h3 class="text-base font-semibold text-[var(--text-primary)]">{sec.title}</h3>
                      <div class="flex items-center gap-2">
                        <span class="text-[11px] text-[var(--text-muted)]">{sec.agent_name}</span>
                        {#if sec.model_used}
                          <span class="mono-num text-[10px] px-2 py-0.5 rounded bg-[var(--bg-elevated)] border border-[var(--border-subtle)] text-[var(--text-secondary)]">
                            {sec.model_used}
                          </span>
                        {/if}
                      </div>
                    </div>
                    <MarkdownReport markdown={sec.content_markdown} />
                  </section>
                {/each}
              </div>
            {/if}
          {:else}
            {@const currentSec = (activeReport.sections ?? []).find(
              (s) => (s.id || s.title) === activeSectionTab
            )}
            {#if currentSec}
              <div class="space-y-4">
                <div class="flex items-center justify-between gap-2 pb-3 hairline-b flex-wrap">
                  <div>
                    <h3 class="text-base font-semibold text-[var(--text-primary)]">
                      {currentSec.title}
                    </h3>
                    <div class="text-xs text-[var(--text-muted)] mt-0.5">
                      Authored by {currentSec.agent_name}
                    </div>
                  </div>
                  {#if currentSec.model_used}
                    <span class="mono-num text-[11px] px-2.5 py-1 rounded-md bg-[var(--bg-elevated)] border border-[var(--border-subtle)] text-[var(--text-secondary)]">
                      Model: <span class="text-[var(--text-primary)] font-medium">{currentSec.model_used}</span>
                    </span>
                  {/if}
                </div>

                {#if currentSec.key_points && currentSec.key_points.length > 0}
                  <div class="card-elevated p-4 space-y-2">
                    <div class="text-[11px] font-semibold uppercase tracking-wider text-[var(--accent-primary)]">
                      Key Analytical Takeaways
                    </div>
                    <ul class="space-y-1.5 text-xs text-[var(--text-secondary)] list-disc pl-4">
                      {#each currentSec.key_points as kp}
                        <li>{kp}</li>
                      {/each}
                    </ul>
                  </div>
                {/if}

                <MarkdownReport markdown={currentSec.content_markdown} />
              </div>
            {/if}
          {/if}
        </div>
      </div>
    </article>
  {/if}
</div>
