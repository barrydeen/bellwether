<script lang="ts">
  import { X, Search, Loader2, Check } from '@lucide/svelte';
  import { api } from '../lib/api';
  import type { TickerSearchResult, WatchlistCategory, WatchlistItem } from '../lib/types';

  interface Props {
    open: boolean;
    editItem?: WatchlistItem | null;
    prefillTicker?: string;
    onClose: () => void;
    onSaved: (item: WatchlistItem) => void;
  }

  let { open, editItem = null, prefillTicker = '', onClose, onSaved }: Props = $props();

  let ticker = $state('');
  let category = $state<WatchlistCategory>('watchlist');
  let sharesOwned = $state<string | number | null>('');
  let avgCost = $state<string | number | null>('');
  let notes = $state('');
  let saving = $state(false);
  let error = $state<string | null>(null);

  let searchResults = $state<TickerSearchResult[]>([]);
  let searching = $state(false);
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;

  function parseOptionalNumber(raw: string | number | null | undefined): number | null {
    if (raw === null || raw === undefined) return null;
    if (typeof raw === 'number') return Number.isFinite(raw) ? raw : null;
    const trimmed = String(raw).trim();
    if (!trimmed) return null;
    const parsed = Number(trimmed);
    return Number.isFinite(parsed) ? parsed : null;
  }

  $effect(() => {
    if (open) {
      error = null;
      saving = false;
      searching = false;
      searchResults = [];
      if (debounceTimer) {
        clearTimeout(debounceTimer);
        debounceTimer = null;
      }
      if (editItem) {
        ticker = editItem.ticker;
        category = editItem.category;
        sharesOwned = editItem.shares_owned != null ? editItem.shares_owned : '';
        avgCost = editItem.avg_cost != null ? editItem.avg_cost : '';
        notes = editItem.notes ?? '';
      } else {
        ticker = prefillTicker.toUpperCase();
        category = 'watchlist';
        sharesOwned = '';
        avgCost = '';
        notes = '';
      }
    }
  });

  function handleTickerInput() {
    if (editItem) return;
    const q = ticker.trim();
    if (debounceTimer) clearTimeout(debounceTimer);
    if (!q) {
      searchResults = [];
      searching = false;
      return;
    }
    searching = true;
    debounceTimer = setTimeout(async () => {
      try {
        searchResults = (await api.searchStocks(q)).slice(0, 5);
      } catch {
        searchResults = [];
      } finally {
        searching = false;
      }
    }, 180);
  }

  async function handleSubmit(e: Event) {
    e.preventDefault();
    if (saving) return;

    const cleanTicker = String(ticker ?? '').trim().toUpperCase();
    if (!cleanTicker) {
      error = 'Please enter a valid US ticker symbol.';
      return;
    }

    const parsedShares = parseOptionalNumber(sharesOwned);
    const parsedCost = parseOptionalNumber(avgCost);
    const cleanNotes = String(notes ?? '').trim() || null;

    saving = true;
    error = null;

    try {
      let saved: WatchlistItem;
      if (editItem) {
        saved = await api.patchWatchlist(editItem.ticker, {
          category,
          shares_owned: parsedShares,
          avg_cost: parsedCost,
          notes: cleanNotes,
        });
      } else {
        saved = await api.addWatchlist({
          ticker: cleanTicker,
          category,
          shares_owned: parsedShares,
          avg_cost: parsedCost,
          notes: cleanNotes,
        });
      }
      onSaved(saved);
      onClose();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to save ticker.';
    } finally {
      saving = false;
    }
  }
</script>

