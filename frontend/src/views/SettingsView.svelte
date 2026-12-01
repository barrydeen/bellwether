<script lang="ts">
  import {
    Cpu,
    CheckCircle2,
    XCircle,
    Loader2,
    Save,
    Eye,
    EyeOff,
    RefreshCw,
    ShieldCheck,
    Clock,
    GitBranch,
    RotateCcw,
    Sparkles,
    Newspaper,
    ListFilter,
  } from '@lucide/svelte';
  import { api } from '../lib/api';
  import type { AgentModelConfig, Settings, TestLlmResponse } from '../lib/types';

  interface Props {
    onSettingsSaved: (s: Settings) => void;
  }

  let { onSettingsSaved }: Props = $props();

  type AgentTaskKey = keyof AgentModelConfig;

  interface AgentTaskMeta {
    key: AgentTaskKey;
    group: 'research' | 'news';
    name: string;
    description: string;
    tier: string;
    tierClass: string;
  }

  const AGENT_TASKS: AgentTaskMeta[] = [
    {
      key: 'business_moat',
      group: 'research',
      name: 'Business & Moat Analyst',
      description: '10-K/10-Q business model, competitive moat & secular growth drivers',
      tier: 'Complex Analysis',
      tierClass: 'bg-blue-500/12 text-[var(--accent-primary)] border-[var(--accent-primary)]/30',
    },
    {
      key: 'financial_valuation',
      group: 'research',
      name: 'Financial & Valuation Analyst',
      description: 'Multi-year statements, ratios trends, DCF sensitivity & multiples synthesis',
      tier: 'Quantitative Analysis',
      tierClass: 'bg-blue-500/12 text-[var(--accent-primary)] border-[var(--accent-primary)]/30',
    },
    {
      key: 'risk_bear',
      group: 'research',
      name: 'Risk & Bear Case Analyst',
      description: 'Adversarial red-teaming of 10-K Risk Factors, leverage & competitive threats',
      tier: 'Adversarial Reasoning',
      tierClass: 'bg-[var(--accent-amber-soft)] text-[var(--accent-amber)] border-[var(--accent-amber)]/30',
    },
    {
      key: 'news_catalyst',
      group: 'research',
      name: 'News & Catalyst Analyst',
      description: 'Recent developments, SEC 8-K events & near-term investment catalysts',
      tier: 'Event Synthesis',
      tierClass: 'bg-[var(--bg-elevated)] text-[var(--text-secondary)] border-[var(--border-subtle)]',
    },
    {
      key: 'chief_editor',
      group: 'research',
      name: 'Chief Research Officer',
      description: 'Executive summary, final investment verdict, conviction & fair value target',
      tier: 'Flagship Synthesis',
      tierClass: 'bg-[var(--accent-violet-soft)] text-[var(--accent-violet)] border-[var(--accent-violet)]/35',
    },
    {
      key: 'news_summarizer',
      group: 'news',
      name: 'Daily News & Digest Summarizer',
      description: 'High-volume headline highlights, sentiment/materiality tagging & daily digest',
      tier: 'Fast Summarization',
      tierClass: 'bg-[var(--accent-emerald-soft)] text-[var(--accent-emerald)] border-[var(--accent-emerald)]/30',
    },
  ];

  const EMPTY_AGENT_MODELS: AgentModelConfig = {
    business_moat: '',
    financial_valuation: '',
    risk_bear: '',
    news_catalyst: '',
    chief_editor: '',
    news_summarizer: '',
  };

  let loading = $state(true);
  let saving = $state(false);
  let testing = $state(false);
  let discovering = $state(false);
  let showKey = $state(false);

  let llmBaseUrl = $state('');
  let llmApiKey = $state('');
  let llmModel = $state('');
  let secUserAgent = $state('');
  let newsRefreshHours = $state(24);
  let agentModels = $state<AgentModelConfig>({ ...EMPTY_AGENT_MODELS });
  let customMode = $state<Record<AgentTaskKey, boolean>>({
    business_moat: false,
    financial_valuation: false,
    risk_bear: false,
    news_catalyst: false,
    chief_editor: false,
    news_summarizer: false,
  });

  let discoveredModels = $state<string[]>([]);
  let discoveryMeta = $state<{ ok: boolean; latency_ms: number; error: string | null } | null>(null);
  let testResult = $state<TestLlmResponse | null>(null);
  let saveMessage = $state<{ ok: boolean; text: string } | null>(null);

  const presets = [
    { label: 'Local vLLM / llama.cpp', url: 'http://127.0.0.1:8000/v1' },
    { label: 'Ollama (Local)', url: 'http://127.0.0.1:11434/v1' },
    { label: 'OpenAI', url: 'https://api.openai.com/v1' },
    { label: 'OpenRouter', url: 'https://openrouter.ai/api/v1' },
  ];

  let researchTasks = $derived(AGENT_TASKS.filter((t) => t.group === 'research'));
  let newsTasks = $derived(AGENT_TASKS.filter((t) => t.group === 'news'));
  let defaultModelDisplay = $derived(
    llmModel.trim() && llmModel.trim() !== 'auto'
      ? llmModel.trim()
      : discoveredModels[0] || 'auto'
  );
  let activeOverridesCount = $derived(
    Object.values(agentModels).filter((v) => v && v.trim().length > 0).length
  );

  async function refreshDiscoveredModels(silent = false) {
    if (!llmBaseUrl.trim()) {
      discoveredModels = [];
      discoveryMeta = null;
      return;
    }
    discovering = true;
    try {
      const res = await api.discoverModels({
        llm_base_url: llmBaseUrl.trim(),
        llm_api_key: llmApiKey.trim() || undefined,
      });
      if (res.ok && res.models) {
        discoveredModels = res.models;
        discoveryMeta = { ok: true, latency_ms: res.latency_ms, error: null };
      } else if (!silent) {
        discoveryMeta = {
          ok: false,
          latency_ms: res.latency_ms,
          error: res.error || 'Could not list models from endpoint.',
        };
      }
    } catch (err) {
      if (!silent) {
        discoveryMeta = {
          ok: false,
          latency_ms: 0,
          error: err instanceof Error ? err.message : 'Model discovery failed.',
        };
      }
    } finally {
      discovering = false;
    }
  }

  async function loadSettings() {
    loading = true;
    try {
      const s = await api.getSettings();
      llmBaseUrl = s.llm_base_url || '';
      llmApiKey = s.llm_api_key || '';
      llmModel = s.llm_model || '';
      secUserAgent = s.sec_user_agent || '';
      newsRefreshHours = s.news_refresh_hours || 24;
      agentModels = {
        ...EMPTY_AGENT_MODELS,
        ...(s.agent_models ?? {}),
      };
      if (llmBaseUrl.trim()) {
        void refreshDiscoveredModels(true);
      }
    } catch (err) {
      saveMessage = {
        ok: false,
        text: err instanceof Error ? err.message : 'Failed to load settings.',
      };
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void loadSettings();
  });

  async function handleTestLlm() {
    testing = true;
    testResult = null;
    try {
      const res = await api.testLlm({
        llm_base_url: llmBaseUrl.trim() || undefined,
        llm_api_key: llmApiKey.trim() || undefined,
        llm_model: llmModel.trim() || undefined,
      });
      testResult = res;
      if (res.models && res.models.length > 0) {
        discoveredModels = res.models;
        discoveryMeta = { ok: true, latency_ms: res.latency_ms, error: null };
        if (!llmModel.trim() || llmModel.trim() === 'auto') {
          llmModel = res.active_model || res.models[0];
        }
      }
    } catch (err) {
      testResult = {
        ok: false,
        latency_ms: 0,
        models: [],
        active_model: null,
        sample_response: null,
        error: err instanceof Error ? err.message : 'Connection test failed.',
      };
    } finally {
      testing = false;
    }
  }

  function handleAgentSelectChange(key: AgentTaskKey, value: string) {
    if (value === '__custom__') {
      customMode[key] = true;
      return;
    }
    customMode[key] = false;
    agentModels[key] = value;
  }

  function resetAllAgentModels() {
    agentModels = { ...EMPTY_AGENT_MODELS };
    customMode = {
      business_moat: false,
      financial_valuation: false,
      risk_bear: false,
      news_catalyst: false,
      chief_editor: false,
      news_summarizer: false,
    };
  }

  function optionsForTask(key: AgentTaskKey): string[] {
    const current = (agentModels[key] || '').trim();
    if (current && !discoveredModels.includes(current)) {
      return [current, ...discoveredModels];
    }
    return discoveredModels;
  }

  async function handleSave(e: Event) {
    e.preventDefault();
    saving = true;
    saveMessage = null;
    try {
      const cleanedAgentModels: AgentModelConfig = {
        business_moat: agentModels.business_moat.trim(),
        financial_valuation: agentModels.financial_valuation.trim(),
        risk_bear: agentModels.risk_bear.trim(),
        news_catalyst: agentModels.news_catalyst.trim(),
        chief_editor: agentModels.chief_editor.trim(),
        news_summarizer: agentModels.news_summarizer.trim(),
      };
      const updated = await api.updateSettings({
        llm_base_url: llmBaseUrl.trim(),
        llm_api_key: llmApiKey.trim(),
        llm_model: llmModel.trim(),
        sec_user_agent: secUserAgent.trim(),
        news_refresh_hours: Number(newsRefreshHours) || 24,
        agent_models: cleanedAgentModels,
      });
      agentModels = {
        ...EMPTY_AGENT_MODELS,
        ...(updated.agent_models ?? cleanedAgentModels),
      };
      onSettingsSaved(updated);
      saveMessage = { ok: true, text: 'Configuration and agent model routing saved.' };
    } catch (err) {
      saveMessage = {
        ok: false,
        text: err instanceof Error ? err.message : 'Failed to save settings.',
      };
    } finally {
      saving = false;
    }
  }
