export interface HealthResponse {
  status: string;
  version: string;
}

export interface AgentModelConfig {
  business_moat: string;
  financial_valuation: string;
  risk_bear: string;
  news_catalyst: string;
  chief_editor: string;
  news_summarizer: string;
}

export interface Settings {
  llm_base_url: string;
  llm_api_key: string;
  llm_model: string;
  sec_user_agent: string;
  news_refresh_hours: number;
  llm_configured: boolean;
  agent_models?: AgentModelConfig;
}

export interface UpdateSettingsPayload {
  llm_base_url?: string;
  llm_api_key?: string;
  llm_model?: string;
  sec_user_agent?: string;
  news_refresh_hours?: number;
  agent_models?: Partial<AgentModelConfig>;
}

export interface DiscoverModelsPayload {
  llm_base_url?: string;
  llm_api_key?: string;
}

export interface DiscoverModelsResponse {
  ok: boolean;
  models: string[];
  latency_ms: number;
  error: string | null;
}

export interface TestLlmPayload {
  llm_base_url?: string;
  llm_api_key?: string;
  llm_model?: string;
}

export interface TestLlmResponse {
  ok: boolean;
  latency_ms: number;
  models: string[];
  active_model: string | null;
  sample_response: string | null;
  error: string | null;
}

export type WatchlistCategory = 'owned' | 'watchlist';

export interface WatchlistItem {
  ticker: string;
  company_name: string;
  cik: string | null;
  sector: string | null;
  category: WatchlistCategory;
  shares_owned: number | null;
  avg_cost: number | null;
  notes: string | null;
  cached_price: number | null;
  cached_change_pct: number | null;
  cached_market_cap: number | null;
  updated_at: string;
  latest_verdict: string | null;
  latest_conviction: string | null;
  latest_fair_value: number | null;
  latest_upside_pct: number | null;
  latest_report_id: string | null;
  latest_report_date: string | null;
  recent_news_count: number;
}

export interface AddWatchlistPayload {
  ticker: string;
  category?: WatchlistCategory;
  shares_owned?: number | null;
  avg_cost?: number | null;
  notes?: string | null;
}

export interface PatchWatchlistPayload {
  category?: WatchlistCategory;
  shares_owned?: number | null;
  avg_cost?: number | null;
  notes?: string | null;
}

export interface TickerSearchResult {
  ticker: string;
  company_name: string;
  cik: string;
}

export interface PricePoint {
  date: string;
  open: number | null;
  high: number | null;
  low: number | null;
  close: number;
  volume: number | null;
}

export interface MarketQuote {
  ticker: string;
  price: number;
  previous_close: number | null;
  change: number | null;
  change_pct: number | null;
  fifty_two_week_high: number | null;
  fifty_two_week_low: number | null;
  currency: string;
  exchange: string | null;
  volume: number | null;
  as_of: string;
  source: string;
}

export interface SecFiling {
  form: string;
  filing_date: string;
  report_date: string | null;
  accession_number: string;
  primary_document: string;
  primary_doc_description: string | null;
  document_url: string;
  filing_index_url: string;
}

export interface StockOverview {
  ticker: string;
  cik: string;
  company_name: string;
  sic: string | null;
  sector: string | null;
  exchanges: string[];
  fiscal_year_end: string | null;
  quote: MarketQuote;
  market_cap: number | null;
  enterprise_value: number | null;
  shares_outstanding: number | null;
  pe_ratio: number | null;
  ev_to_ebitda: number | null;
  price_to_fcf: number | null;
  latest_revenue: number | null;
  latest_net_income: number | null;
  latest_free_cash_flow: number | null;
  daily_1y: PricePoint[];
  weekly_5y: PricePoint[];
  recent_filings: SecFiling[];
  as_of: string;
}

export interface FinancialPeriod {
  period_end: string;
  fiscal_year: number;
  fiscal_period: string;
  revenue: number | null;
  cost_of_revenue: number | null;
  gross_profit: number | null;
  operating_income: number | null;
  net_income: number | null;
  eps_diluted: number | null;
  operating_cash_flow: number | null;
  capex: number | null;
  free_cash_flow: number | null;
  ebitda: number | null;
  cash_and_equivalents: number | null;
  total_debt: number | null;
  total_assets: number | null;
  total_liabilities: number | null;
  stockholders_equity: number | null;
  current_assets: number | null;
  current_liabilities: number | null;
  interest_expense: number | null;
  shares_outstanding: number | null;
}

export interface FinancialRatios {
  period_end: string;
  fiscal_year: number;
  fiscal_period: string;
  gross_margin: number | null;
  operating_margin: number | null;
  net_margin: number | null;
  fcf_margin: number | null;
  roe: number | null;
  roa: number | null;
  roic: number | null;
  debt_to_equity: number | null;
  current_ratio: number | null;
  interest_coverage: number | null;
  net_debt_to_ebitda: number | null;
  asset_turnover: number | null;
  pe_ratio: number | null;
  ev_to_ebitda: number | null;
  ev_to_revenue: number | null;
  price_to_fcf: number | null;
  price_to_book: number | null;
  fcf_yield: number | null;
  revenue_yoy: number | null;
  net_income_yoy: number | null;
  fcf_yoy: number | null;
}

export interface CagrSet {
  cagr_1y: number | null;
  cagr_3y: number | null;
  cagr_5y: number | null;
}