{#if open}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/65 backdrop-blur-[2px] p-4"
    role="dialog"
    aria-modal="true"
  >
    <div class="card w-full max-w-md overflow-hidden border-[var(--border-strong)] shadow-2xl">
      <div class="flex items-center justify-between px-5 py-3.5 hairline-b">
        <h3 class="text-sm font-semibold text-[var(--text-primary)]">
          {editItem ? `Edit ${editItem.ticker} Position` : 'Track Public Company'}
        </h3>
        <button
          onclick={onClose}
          class="p-1 rounded text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <form onsubmit={handleSubmit} class="p-5 space-y-4">
        {#if error}
          <div
            class="px-3 py-2 rounded-md text-xs bg-[var(--accent-crimson-soft)] text-[var(--accent-crimson)] border border-[var(--accent-crimson)]/30"
          >
            {error}
          </div>
        {/if}

        <!-- Ticker Field -->
        <div class="relative">
          <label for="modal-ticker" class="block text-xs font-medium text-[var(--text-secondary)] mb-1.5">
            Ticker Symbol
          </label>
          <div class="relative">
            <Search class="w-3.5 h-3.5 text-[var(--text-muted)] absolute left-3 top-1/2 -translate-y-1/2" />
            <input
              id="modal-ticker"
              type="text"
              bind:value={ticker}
              oninput={handleTickerInput}
              disabled={!!editItem}
              placeholder="e.g. GOOGL, AAPL, MSFT"
              class="input-field pl-8 mono-num uppercase disabled:opacity-60"
              required
            />
            {#if searching}
              <Loader2 class="w-3.5 h-3.5 animate-spin text-[var(--text-muted)] absolute right-3 top-1/2 -translate-y-1/2" />
            {/if}
          </div>

          {#if !editItem && searchResults.length > 0}
            <div
              class="mt-1 bg-[var(--bg-elevated)] border border-[var(--border-strong)] rounded-md divide-y divide-[var(--border-subtle)] max-h-44 overflow-y-auto"
            >
              {#each searchResults as r (r.ticker + r.cik)}
                <button
                  type="button"
                  onclick={() => {
                    ticker = r.ticker;
                    searchResults = [];
                  }}
                  class="w-full px-3 py-1.5 text-left hover:bg-[var(--bg-hover)] flex items-center justify-between gap-2 cursor-pointer"
                >
                  <span class="mono-num text-xs font-semibold text-[var(--text-primary)]">{r.ticker}</span>
                  <span class="text-xs text-[var(--text-secondary)] truncate">
                    {r.company_name || ''}
                  </span>
                </button>
              {/each}
            </div>
          {/if}
        </div>

        <!-- Category Toggle -->
        <div>
          <span class="block text-xs font-medium text-[var(--text-secondary)] mb-1.5">Category</span>
          <div class="grid grid-cols-2 gap-2">
            <button
              type="button"
              onclick={() => (category = 'watchlist')}
              class="px-3 py-2 rounded-md text-xs font-medium border transition-colors cursor-pointer flex items-center justify-center gap-1.5 {category ===
              'watchlist'
                ? 'bg-[var(--accent-primary-soft)] border-[var(--accent-primary)] text-[var(--accent-primary)]'
                : 'bg-[var(--bg-elevated)] border-[var(--border-subtle)] text-[var(--text-secondary)] hover:border-[var(--border-strong)]'}"
            >
              {#if category === 'watchlist'}<Check class="w-3.5 h-3.5" />{/if}
              Watchlist
            </button>
            <button
              type="button"
              onclick={() => (category = 'owned')}
              class="px-3 py-2 rounded-md text-xs font-medium border transition-colors cursor-pointer flex items-center justify-center gap-1.5 {category ===
              'owned'
                ? 'bg-[var(--accent-primary-soft)] border-[var(--accent-primary)] text-[var(--accent-primary)]'
                : 'bg-[var(--bg-elevated)] border-[var(--border-subtle)] text-[var(--text-secondary)] hover:border-[var(--border-strong)]'}"
            >
              {#if category === 'owned'}<Check class="w-3.5 h-3.5" />{/if}
              Owned Position
            </button>
          </div>
        </div>

        <!-- Position Sizing (Optional) -->
        <div class="grid grid-cols-2 gap-3">
          <div>
            <label for="modal-shares" class="block text-xs font-medium text-[var(--text-secondary)] mb-1.5">
              Shares Owned <span class="text-[var(--text-muted)]">(optional)</span>
            </label>
            <input
              id="modal-shares"
              type="number"
              step="any"
              min="0"
              bind:value={sharesOwned}
              placeholder="0"
              class="input-field mono-num"
            />
          </div>
          <div>
            <label for="modal-cost" class="block text-xs font-medium text-[var(--text-secondary)] mb-1.5">
              Avg Cost ($) <span class="text-[var(--text-muted)]">(optional)</span>
            </label>
            <input
              id="modal-cost"
              type="number"
              step="any"
              min="0"
              bind:value={avgCost}
              placeholder="0.00"
              class="input-field mono-num"
            />
          </div>
        </div>

        <!-- Notes -->
        <div>
          <label for="modal-notes" class="block text-xs font-medium text-[var(--text-secondary)] mb-1.5">
            Thesis / Desk Notes
          </label>
          <textarea
            id="modal-notes"
            rows="2"
            bind:value={notes}
            placeholder="Key investment thesis, entry triggers, or watch items..."
            class="input-field resize-none"
          ></textarea>
        </div>

        <div class="flex items-center justify-end gap-2 pt-2">
          <button type="button" onclick={onClose} class="btn-secondary">Cancel</button>
          <button type="submit" disabled={saving} class="btn-primary">
            {#if saving}
              <Loader2 class="w-3.5 h-3.5 animate-spin" />
              Fetching SEC Data...
            {:else}
              {editItem ? 'Save Changes' : 'Add to Desk'}
            {/if}
          </button>
        </div>
      </form>
    </div>
  </div>
{/if}