</script>

<div class="p-5 lg:p-7 max-w-4xl mx-auto space-y-6">
  <div>
    <h1 class="text-xl font-semibold tracking-tight text-[var(--text-primary)]">
      Settings & AI Engine
    </h1>
    <p class="text-xs text-[var(--text-secondary)] mt-0.5">
      Connect Bellwether to any OpenAI-compatible inference endpoint (vLLM, Ollama, llama.cpp, OpenAI,
      OpenRouter), route models per research agent, and configure SEC EDGAR compliance headers.
    </p>
  </div>

  {#if loading}
    <div class="card p-10 text-center text-xs text-[var(--text-muted)]">
      Loading configuration...
    </div>
  {:else}
    <form onsubmit={handleSave} class="space-y-5">
      <!-- LLM Endpoint Card -->
      <section class="card overflow-hidden">
        <div class="px-5 py-3.5 hairline-b flex flex-wrap items-center justify-between gap-3">
          <div class="flex items-center gap-2">
            <Cpu class="w-4 h-4 text-[var(--accent-primary)]" />
            <h2 class="text-sm font-semibold text-[var(--text-primary)]">
              OpenAI-Compatible LLM Endpoint
            </h2>
          </div>
          <button
            type="button"
            onclick={handleTestLlm}
            disabled={testing || !llmBaseUrl.trim()}
            class="btn-secondary text-xs"
          >
            {#if testing}
              <Loader2 class="w-3.5 h-3.5 animate-spin" />
              Testing & Discovering...
            {:else}
              <RefreshCw class="w-3.5 h-3.5" />
              Test Connection & Discover Models
            {/if}
          </button>
        </div>

        <div class="p-5 space-y-4">
          <!-- Presets -->
          <div class="flex flex-wrap items-center gap-1.5">
            <span class="text-[11px] text-[var(--text-muted)] mr-1">Quick presets:</span>
            {#each presets as p}
              <button
                type="button"
                onclick={() => (llmBaseUrl = p.url)}
                class="px-2 py-0.5 rounded text-[11px] bg-[var(--bg-elevated)] hover:bg-[var(--bg-hover)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] border border-[var(--border-subtle)] cursor-pointer transition-colors"
              >
                {p.label}
              </button>
            {/each}
          </div>

          <div class="grid grid-cols-1 md:grid-cols-2 gap-4">
            <div class="md:col-span-2">
              <label for="llm-url" class="block text-xs font-medium text-[var(--text-secondary)] mb-1.5">
                API Base URL
              </label>
              <input
                id="llm-url"
                type="url"
                bind:value={llmBaseUrl}
                placeholder="http://192.168.0.69:8888/v1"
                class="input-field mono-num text-xs"
              />
              <p class="text-[11px] text-[var(--text-muted)] mt-1">
                Base URL ending in <code class="mono-num">/v1</code> (e.g. Ollama, vLLM, llama.cpp, OpenRouter, or OpenAI).
              </p>
            </div>

            <div>
              <label for="llm-key" class="block text-xs font-medium text-[var(--text-secondary)] mb-1.5">
                API Key <span class="text-[var(--text-muted)]">(optional for local servers)</span>
              </label>
              <div class="relative">
                <input
                  id="llm-key"
                  type={showKey ? 'text' : 'password'}
                  bind:value={llmApiKey}
                  placeholder="sk-... or leave blank for local"
                  class="input-field pr-9 mono-num text-xs"
                />
                <button
                  type="button"
                  onclick={() => (showKey = !showKey)}
                  class="absolute right-2.5 top-1/2 -translate-y-1/2 text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer"
                  aria-label="Toggle API key visibility"
                >
                  {#if showKey}
                    <EyeOff class="w-4 h-4" />
                  {:else}
                    <Eye class="w-4 h-4" />
                  {/if}
                </button>
              </div>
            </div>

            <div>
              <label for="llm-model" class="block text-xs font-medium text-[var(--text-secondary)] mb-1.5">
                Global Default Model ID
              </label>
              <div class="space-y-1.5">
                {#if discoveredModels.length > 0}
                  <select
                    bind:value={llmModel}
                    class="input-field mono-num text-xs"
                  >
                    <option value="auto">auto (endpoint default)</option>
                    {#each discoveredModels as m}
                      <option value={m}>{m}</option>
                    {/each}
                  </select>
                {/if}
                <input
                  id="llm-model"
                  type="text"
                  bind:value={llmModel}
                  placeholder="auto (or enter custom model ID)"
                  class="input-field mono-num text-xs"
                />
              </div>
            </div>
          </div>

          <!-- Test Result Feedback Panel -->
          {#if testResult}
            <div
              class="rounded-md p-3.5 border text-xs space-y-2 {testResult.ok
                ? 'bg-[var(--accent-emerald-soft)] border-[var(--accent-emerald)]/30'
                : 'bg-[var(--accent-crimson-soft)] border-[var(--accent-crimson)]/30'}"
            >
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-2 font-semibold {testResult.ok
                  ? 'text-[var(--accent-emerald)]'
                  : 'text-[var(--accent-crimson)]'}">
                  {#if testResult.ok}
                    <CheckCircle2 class="w-4 h-4" />
                    <span>Endpoint Reachable & Verified</span>
                  {:else}
                    <XCircle class="w-4 h-4" />
                    <span>Connection Failed</span>
                  {/if}
                </div>
                {#if testResult.latency_ms > 0}
                  <span class="mono-num text-[11px] text-[var(--text-secondary)]">
                    {testResult.latency_ms} ms
                  </span>
                {/if}
              </div>

              {#if testResult.error}
                <p class="text-[var(--accent-crimson)] mono-num">{testResult.error}</p>
              {/if}

              {#if testResult.models.length > 0}
                <div class="space-y-1">
                  <div class="text-[11px] text-[var(--text-secondary)]">
                    Discovered Models ({testResult.models.length}) — click to set global default:
                  </div>
                  <div class="flex flex-wrap gap-1.5 max-h-28 overflow-y-auto">
                    {#each testResult.models as m}
                      <button
                        type="button"
                        onclick={() => (llmModel = m)}
                        class="px-2 py-0.5 rounded mono-num text-[11px] border cursor-pointer transition-colors {llmModel ===
                        m
                          ? 'bg-[var(--accent-primary)] text-white border-[var(--accent-primary)]'
                          : 'bg-[var(--bg-surface)] text-[var(--text-primary)] border-[var(--border-subtle)] hover:border-[var(--accent-primary)]'}"
                      >
                        {m}
                      </button>
                    {/each}
                  </div>
                </div>
              {/if}

              {#if testResult.sample_response}
                <div class="text-[11px] text-[var(--text-secondary)] pt-1">
                  <span class="font-medium text-[var(--text-primary)]">Sample Reply:</span>
                  {testResult.sample_response}
                </div>
              {/if}
            </div>
          {/if}
        </div>
      </section>

      <!-- Per-Task Agent Model Routing Card -->
      <section class="card overflow-hidden">
        <div class="px-5 py-3.5 hairline-b flex flex-wrap items-center justify-between gap-3">
          <div>
            <div class="flex items-center gap-2">
              <GitBranch class="w-4 h-4 text-[var(--accent-primary)]" />
              <h2 class="text-sm font-semibold text-[var(--text-primary)]">
                Agent Model Routing
              </h2>
              {#if activeOverridesCount > 0}
                <span class="text-[10px] font-semibold px-2 py-0.5 rounded-full bg-[var(--accent-primary-soft)] text-[var(--accent-primary)] border border-[var(--accent-primary)]/30 mono-num">
                  {activeOverridesCount} custom {activeOverridesCount === 1 ? 'override' : 'overrides'}
                </span>
              {/if}
            </div>
            <p class="text-[11px] text-[var(--text-muted)] mt-0.5">
              Route flagship reasoning models to complex analysis & executive synthesis, and fast/economical models to daily news summarization.
            </p>
          </div>

          <div class="flex items-center gap-2">
            <button
              type="button"
              onclick={() => refreshDiscoveredModels(false)}
              disabled={discovering || !llmBaseUrl.trim()}
              class="btn-secondary text-xs py-1.5 px-2.5"
              title="Query /v1/models without burning completion tokens"
            >
              {#if discovering}
                <Loader2 class="w-3.5 h-3.5 animate-spin" />
                Discovering...
              {:else}
                <ListFilter class="w-3.5 h-3.5" />
                Refresh Models
              {/if}
            </button>
            <button
              type="button"
              onclick={resetAllAgentModels}
              disabled={activeOverridesCount === 0}
              class="btn-secondary text-xs py-1.5 px-2.5"
              title="Revert every task to inherit global default model"
            >
              <RotateCcw class="w-3.5 h-3.5" />
              Reset All to Default
            </button>
          </div>
        </div>

        <!-- Endpoint Discovery Status Bar -->
        <div class="px-5 py-2.5 hairline-b bg-[var(--bg-elevated)]/45 flex flex-wrap items-center justify-between gap-2 text-[11px]">
          <div class="flex items-center gap-2 text-[var(--text-secondary)]">
            {#if discovering}
              <Loader2 class="w-3.5 h-3.5 animate-spin text-[var(--accent-primary)]" />
              <span>Querying <code class="mono-num">/models</code> endpoint...</span>
            {:else if discoveryMeta?.ok}
              <span class="w-2 h-2 rounded-full bg-[var(--accent-emerald)]"></span>
              <span>
                <strong class="text-[var(--text-primary)] mono-num">{discoveredModels.length}</strong>
                {discoveredModels.length === 1 ? 'model' : 'models'} discovered from endpoint
                {#if discoveryMeta.latency_ms > 0}
                  <span class="text-[var(--text-muted)] mono-num">({discoveryMeta.latency_ms}ms)</span>
                {/if}
              </span>
            {:else if discoveryMeta && !discoveryMeta.ok}
              <span class="w-2 h-2 rounded-full bg-[var(--accent-crimson)]"></span>
              <span class="text-[var(--accent-crimson)]">{discoveryMeta.error}</span>
            {:else}
              <span class="w-2 h-2 rounded-full bg-[var(--text-muted)]"></span>
              <span>Enter an LLM Base URL above and click Refresh Models to populate live choices.</span>
            {/if}
          </div>
          <span class="text-[var(--text-muted)]">
            Default: <span class="mono-num text-[var(--text-primary)]">{defaultModelDisplay}</span>
          </span>
        </div>

        <div class="p-5 space-y-5">
          <!-- Group 1: Deep Research Team -->
          <div class="space-y-2.5">
            <div class="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              <Sparkles class="w-3.5 h-3.5 text-[var(--accent-primary)]" />
              <span>Deep Research Team ({researchTasks.length} Specialist Agents)</span>
            </div>

            <div class="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] rounded-lg overflow-hidden">
              {#each researchTasks as task (task.key)}
                {@const currentVal = agentModels[task.key] || ''}
                {@const isOverride = currentVal.trim().length > 0}
                <div class="p-3.5 bg-[var(--bg-surface)] hover:bg-[var(--bg-hover)]/25 transition-colors flex flex-col md:flex-row md:items-center justify-between gap-3">
                  <div class="min-w-0 space-y-1">
                    <div class="flex items-center gap-2 flex-wrap">
                      <span class="text-xs font-semibold text-[var(--text-primary)]">{task.name}</span>
                      <span class="text-[10px] font-medium px-2 py-0.5 rounded border {task.tierClass}">
                        {task.tier}
                      </span>
                      {#if isOverride}
                        <span class="text-[10px] font-medium px-1.5 py-0.5 rounded bg-[var(--accent-primary-soft)] text-[var(--accent-primary)]">
                          Custom
                        </span>
                      {/if}
                    </div>
                    <p class="text-[11px] text-[var(--text-muted)] leading-snug">{task.description}</p>
                  </div>

                  <div class="w-full md:w-72 shrink-0">
                    {#if customMode[task.key]}
                      <div class="flex items-center gap-1.5">
                        <input
                          type="text"
                          bind:value={agentModels[task.key]}
                          placeholder="Enter exact model ID..."
                          class="input-field py-1.5 text-xs mono-num"
                        />
                        <button
                          type="button"
                          onclick={() => (customMode[task.key] = false)}
                          class="btn-secondary py-1.5 px-2 text-[11px] shrink-0"
                          title="Switch back to dropdown"
                        >
                          List
                        </button>
                      </div>
                    {:else}
                      <select
                        aria-label={`${task.name} model`}
                        value={currentVal}
                        onchange={(e) =>
                          handleAgentSelectChange(task.key, (e.target as HTMLSelectElement).value)}
                        class="input-field py-1.5 text-xs mono-num cursor-pointer"
                      >
                        <option value="">Use default ({defaultModelDisplay})</option>
                        {#each optionsForTask(task.key) as m}
                          <option value={m}>{m}</option>
                        {/each}
                        <option value="__custom__">Custom model ID...</option>
                      </select>
                    {/if}
                  </div>
                </div>
              {/each}
            </div>
          </div>

          <!-- Group 2: Daily News Automation -->
          <div class="space-y-2.5">
            <div class="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              <Newspaper class="w-3.5 h-3.5 text-[var(--accent-emerald)]" />
              <span>Daily News Automation</span>
            </div>

            <div class="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] rounded-lg overflow-hidden">
              {#each newsTasks as task (task.key)}
                {@const currentVal = agentModels[task.key] || ''}
                {@const isOverride = currentVal.trim().length > 0}
                <div class="p-3.5 bg-[var(--bg-surface)] hover:bg-[var(--bg-hover)]/25 transition-colors flex flex-col md:flex-row md:items-center justify-between gap-3">
                  <div class="min-w-0 space-y-1">
                    <div class="flex items-center gap-2 flex-wrap">
                      <span class="text-xs font-semibold text-[var(--text-primary)]">{task.name}</span>
                      <span class="text-[10px] font-medium px-2 py-0.5 rounded border {task.tierClass}">
                        {task.tier}
                      </span>
                      {#if isOverride}
                        <span class="text-[10px] font-medium px-1.5 py-0.5 rounded bg-[var(--accent-primary-soft)] text-[var(--accent-primary)]">
                          Custom
                        </span>
                      {/if}
                    </div>
                    <p class="text-[11px] text-[var(--text-muted)] leading-snug">{task.description}</p>
                  </div>

                  <div class="w-full md:w-72 shrink-0">
                    {#if customMode[task.key]}
                      <div class="flex items-center gap-1.5">
                        <input
                          type="text"
                          bind:value={agentModels[task.key]}
                          placeholder="Enter exact model ID..."
                          class="input-field py-1.5 text-xs mono-num"
                        />
                        <button
                          type="button"
                          onclick={() => (customMode[task.key] = false)}
                          class="btn-secondary py-1.5 px-2 text-[11px] shrink-0"
                          title="Switch back to dropdown"
                        >
                          List
                        </button>
                      </div>
                    {:else}
                      <select
                        aria-label={`${task.name} model`}
                        value={currentVal}
                        onchange={(e) =>
                          handleAgentSelectChange(task.key, (e.target as HTMLSelectElement).value)}
                        class="input-field py-1.5 text-xs mono-num cursor-pointer"
                      >
                        <option value="">Use default ({defaultModelDisplay})</option>
                        {#each optionsForTask(task.key) as m}
                          <option value={m}>{m}</option>
                        {/each}
                        <option value="__custom__">Custom model ID...</option>
                      </select>
                    {/if}
                  </div>
                </div>
              {/each}
            </div>
          </div>
        </div>
      </section>

      <!-- Data Sources & Scheduler Card -->
      <section class="card overflow-hidden">
        <div class="px-5 py-3.5 hairline-b flex items-center gap-2">
          <ShieldCheck class="w-4 h-4 text-[var(--accent-primary)]" />
          <h2 class="text-sm font-semibold text-[var(--text-primary)]">
            SEC EDGAR & Background News Scheduler
          </h2>
        </div>

        <div class="p-5 grid grid-cols-1 md:grid-cols-2 gap-4">
          <div>
            <label for="sec-ua" class="block text-xs font-medium text-[var(--text-secondary)] mb-1.5">
              SEC EDGAR User-Agent
            </label>
            <input
              id="sec-ua"
              type="text"
              bind:value={secUserAgent}
              placeholder="BellwetherResearch/0.1 (your@email.com)"
              class="input-field text-xs mono-num"
            />
            <p class="text-[11px] text-[var(--text-muted)] mt-1">
              Required by SEC.gov fair access policy (include app name and contact email).
            </p>
          </div>

          <div>
            <label for="news-hours" class="block text-xs font-medium text-[var(--text-secondary)] mb-1.5 flex items-center gap-1.5">
              <Clock class="w-3.5 h-3.5 text-[var(--text-muted)]" />
              Daily News Auto-Refresh Interval (Hours)
            </label>
            <input
              id="news-hours"
              type="number"
              min="1"
              max="168"
              bind:value={newsRefreshHours}
              class="input-field text-xs mono-num"
            />
            <p class="text-[11px] text-[var(--text-muted)] mt-1">
              Interval for automated public news ingestion & AI highlight generation across tracked stocks.
            </p>
          </div>
        </div>
      </section>

      <!-- Save Footer -->
      <div class="flex items-center justify-between gap-4">
        <div>
          {#if saveMessage}
            <span
              class="text-xs font-medium {saveMessage.ok
                ? 'text-[var(--accent-emerald)]'
                : 'text-[var(--accent-crimson)]'}"
            >
              {saveMessage.text}
            </span>
          {/if}
        </div>
        <button type="submit" disabled={saving} class="btn-primary">
          {#if saving}
            <Loader2 class="w-4 h-4 animate-spin" />
            Saving...
          {:else}
            <Save class="w-4 h-4" />
            Save Configuration
          {/if}
        </button>
      </div>
    </form>
  {/if}
</div>
