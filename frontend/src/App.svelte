<script lang="ts">
  import { api } from './lib/api';
  import { router } from './lib/router.svelte';
  import type { Settings, WatchlistItem } from './lib/types';
  import Sidebar from './components/Sidebar.svelte';
  import TopBar from './components/TopBar.svelte';
  import AddStockModal from './components/AddStockModal.svelte';
  import DashboardView from './views/DashboardView.svelte';
  import StockWorkspaceView from './views/StockWorkspaceView.svelte';
  import SettingsView from './views/SettingsView.svelte';

  let watchlist = $state<WatchlistItem[]>([]);
  let loadingWatchlist = $state(true);
  let llmConfigured = $state(false);

  // Add/Edit Watchlist Modal state
  let modalOpen = $state(false);
  let modalEditItem = $state<WatchlistItem | null>(null);
  let modalPrefillTicker = $state('');

  async function refreshWatchlist() {
    loadingWatchlist = true;
    try {
      watchlist = await api.getWatchlist();
    } catch {
      // keep previous list if transient failure
    } finally {
      loadingWatchlist = false;
    }
  }

  async function refreshSettingsStatus() {
    try {
      const s = await api.getSettings();
      llmConfigured = s.llm_configured;
    } catch {
      llmConfigured = false;
    }
  }

  $effect(() => {
    void refreshWatchlist();
    void refreshSettingsStatus();
  });

  function openAddModal(prefill = '') {
    modalEditItem = null;
    modalPrefillTicker = prefill;
    modalOpen = true;
  }

  function openEditModal(item: WatchlistItem) {
    modalEditItem = item;
    modalPrefillTicker = '';
    modalOpen = true;
  }

  async function handleModalSaved() {
    await refreshWatchlist();
  }

  function handleSettingsSaved(s: Settings) {
    llmConfigured = s.llm_configured;
  }
</script>

<div class="min-h-screen flex bg-[var(--bg-canvas)] text-[var(--text-primary)]">
  <Sidebar {watchlist} {llmConfigured} onOpenAdd={() => openAddModal()} />

  <div class="flex-1 flex flex-col min-w-0">
    <TopBar onQuickAdd={(t) => openAddModal(t)} {llmConfigured} />

    <main class="flex-1 min-w-0">
      {#if router.current.name === 'dashboard'}
        <DashboardView
          {watchlist}
          {loadingWatchlist}
          onRefreshWatchlist={refreshWatchlist}
          onOpenAdd={openAddModal}
          onOpenEdit={openEditModal}
        />
      {:else if router.current.name === 'stock'}
        <StockWorkspaceView
          ticker={router.current.ticker}
          activeTab={router.current.tab}
          {watchlist}
          onOpenAdd={openAddModal}
          onOpenEdit={openEditModal}
          onWatchlistChanged={refreshWatchlist}
        />
      {:else if router.current.name === 'settings'}
        <SettingsView onSettingsSaved={handleSettingsSaved} />
      {/if}
    </main>
  </div>
</div>

<AddStockModal
  open={modalOpen}
  editItem={modalEditItem}
  prefillTicker={modalPrefillTicker}
  onClose={() => (modalOpen = false)}
  onSaved={handleModalSaved}
/>