export interface GrowthMetrics {
  revenue: CagrSet;
  operating_income: CagrSet;
  net_income: CagrSet;
  free_cash_flow: CagrSet;
  eps_diluted: CagrSet;
}

export interface FinancialsResponse {
  ticker: string;
  cik: string;
  company_name: string;
  annual: FinancialPeriod[];
  quarterly: FinancialPeriod[];
  annual_ratios: FinancialRatios[];
  quarterly_ratios: FinancialRatios[];
  ttm: FinancialPeriod | null;
  ttm_ratios: FinancialRatios | null;
  growth: GrowthMetrics;
  as_of: string;
}

export interface DcfAssumptions {
  revenue_growth_rates: number[];
  target_fcf_margin: number;
  wacc: number;
  terminal_growth: number;
  projection_years: number;
  net_debt_override: number | null;
}

export interface DcfYearProjection {
  year: number;
  fiscal_year: number;
  revenue_growth: number;
  projected_revenue: number;
  fcf_margin: number;
  projected_fcf: number;
  discount_factor: number;
  pv_of_fcf: number;
}

export interface DcfResult {
  scenario: string;
  assumptions: DcfAssumptions;
  projections: DcfYearProjection[];
  sum_pv_fcf: number;
  terminal_value: number;
  pv_terminal_value: number;
  enterprise_value: number;
  total_debt: number;
  cash_and_equivalents: number;
  net_debt: number;
  equity_value: number;
  shares_outstanding: number;
  intrinsic_value_per_share: number;
  current_price: number;
  upside_pct: number;
  margin_of_safety_pct: number;
}

export interface SensitivityMatrix {
  wacc_values: number[];
  terminal_growth_values: number[];
  intrinsic_values: (number | null)[][];
}

export interface MultipleRange {
  metric: string;
  low_multiple: number;
  mid_multiple: number;
  high_multiple: number;
  current_multiple: number | null;
  low_price: number | null;
  mid_price: number | null;
  high_price: number | null;
}

export interface MultiplesValuation {
  pe_valuation: MultipleRange;
  ev_ebitda_valuation: MultipleRange;
  p_fcf_valuation: MultipleRange;
  graham_number: number | null;
}

export interface FootballFieldItem {
  label: string;
  low: number;
  mid: number | null;
  high: number;
}

export interface ValuationResponse {
  ticker: string;
  current_price: number;
  shares_outstanding: number;
  market_cap: number;
  enterprise_value: number;
  base_revenue: number;
  base_fcf: number;
  base_fcf_margin: number;
  base_case: DcfResult;
  bull_case: DcfResult;
  bear_case: DcfResult;
  sensitivity: SensitivityMatrix;
  reverse_dcf_implied_growth: number | null;
  multiples: MultiplesValuation;
  football_field: FootballFieldItem[];
  fifty_two_week_low: number | null;
  fifty_two_week_high: number | null;
  as_of: string;
}

export interface CustomDcfResponse {
  dcf: DcfResult;
  sensitivity: SensitivityMatrix;
}

export interface ResearchStage {
  id: string;
  name: string;
  agent_role: string;
  status: 'pending' | 'running' | 'completed' | 'failed' | string;
  summary: string | null;
  model_used?: string | null;
  started_at: string | null;
  completed_at: string | null;
}

export interface ResearchJob {
  id: string;
  ticker: string;
  status: 'queued' | 'running' | 'completed' | 'failed';
  current_stage: string;
  progress_pct: number;
  stages: ResearchStage[];
  report_id: string | null;
  error: string | null;
  created_at: string;
  updated_at: string;
}

export interface ResearchReportSummary {
  id: string;
  ticker: string;
  company_name: string;
  created_at: string;
  model_used: string;
  verdict: string;
  conviction: string;
  fair_value_estimate: number | null;
  current_price_at_report: number | null;
  upside_pct: number | null;
  executive_summary: string;
}

export interface ResearchReportSection {
  id: string;
  title: string;
  agent_name: string;
  model_used?: string | null;
  content_markdown: string;
  key_points: string[];
}

export interface ResearchReport extends ResearchReportSummary {
  sections: ResearchReportSection[];
  markdown_report: string;
  financial_snapshot: unknown;
  valuation_snapshot: unknown;
}

export interface NewsArticle {
  id: string;
  ticker: string;
  title: string;
  source: string;
  url: string;
  published_at: string | null;
  raw_snippet: string | null;
  ai_highlight: string | null;
  sentiment: 'bullish' | 'neutral' | 'bearish' | string | null;
  materiality: 'high' | 'medium' | 'low' | string | null;
  category: string | null;
  created_at: string;
}

export interface NewsDigest {
  id: string;
  ticker: string;
  digest_date: string;
  summary: string;
  sentiment: 'bullish' | 'neutral' | 'bearish' | string;
  key_takeaways: string[];
  created_at: string;
}

export interface StockNewsResponse {
  ticker: string;
  latest_digest: NewsDigest | null;
  digests: NewsDigest[];
  articles: NewsArticle[];
}

export interface RefreshNewsResponse {
  ticker: string;
  new_articles_count: number;
  analyzed_count: number;
  latest_digest: NewsDigest | null;
  articles: NewsArticle[];
}

export interface NewsFeedResponse {
  articles: NewsArticle[];
  digests: NewsDigest[];
}
