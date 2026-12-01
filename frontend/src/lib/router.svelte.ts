export type StockTab = 'overview' | 'ratios' | 'valuation' | 'research' | 'news';

export type Route =
  | { name: 'dashboard' }
  | { name: 'stock'; ticker: string; tab: StockTab }
  | { name: 'settings' };

function parseLocation(): Route {
  if (typeof window === 'undefined') return { name: 'dashboard' };
  const path = window.location.pathname.replace(/\/+$/, '') || '/';
  const params = new URLSearchParams(window.location.search);

  if (path === '/settings') {
    return { name: 'settings' };
  }

  const stockMatch = path.match(/^\/stock\/([A-Za-z0-9.\-^]+)$/);
  if (stockMatch) {
    const rawTab = params.get('tab') as StockTab | null;
    const validTabs: StockTab[] = ['overview', 'ratios', 'valuation', 'research', 'news'];
    const tab: StockTab = rawTab && validTabs.includes(rawTab) ? rawTab : 'overview';
    return {
      name: 'stock',
      ticker: decodeURIComponent(stockMatch[1]).toUpperCase(),
      tab,
    };
  }

  return { name: 'dashboard' };
}

class RouterStore {
  current = $state<Route>(parseLocation());

  constructor() {
    if (typeof window !== 'undefined') {
      window.addEventListener('popstate', () => {
        this.current = parseLocation();
      });
    }
  }

  navigate(path: string, replace = false) {
    if (typeof window === 'undefined') return;
    if (replace) {
      window.history.replaceState({}, '', path);
    } else {
      window.history.pushState({}, '', path);
    }
    this.current = parseLocation();
    window.scrollTo({ top: 0, behavior: 'instant' });
  }

  goDashboard() {
    this.navigate('/');
  }

  goStock(ticker: string, tab: StockTab = 'overview') {
    const clean = encodeURIComponent(ticker.trim().toUpperCase());
    const qs = tab === 'overview' ? '' : `?tab=${tab}`;
    this.navigate(`/stock/${clean}${qs}`);
  }

  setStockTab(tab: StockTab) {
    if (this.current.name !== 'stock') return;
    const clean = encodeURIComponent(this.current.ticker);
    const qs = tab === 'overview' ? '' : `?tab=${tab}`;
    this.navigate(`/stock/${clean}${qs}`, true);
  }

  goSettings() {
    this.navigate('/settings');
  }
}

export const router = new RouterStore();
