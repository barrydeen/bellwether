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
  } from '@lucide/svelte';
  import { api } from '../lib/api';
  import type { Settings, TestLlmResponse } from '../lib/types';

  interface Props {
    onSettingsSaved: (s: Settings) => void;
  }

  let { onSettingsSaved }: Props = $props();

  let loading = $state(true);
  let saving = $state(false);
  let testing = $state(false);
  let showKey = $state(false);

  let llmBaseUrl = $state('');
  let llmApiKey = $state('');
  let llmModel = $state('');
  let secUserAgent = $state('');
  let newsRefreshHours = $state(24);

  let discoveredModels = $state<string[]>([]);
  let testResult = $state<TestLlmResponse | null>(null);
  let saveMessage = $state<{ ok: boolean; text: string } | null>(null);

  const presets = [
    { label: 'Local vLLM / llama.cpp', url: 'http://127.0.0.1:8000/v1' },
    { label: 'Ollama (Local)', url: 'http://127.0.0.1:11434/v1' },
    { label: 'OpenAI', url: 'https://api.openai.com/v1' },
    { label: 'OpenRouter', url: 'https://openrouter.ai/api/v1' },
  ];

  async function loadSettings() {
    loading = true;
    try {
      const s = await api.getSettings();
      llmBaseUrl = s.llm_base_url || '';
      llmApiKey = s.llm_api_key || '';
      llmModel = s.llm_model || '';
      secUserAgent = s.sec_user_agent || '';
      newsRefreshHours = s.news_refresh_hours || 24;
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
    loadSettings();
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

  async function handleSave(e: Event) {
    e.preventDefault();
    saving = true;
    saveMessage = null;
    try {
      const updated = await api.updateSettings({
        llm_base_url: llmBaseUrl.trim(),
        llm_api_key: llmApiKey.trim(),
        llm_model: llmModel.trim(),
        sec_user_agent: secUserAgent.trim(),
        news_refresh_hours: Number(newsRefreshHours) || 24,
      });
      onSettingsSaved(updated);
      saveMessage = { ok: true, text: 'Configuration saved and applied.' };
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
      OpenRouter) and configure SEC EDGAR compliance headers.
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
        <div class="px-5 py-3.5 hairline-b flex items-center justify-between gap-3">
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
                Base URL ending in <code class="mono-num">/v1</code> (e.g. Ollama, vLLM, llama.cpp, or OpenAI).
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
                Model ID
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
                    Discovered Models ({testResult.models.length}) — click to select:
                  </div>
                  <div class="flex flex-wrap gap-1.5">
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
