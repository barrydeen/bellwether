import type {
  AddWatchlistPayload,
  CustomDcfResponse,
  DcfAssumptions,
  DiscoverModelsPayload,
  DiscoverModelsResponse,
  FinancialsResponse,
  HealthResponse,
  NewsFeedResponse,
  PatchWatchlistPayload,
  RefreshNewsResponse,
  ResearchJob,
  ResearchReport,
  ResearchReportSummary,
  Settings,
  StockNewsResponse,
  StockOverview,
  TestLlmPayload,
  TestLlmResponse,
  TickerSearchResult,
  UpdateSettingsPayload,
  ValuationResponse,
  WatchlistItem,
} from './types';

export class ApiError extends Error {
  status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
    this.name = 'ApiError';
  }
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    headers: {
      'Content-Type': 'application/json',
      ...(init?.headers ?? {}),
    },
    ...init,
  });

  if (!res.ok) {
    let msg = `Request failed (${res.status})`;
    try {
      const data = await res.json();
      msg = data.error || data.message || msg;
    } catch {
      const txt = await res.text().catch(() => '');
      if (txt) msg = txt;
    }
    throw new ApiError(res.status, msg);
  }

  if (res.status === 204) return undefined as T;
  return (await res.json()) as T;
}

export const api = {
  health: () => request<HealthResponse>('/api/health'),

  // Settings
  getSettings: () => request<Settings>('/api/settings'),
  updateSettings: (payload: UpdateSettingsPayload) =>
    request<Settings>('/api/settings', {
      method: 'PUT',
      body: JSON.stringify(payload),
    }),
  testLlm: (payload: TestLlmPayload = {}) =>
    request<TestLlmResponse>('/api/settings/test-llm', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  discoverModels: (payload: DiscoverModelsPayload = {}) =>
    request<DiscoverModelsResponse>('/api/settings/models', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),

  // Watchlist
  getWatchlist: () => request<WatchlistItem[]>('/api/watchlist'),
  addWatchlist: (payload: AddWatchlistPayload) =>
    request<WatchlistItem>('/api/watchlist', {
      method: 'POST',
      body: JSON.stringify(payload),
    }),
  patchWatchlist: (ticker: string, payload: PatchWatchlistPayload) =>
    request<WatchlistItem>(`/api/watchlist/${encodeURIComponent(ticker)}`, {
      method: 'PATCH',
      body: JSON.stringify(payload),
    }),
  deleteWatchlist: (ticker: string) =>
    request<{ deleted: boolean; ticker: string }>(
      `/api/watchlist/${encodeURIComponent(ticker)}`,
      { method: 'DELETE' }
    ),

  // Stocks
  searchStocks: (q: string) =>
    request<TickerSearchResult[]>(`/api/stocks/search?q=${encodeURIComponent(q)}`),
  getOverview: (ticker: string) =>
    request<StockOverview>(`/api/stocks/${encodeURIComponent(ticker)}/overview`),
  refreshStock: (ticker: string) =>
    request<{
      ticker: string;
      overview: StockOverview;
      financials: FinancialsResponse;
      valuation: ValuationResponse;
      updated_at: string;
    }>(`/api/stocks/${encodeURIComponent(ticker)}/refresh`, { method: 'POST' }),
  getFinancials: (ticker: string) =>
    request<FinancialsResponse>(`/api/stocks/${encodeURIComponent(ticker)}/financials`),
  getValuation: (ticker: string) =>
    request<ValuationResponse>(`/api/stocks/${encodeURIComponent(ticker)}/valuation`),
  computeCustomDcf: (ticker: string, assumptions: DcfAssumptions) =>
    request<CustomDcfResponse>(
      `/api/stocks/${encodeURIComponent(ticker)}/valuation/dcf`,
      {
        method: 'POST',
        body: JSON.stringify(assumptions),
      }
    ),

  // Multi-agent Deep Research
  startResearch: (ticker: string) =>
    request<ResearchJob>(`/api/stocks/${encodeURIComponent(ticker)}/research`, {
      method: 'POST',
    }),
  getResearchJob: (ticker: string, jobId: string) =>
    request<ResearchJob>(
      `/api/stocks/${encodeURIComponent(ticker)}/research/jobs/${encodeURIComponent(jobId)}`
    ),
  streamResearchJob: (
    ticker: string,
    jobId: string,
    onProgress: (job: ResearchJob) => void,
    onError: () => void
  ): EventSource => {
    const url = `/api/stocks/${encodeURIComponent(ticker)}/research/jobs/${encodeURIComponent(jobId)}/stream`;
    const es = new EventSource(url);
    es.addEventListener('progress', (ev: MessageEvent) => {
      try {
        const parsed = JSON.parse(ev.data) as ResearchJob;
        onProgress(parsed);
      } catch {
        // ignore malformed frames
      }
    });
    es.onmessage = (ev: MessageEvent) => {
      try {
        const parsed = JSON.parse(ev.data) as ResearchJob;
        onProgress(parsed);
      } catch {
        // ignore
      }
    };
    es.onerror = () => {
      onError();
    };
    return es;
  },
  getReports: (ticker: string) =>
    request<ResearchReportSummary[]>(`/api/stocks/${encodeURIComponent(ticker)}/reports`),
  getReport: (id: string) =>
    request<ResearchReport>(`/api/reports/${encodeURIComponent(id)}`),

  // News
  getStockNews: (ticker: string) =>
    request<StockNewsResponse>(`/api/stocks/${encodeURIComponent(ticker)}/news`),
  refreshStockNews: (ticker: string) =>
    request<RefreshNewsResponse>(`/api/stocks/${encodeURIComponent(ticker)}/news/refresh`, {
      method: 'POST',
    }),
  getNewsFeed: (params?: {
    limit?: number;
    ticker?: string;
    sentiment?: string;
    materiality?: string;
  }) => {
    const qs = new URLSearchParams();
    if (params?.limit) qs.set('limit', String(params.limit));
    if (params?.ticker) qs.set('ticker', params.ticker);
    if (params?.sentiment) qs.set('sentiment', params.sentiment);
    if (params?.materiality) qs.set('materiality', params.materiality);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<NewsFeedResponse>(`/api/news/feed${suffix}`);
  },
};
