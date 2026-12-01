use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::market::{find_price_near_date, PricePoint};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinancialPeriod {
    pub period_end: String,
    pub fiscal_year: i32,
    /// `"FY"` or `"Q1"`..`"Q4"` or `"TTM"`
    pub fiscal_period: String,
    pub revenue: Option<f64>,
    pub cost_of_revenue: Option<f64>,
    pub gross_profit: Option<f64>,
    pub operating_income: Option<f64>,
    pub net_income: Option<f64>,
    pub eps_diluted: Option<f64>,
    pub operating_cash_flow: Option<f64>,
    pub capex: Option<f64>,
    pub free_cash_flow: Option<f64>,
    pub ebitda: Option<f64>,
    pub cash_and_equivalents: Option<f64>,
    pub total_debt: Option<f64>,
    pub total_assets: Option<f64>,
    pub total_liabilities: Option<f64>,
    pub stockholders_equity: Option<f64>,
    pub current_assets: Option<f64>,
    pub current_liabilities: Option<f64>,
    pub interest_expense: Option<f64>,
    pub shares_outstanding: Option<f64>,
}

/// All margins, returns (ROE/ROA/ROIC), FCF yield, and YoY growth rates are decimals
/// (e.g., `0.582` represents `58.2%`). Multiples and leverage ratios are raw ratios (e.g., `24.5` for 24.5x P/E).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinancialRatios {
    pub period_end: String,
    pub fiscal_year: i32,
    pub fiscal_period: String,
    pub gross_margin: Option<f64>,
    pub operating_margin: Option<f64>,
    pub net_margin: Option<f64>,
    pub fcf_margin: Option<f64>,
    pub roe: Option<f64>,
    pub roa: Option<f64>,
    pub roic: Option<f64>,
    pub debt_to_equity: Option<f64>,
    pub current_ratio: Option<f64>,
    pub interest_coverage: Option<f64>,
    pub net_debt_to_ebitda: Option<f64>,
    pub asset_turnover: Option<f64>,
    pub pe_ratio: Option<f64>,
    pub ev_to_ebitda: Option<f64>,
    pub ev_to_revenue: Option<f64>,
    pub price_to_fcf: Option<f64>,
    pub price_to_book: Option<f64>,
    pub fcf_yield: Option<f64>,
    pub revenue_yoy: Option<f64>,
    pub net_income_yoy: Option<f64>,
    pub fcf_yoy: Option<f64>,
}

/// Compound Annual Growth Rates as decimals (e.g., `0.145` = `14.5%`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CagrSet {
    pub cagr_1y: Option<f64>,
    pub cagr_3y: Option<f64>,
    pub cagr_5y: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GrowthMetrics {
    pub revenue: CagrSet,
    pub operating_income: CagrSet,
    pub net_income: CagrSet,
    pub free_cash_flow: CagrSet,
    pub eps_diluted: CagrSet,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinancialsBundle {
    pub ticker: String,
    pub cik: String,
    pub company_name: String,
    pub annual: Vec<FinancialPeriod>,
    pub quarterly: Vec<FinancialPeriod>,
    pub annual_ratios: Vec<FinancialRatios>,
    pub quarterly_ratios: Vec<FinancialRatios>,
    pub ttm: Option<FinancialPeriod>,
    pub ttm_ratios: Option<FinancialRatios>,
    pub growth: GrowthMetrics,
    pub as_of: String,
}

#[derive(Debug, Clone)]
struct FlowFact {
    start: NaiveDate,
    end: NaiveDate,
    val: f64,
    filed: String,
    tag_priority: usize,
}

#[derive(Debug, Clone)]
struct InstantFact {
    val: f64,
    filed: String,
    tag_priority: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DurationBucket {
    Quarter, // 70..=115 days
    Ytd2Q,   // 160..=205 days
    Ytd3Q,   // 250..=295 days
    Annual,  // 330..=385 days
}

impl DurationBucket {
    fn classify(days: i64) -> Option<Self> {
        match days {
            70..=115 => Some(Self::Quarter),
            160..=205 => Some(Self::Ytd2Q),
            250..=295 => Some(Self::Ytd3Q),
            330..=385 => Some(Self::Annual),
            _ => None,
        }
    }
}

/// Builds a normalized `FinancialsBundle` from SEC EDGAR XBRL `companyfacts` JSON plus optional prices.
pub fn build_financials_bundle(
    ticker: &str,
    cik: &str,
    company_name: &str,
    company_facts: &serde_json::Value,
    historical_prices: &[PricePoint],
    current_price: Option<f64>,
) -> FinancialsBundle {
    let (annual, quarterly) = extract_periods_from_company_facts(company_facts);
    let ttm = compute_ttm(&annual, &quarterly);

    let annual_ratios = compute_period_ratios(&annual, true, historical_prices, current_price);
    let quarterly_ratios = compute_period_ratios(&quarterly, false, historical_prices, current_price);

    let ttm_ratios = ttm.as_ref().map(|t| {
        let prev_ref = annual.last().filter(|a| a.period_end < t.period_end);
        compute_single_ratio(t, prev_ref, true, current_price)
    });

    let growth = compute_growth_metrics(&annual);

    FinancialsBundle {
        ticker: ticker.to_uppercase(),
        cik: cik.to_string(),
        company_name: company_name.to_string(),
        annual,
        quarterly,
        annual_ratios,
        quarterly_ratios,
        ttm,
        ttm_ratios,
        growth,
        as_of: Utc::now().to_rfc3339(),
    }
}

/// Extracts the most recent `dei:EntityPublicFloat` (USD) from SEC XBRL `companyfacts` as a last-resort
/// market-value floor when both XBRL share counts and external market-cap quotes are unavailable.
pub fn extract_latest_public_float(facts_root: &serde_json::Value) -> Option<f64> {
    let items = facts_root
        .pointer("/facts/dei/EntityPublicFloat/units/USD")
        .and_then(|v| v.as_array())?;
    items
        .iter()
        .filter_map(|x| {
            let end = x.get("end").and_then(|e| e.as_str())?;
            let val = x.get("val").and_then(|v| v.as_f64()).filter(|&v| v > 0.0)?;
            Some((end, val))
        })
        .max_by(|a, b| a.0.cmp(b.0))
        .map(|(_, val)| val)
}

/// Backfills missing `shares_outstanding` (and derived `eps_diluted`) for multi-class filers
/// whose SEC EDGAR `companyfacts` omits dimensional share counts (e.g., Visa `V`), and recomputes
/// ratios and EPS growth metrics cleanly.
pub fn backfill_shares_and_recompute_ratios(
    bundle: &mut FinancialsBundle,
    fallback_shares: f64,
    historical_prices: &[PricePoint],
    current_price: Option<f64>,
) {
    if !fallback_shares.is_finite() || fallback_shares <= 0.0 {
        return;
    }
    let fill = |p: &mut FinancialPeriod| {
        if p.shares_outstanding.unwrap_or(0.0) <= 0.0 {
            p.shares_outstanding = Some(fallback_shares);
        }
        if p.eps_diluted.is_none() {
            if let (Some(ni), Some(sh)) = (p.net_income, p.shares_outstanding) {
                if sh > 0.0 {
                    p.eps_diluted = Some(ni / sh);
                }
            }
        }
    };

    for p in &mut bundle.annual {
        fill(p);
    }
    for p in &mut bundle.quarterly {
        fill(p);
    }
    if let Some(t) = bundle.ttm.as_mut() {
        fill(t);
    }

    bundle.annual_ratios =
        compute_period_ratios(&bundle.annual, true, historical_prices, current_price);
    bundle.quarterly_ratios =
        compute_period_ratios(&bundle.quarterly, false, historical_prices, current_price);
    bundle.ttm_ratios = bundle.ttm.as_ref().map(|t| {
        let prev_ref = bundle.annual.last().filter(|a| a.period_end < t.period_end);
        compute_single_ratio(t, prev_ref, true, current_price)
    });
    bundle.growth = compute_growth_metrics(&bundle.annual);
}

/// Extracts up to 10 annual (`FY`) and 16 quarterly (`Q1`-`Q4`) normalized periods from SEC XBRL JSON.
pub fn extract_periods_from_company_facts(
    facts_root: &serde_json::Value,
) -> (Vec<FinancialPeriod>, Vec<FinancialPeriod>) {
    let us_gaap = facts_root.pointer("/facts/us-gaap");
    let dei = facts_root.pointer("/facts/dei");

    // --- Flow metrics (Income Statement & Cash Flow) ---
    let rev = collect_flow_series(
        us_gaap,
        &[
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "Revenues",
            "SalesRevenueNet",
            "RevenueFromContractWithCustomerIncludingAssessedTax",
            "SalesRevenueGoodsNet",
            "SalesRevenueServicesNet",
            "InterestAndDividendIncomeOperating",
        ],
        "USD",
    );
    let cor = collect_flow_series(
        us_gaap,
        &[
            "CostOfRevenue",
            "CostOfGoodsAndServicesSold",
            "CostOfGoodsAndServiceExcludingDepreciationDepletionAndAmortization",
            "CostOfGoodsSold",
            "CostOfServices",
        ],
        "USD",
    );
    let gp = collect_flow_series(us_gaap, &["GrossProfit"], "USD");
    let op_inc = collect_flow_series(us_gaap, &["OperatingIncomeLoss"], "USD");
    let net_inc = collect_flow_series(
        us_gaap,
        &[
            "NetIncomeLoss",
            "ProfitLoss",
            "NetIncomeLossAvailableToCommonStockholdersBasic",
        ],
        "USD",
    );
    let eps = collect_flow_series(
        us_gaap,
        &["EarningsPerShareDiluted", "EarningsPerShareBasic"],
        "USD/shares",
    );
    let ocf = collect_flow_series(
        us_gaap,
        &[
            "NetCashProvidedByUsedInOperatingActivities",
            "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
        ],
        "USD",
    );
    let capex = collect_flow_series(
        us_gaap,
        &[
            "PaymentsToAcquirePropertyPlantAndEquipment",
            "PaymentsToAcquireProductiveAssets",
        ],
        "USD",
    );
    let da = collect_flow_series(
        us_gaap,
        &[
            "DepreciationDepletionAndAmortization",
            "DepreciationAndAmortization",
            "Depreciation",
            "DepreciationAmortizationAndAccretionNet",
            "OtherDepreciationAndAmortization",
        ],
        "USD",
    );
    let interest = collect_flow_series(
        us_gaap,
        &[
            "InterestExpense",
            "InterestExpenseNonoperating",
            "InterestExpenseDebt",
            "InterestAndDebtExpense",
        ],
        "USD",
    );
    let diluted_shares = collect_flow_series(
        us_gaap,
        &[
            "WeightedAverageNumberOfDilutedSharesOutstanding",
            "WeightedAverageNumberOfSharesOutstandingBasic",
        ],
        "shares",
    );

    // --- Instant metrics (Balance Sheet & Point-in-Time Shares) ---
    let cash_and_st = collect_instant_series(
        us_gaap,
        None,
        &["CashCashEquivalentsAndShortTermInvestments"],
        "USD",
    );
    let cash_only = collect_instant_series(
        us_gaap,
        None,
        &[
            "CashAndCashEquivalentsAtCarryingValue",
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
            "Cash",
        ],
        "USD",
    );
    let mkt_sec = collect_instant_series(
        us_gaap,
        None,
        &[
            "MarketableSecuritiesCurrent",
            "ShortTermInvestments",
            "AvailableForSaleSecuritiesDebtSecuritiesCurrent",
        ],
        "USD",
    );
    let lt_debt_noncurr = collect_instant_series(
        us_gaap,
        None,
        &[
            "LongTermDebtNoncurrent",
            "LongTermDebtAndCapitalLeaseObligations",
        ],
        "USD",
    );
    let lt_debt_total = collect_instant_series(
        us_gaap,
        None,
        &["LongTermDebt", "DebtAndCapitalLeaseObligations"],
        "USD",
    );
    let st_debt = collect_instant_series(
        us_gaap,
        None,
        &[
            "LongTermDebtCurrent",
            "ShortTermBorrowings",
            "DebtCurrent",
            "CommercialPaper",
            "NotesPayableCurrent",
        ],
        "USD",
    );
    let assets = collect_instant_series(us_gaap, None, &["Assets"], "USD");
    let liabilities = collect_instant_series(us_gaap, None, &["Liabilities"], "USD");
    let equity = collect_instant_series(
        us_gaap,
        None,
        &[
            "StockholdersEquity",
            "StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest",
        ],
        "USD",
    );
    let curr_assets = collect_instant_series(us_gaap, None, &["AssetsCurrent"], "USD");
    let curr_liab = collect_instant_series(us_gaap, None, &["LiabilitiesCurrent"], "USD");
    let common_shares = collect_instant_series(
        us_gaap,
        dei,
        &[
            "CommonStockSharesOutstanding",
            "EntityCommonStockSharesOutstanding",
        ],
        "shares",
    );

    // Collect distinct Annual end dates from core income statement metrics
    let mut annual_dates: BTreeMap<NaiveDate, ()> = BTreeMap::new();
    for d in rev.annual.keys().chain(net_inc.annual.keys()) {
        annual_dates.insert(*d, ());
    }
    let annual_end_dates = deduplicate_nearby_dates(annual_dates.keys().copied().collect(), 14);

    // Infer company fiscal year-end month from most recent annual period (default December)
    let fye_month: u32 = annual_end_dates
        .last()
        .map(|d| {
            // Early-January 52/53-week year ends belong to December
            if d.month() == 1 && d.day() <= 10 {
                12
            } else {
                d.month()
            }
        })
        .unwrap_or(12);

    let mut annual_periods: Vec<FinancialPeriod> = Vec::new();
    for end_date in &annual_end_dates {
        let fy = infer_fiscal_year(*end_date, fye_month, true);
        let p = assemble_period(
            *end_date,
            fy,
            "FY".to_string(),
            rev.get_annual(*end_date),
            cor.get_annual(*end_date),
            gp.get_annual(*end_date),
            op_inc.get_annual(*end_date),
            net_inc.get_annual(*end_date),
            eps.get_annual(*end_date),
            ocf.get_annual(*end_date),
            capex.get_annual(*end_date),
            da.get_annual(*end_date),
            interest.get_annual(*end_date),
            diluted_shares.get_annual(*end_date),
            &BalanceSheetMaps {
                cash_and_st: &cash_and_st,
                cash_only: &cash_only,
                mkt_sec: &mkt_sec,
                lt_debt_noncurr: &lt_debt_noncurr,
                lt_debt_total: &lt_debt_total,
                st_debt: &st_debt,
                assets: &assets,
                liabilities: &liabilities,
                equity: &equity,
                curr_assets: &curr_assets,
                curr_liab: &curr_liab,
                common_shares: &common_shares,
            },
        );
        if p.revenue.is_some() || p.net_income.is_some() {
            annual_periods.push(p);
        }
    }

    // Deduplicate same fiscal_year (keep latest period_end) and keep last 10 years
    let mut annual_by_fy: BTreeMap<i32, FinancialPeriod> = BTreeMap::new();
    for p in annual_periods {
        annual_by_fy.insert(p.fiscal_year, p);
    }
    let mut annual: Vec<FinancialPeriod> = annual_by_fy.into_values().collect();
    if annual.len() > 10 {
        let drain_n = annual.len() - 10;
        annual.drain(0..drain_n);
    }

    // --- Quarterly periods (including de-cumulated Q2/Q3 cash flows AND derived Q4 = FY - 9M YTD) ---
    let mut quarter_dates: BTreeMap<NaiveDate, ()> = BTreeMap::new();
    for d in rev
        .standalone_q
        .keys()
        .chain(net_inc.standalone_q.keys())
        .chain(annual_end_dates.iter())
    {
        quarter_dates.insert(*d, ());
    }
    let quarter_end_dates = deduplicate_nearby_dates(quarter_dates.keys().copied().collect(), 12);

    let bs_maps = BalanceSheetMaps {
        cash_and_st: &cash_and_st,
        cash_only: &cash_only,
        mkt_sec: &mkt_sec,
        lt_debt_noncurr: &lt_debt_noncurr,
        lt_debt_total: &lt_debt_total,
        st_debt: &st_debt,
        assets: &assets,
        liabilities: &liabilities,
        equity: &equity,
        curr_assets: &curr_assets,
        curr_liab: &curr_liab,
        common_shares: &common_shares,
    };

    let mut quarterly_periods: Vec<FinancialPeriod> = Vec::new();
    for end_date in &quarter_end_dates {
        let (fy, fp) = infer_quarter_label(*end_date, fye_month);
        let q_rev = rev.get_quarter_value(*end_date);
        let q_net = net_inc.get_quarter_value(*end_date);
        if q_rev.is_none() && q_net.is_none() {
            continue;
        }
        let q_shares = diluted_shares.get_standalone_or_nearest_q(*end_date);
        let q_eps = eps.get_standalone_or_nearest_q(*end_date).or_else(|| {
            match (q_net, q_shares) {
                (Some(ni), Some(sh)) if sh > 0.0 => Some(ni / sh),
                _ => None,
            }
        });

        let p = assemble_period(
            *end_date,
            fy,
            fp,
            q_rev,
            cor.get_quarter_value(*end_date),
            gp.get_quarter_value(*end_date),
            op_inc.get_quarter_value(*end_date),
            q_net,
            q_eps,
            ocf.get_quarter_value(*end_date),
            capex.get_quarter_value(*end_date),
            da.get_quarter_value(*end_date),
            interest.get_quarter_value(*end_date),
            q_shares,
            &bs_maps,
        );
        quarterly_periods.push(p);
    }

    // Keep last 16 quarters chronologically
    quarterly_periods.sort_by(|a, b| a.period_end.cmp(&b.period_end));
    if quarterly_periods.len() > 16 {
        let drain_n = quarterly_periods.len() - 16;
        quarterly_periods.drain(0..drain_n);
    }

    (annual, quarterly_periods)
}

struct BalanceSheetMaps<'a> {
    cash_and_st: &'a BTreeMap<NaiveDate, InstantFact>,
    cash_only: &'a BTreeMap<NaiveDate, InstantFact>,
    mkt_sec: &'a BTreeMap<NaiveDate, InstantFact>,
    lt_debt_noncurr: &'a BTreeMap<NaiveDate, InstantFact>,
    lt_debt_total: &'a BTreeMap<NaiveDate, InstantFact>,
    st_debt: &'a BTreeMap<NaiveDate, InstantFact>,
    assets: &'a BTreeMap<NaiveDate, InstantFact>,
    liabilities: &'a BTreeMap<NaiveDate, InstantFact>,
    equity: &'a BTreeMap<NaiveDate, InstantFact>,
    curr_assets: &'a BTreeMap<NaiveDate, InstantFact>,
    curr_liab: &'a BTreeMap<NaiveDate, InstantFact>,
    common_shares: &'a BTreeMap<NaiveDate, InstantFact>,
}

#[allow(clippy::too_many_arguments)]
fn assemble_period(
    end_date: NaiveDate,
    fiscal_year: i32,
    fiscal_period: String,
    revenue: Option<f64>,
    cost_of_revenue: Option<f64>,
    gross_profit_raw: Option<f64>,
    operating_income: Option<f64>,
    net_income: Option<f64>,
    eps_diluted: Option<f64>,
    operating_cash_flow: Option<f64>,
    capex_raw: Option<f64>,
    da: Option<f64>,
    interest_expense: Option<f64>,
    diluted_shares: Option<f64>,
    bs: &BalanceSheetMaps<'_>,
) -> FinancialPeriod {
    let gross_profit = gross_profit_raw.or_else(|| match (revenue, cost_of_revenue) {
        (Some(r), Some(c)) => Some(r - c),
        _ => None,
    });
    let capex = capex_raw.map(|c| c.abs());
    let free_cash_flow = match (operating_cash_flow, capex) {
        (Some(ocf), Some(cx)) => Some(ocf - cx.abs()),
        _ => None,
    };
    let ebitda = match (operating_income, da) {
        (Some(oi), Some(d)) => Some(oi + d.abs()),
        _ => None,
    };

    let cash_and_equivalents = lookup_instant(bs.cash_and_st, end_date).or_else(|| {
        let c = lookup_instant(bs.cash_only, end_date);
        let m = lookup_instant(bs.mkt_sec, end_date);
        match (c, m) {
            (Some(cv), Some(mv)) => Some(cv + mv),
            (Some(cv), None) => Some(cv),
            (None, Some(mv)) => Some(mv),
            (None, None) => None,
        }
    });

    let total_debt = {
        let lt_nc = lookup_instant(bs.lt_debt_noncurr, end_date);
        let lt_tot = lookup_instant(bs.lt_debt_total, end_date);
        let st = lookup_instant(bs.st_debt, end_date);
        if let Some(nc) = lt_nc {
            Some(nc + st.unwrap_or(0.0))
        } else if let Some(tot) = lt_tot {
            Some(tot)
        } else {
            st
        }
    };

    let total_assets = lookup_instant(bs.assets, end_date);
    let raw_liabilities = lookup_instant(bs.liabilities, end_date);
    let stockholders_equity = lookup_instant(bs.equity, end_date).or_else(|| {
        match (total_assets, raw_liabilities) {
            (Some(a), Some(l)) => Some(a - l),
            _ => None,
        }
    });
    let total_liabilities = raw_liabilities.or_else(|| {
        match (total_assets, stockholders_equity) {
            (Some(a), Some(e)) => Some(a - e),
            _ => None,
        }
    });
    let current_assets = lookup_instant(bs.curr_assets, end_date);
    let current_liabilities = lookup_instant(bs.curr_liab, end_date);

    // Prefer total common shares, guard against dual-class partial counts (<50% of diluted shares),
    // and fall back to net_income / eps_diluted when share tags are omitted.
    let instant_shares = lookup_instant(bs.common_shares, end_date);
    let eps_implied_shares = match (net_income, eps_diluted) {
        (Some(ni), Some(eps)) if eps.abs() > 1e-4 && (ni * eps) > 0.0 => Some((ni / eps).abs()),
        _ => None,
    };
    let shares_outstanding = match (diluted_shares, instant_shares) {
        (Some(d), Some(i)) if d > 0.0 && i < d * 0.5 => Some(d),
        (Some(d), None) if d > 0.0 => Some(d),
        (_, Some(i)) if i > 0.0 => Some(i),
        (Some(d), _) if d > 0.0 => Some(d),
        _ => eps_implied_shares.filter(|&s| s > 0.0),
    };

    FinancialPeriod {
        period_end: end_date.format("%Y-%m-%d").to_string(),
        fiscal_year,
        fiscal_period,
        revenue,
        cost_of_revenue,
        gross_profit,
        operating_income,
        net_income,
        eps_diluted,
        operating_cash_flow,
        capex,
        free_cash_flow,
        ebitda,
        cash_and_equivalents,
        total_debt,
        total_assets,
        total_liabilities,
        stockholders_equity,
        current_assets,
        current_liabilities,
        interest_expense: interest_expense.map(|v| v.abs()),
        shares_outstanding,
    }
}

struct FlowSeries {
    annual: BTreeMap<NaiveDate, FlowFact>,
    standalone_q: BTreeMap<NaiveDate, FlowFact>,
    ytd_2q: BTreeMap<NaiveDate, FlowFact>,
    ytd_3q: BTreeMap<NaiveDate, FlowFact>,
}

impl FlowSeries {
    fn get_annual(&self, end_date: NaiveDate) -> Option<f64> {
        lookup_flow_near(&self.annual, end_date, 10).map(|f| f.val)
    }

    fn get_standalone_or_nearest_q(&self, end_date: NaiveDate) -> Option<f64> {
        lookup_flow_near(&self.standalone_q, end_date, 10).map(|f| f.val)
    }

    /// Resolves standalone quarterly value:
    /// 1) Direct standalone 3-month fact (e.g. Q1/Q2/Q3 income statement, Q1 cash flow)
    /// 2) De-cumulated Q2 = YTD_2Q - Q1 (same fiscal year start date)
    /// 3) De-cumulated Q3 = YTD_3Q - YTD_2Q (same fiscal year start date)
    /// 4) Derived Q4 = Annual - YTD_3Q (same fiscal year start date)
    fn get_quarter_value(&self, end_date: NaiveDate) -> Option<f64> {
        if let Some(f) = lookup_flow_near(&self.standalone_q, end_date, 10) {
            return Some(f.val);
        }

        // Try Q2 = YTD_2Q - Q1
        if let Some(y2) = lookup_flow_near(&self.ytd_2q, end_date, 10) {
            if let Some(q1) = find_fact_with_same_start(&self.standalone_q, y2.start, y2.end) {
                return Some(y2.val - q1.val);
            }
        }

        // Try Q3 = YTD_3Q - YTD_2Q
        if let Some(y3) = lookup_flow_near(&self.ytd_3q, end_date, 10) {
            if let Some(y2) = find_fact_with_same_start(&self.ytd_2q, y3.start, y3.end) {
                return Some(y3.val - y2.val);
            }
        }

        // Try Q4 = Annual - YTD_3Q
        if let Some(ann) = lookup_flow_near(&self.annual, end_date, 10) {
            if let Some(y3) = find_fact_with_same_start(&self.ytd_3q, ann.start, ann.end) {
                return Some(ann.val - y3.val);
            }
        }

        None
    }
}

fn find_fact_with_same_start<'a>(
    map: &'a BTreeMap<NaiveDate, FlowFact>,
    target_start: NaiveDate,
    before_end: NaiveDate,
) -> Option<&'a FlowFact> {
    map.values().find(|f| {
        f.end < before_end && (f.start - target_start).num_days().abs() <= 7
    })
}

fn lookup_flow_near(
    map: &BTreeMap<NaiveDate, FlowFact>,
    target: NaiveDate,
    max_days: i64,
) -> Option<&FlowFact> {
    if let Some(f) = map.get(&target) {
        return Some(f);
    }
    let mut best: Option<(i64, &FlowFact)> = None;
    for (d, f) in map {
        let diff = (*d - target).num_days().abs();
        if diff <= max_days {
            match best {
                Some((bd, _)) if diff < bd => best = Some((diff, f)),
                None => best = Some((diff, f)),
                _ => {}
            }
        }
    }
    best.map(|(_, f)| f)
}

fn lookup_instant(map: &BTreeMap<NaiveDate, InstantFact>, target: NaiveDate) -> Option<f64> {
    if let Some(f) = map.get(&target) {
        return Some(f.val);
    }
    let mut best: Option<(i64, f64)> = None;
    for (d, f) in map {
        let diff = (*d - target).num_days().abs();
        if diff <= 10 {
            match best {
                Some((bd, _)) if diff < bd => best = Some((diff, f.val)),
                None => best = Some((diff, f.val)),
                _ => {}
            }
        }
    }
    best.map(|(_, v)| v)
}

fn collect_flow_series(
    us_gaap: Option<&serde_json::Value>,
    tags: &[&str],
    unit_key: &str,
) -> FlowSeries {
    let mut series = FlowSeries {
        annual: BTreeMap::new(),
        standalone_q: BTreeMap::new(),
        ytd_2q: BTreeMap::new(),
        ytd_3q: BTreeMap::new(),
    };
    let Some(gaap) = us_gaap else {
        return series;
    };

    for (priority, tag) in tags.iter().enumerate() {
        let Some(items) = gaap
            .get(*tag)
            .and_then(|t| t.get("units"))
            .and_then(|u| u.get(unit_key))
            .and_then(|a| a.as_array())
        else {
            continue;
        };

        for item in items {
            if !is_valid_sec_form(item.get("form").and_then(|x| x.as_str())) {
                continue;
            }
            let (Some(start_s), Some(end_s), Some(val)) = (
                item.get("start").and_then(|x| x.as_str()),
                item.get("end").and_then(|x| x.as_str()),
                item.get("val").and_then(|x| x.as_f64()),
            ) else {
                continue;
            };
            if !val.is_finite() {
                continue;
            }
            let (Ok(start), Ok(end)) = (
                NaiveDate::parse_from_str(start_s, "%Y-%m-%d"),
                NaiveDate::parse_from_str(end_s, "%Y-%m-%d"),
            ) else {
                continue;
            };
            let days = (end - start).num_days();
            let Some(bucket) = DurationBucket::classify(days) else {
                continue;
            };
            let filed = item
                .get("filed")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();

            let fact = FlowFact {
                start,
                end,
                val,
                filed,
                tag_priority: priority,
            };

            let target_map = match bucket {
                DurationBucket::Annual => &mut series.annual,
                DurationBucket::Quarter => &mut series.standalone_q,
                DurationBucket::Ytd2Q => &mut series.ytd_2q,
                DurationBucket::Ytd3Q => &mut series.ytd_3q,
            };

            match target_map.get(&end) {
                Some(existing) => {
                    // Prefer the more recently filed fact (restatements / latest filing);
                    // break ties by higher tag priority (smaller index).
                    if fact.filed > existing.filed
                        || (fact.filed == existing.filed
                            && fact.tag_priority < existing.tag_priority)
                    {
                        target_map.insert(end, fact);
                    }
                }
                None => {
                    target_map.insert(end, fact);
                }
            }
        }
    }

    series
}

fn collect_instant_series(
    us_gaap: Option<&serde_json::Value>,
    dei: Option<&serde_json::Value>,
    tags: &[&str],
    unit_key: &str,
) -> BTreeMap<NaiveDate, InstantFact> {
    let mut map: BTreeMap<NaiveDate, InstantFact> = BTreeMap::new();

    for (priority, tag) in tags.iter().enumerate() {
        let items = us_gaap
            .and_then(|g| g.get(*tag))
            .or_else(|| dei.and_then(|d| d.get(*tag)))
            .and_then(|t| t.get("units"))
            .and_then(|u| u.get(unit_key))
            .and_then(|a| a.as_array());

        let Some(items) = items else {
            continue;
        };

        for item in items {
            if !is_valid_sec_form(item.get("form").and_then(|x| x.as_str())) {
                continue;
            }
            // Instant facts have no `start` date
            if item.get("start").and_then(|x| x.as_str()).is_some() {
                continue;
            }
            let (Some(end_s), Some(val)) = (
                item.get("end").and_then(|x| x.as_str()),
                item.get("val").and_then(|x| x.as_f64()),
            ) else {
                continue;
            };
            if !val.is_finite() {
                continue;
            }
            let Ok(end) = NaiveDate::parse_from_str(end_s, "%Y-%m-%d") else {
                continue;
            };
            let filed = item
                .get("filed")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();

            let fact = InstantFact {
                val,
                filed,
                tag_priority: priority,
            };

            match map.get(&end) {
                Some(existing) => {
                    if fact.filed > existing.filed
                        || (fact.filed == existing.filed
                            && fact.tag_priority < existing.tag_priority)
                    {
                        map.insert(end, fact);
                    }
                }
                None => {
                    map.insert(end, fact);
                }
            }
        }
    }

    map
}

fn is_valid_sec_form(form: Option<&str>) -> bool {
    matches!(
        form,
        Some("10-K" | "10-K/A" | "10-Q" | "10-Q/A" | "20-F" | "20-F/A")
    )
}

fn deduplicate_nearby_dates(mut dates: Vec<NaiveDate>, min_gap_days: i64) -> Vec<NaiveDate> {
    dates.sort();
    let mut out: Vec<NaiveDate> = Vec::new();
    for d in dates {
        if let Some(last) = out.last_mut() {
            if (d - *last).num_days() <= min_gap_days {
                *last = d;
                continue;
            }
        }
        out.push(d);
    }
    out
}

fn infer_fiscal_year(end: NaiveDate, fye_month: u32, is_annual: bool) -> i32 {
    if is_annual {
        if end.month() == 1 && end.day() <= 10 {
            end.year() - 1
        } else {
            end.year()
        }
    } else if fye_month < 12 && end.month() > fye_month {
        end.year() + 1
    } else {
        end.year()
    }
}

fn infer_quarter_label(end: NaiveDate, fye_month: u32) -> (i32, String) {
    let eff_month = if end.month() == 1 && end.day() <= 10 {
        12
    } else {
        end.month()
    };
    // Distance in months after the fiscal year-end month (1..=12)
    let months_after_fye = ((eff_month as i32 - fye_month as i32 - 1).rem_euclid(12)) + 1;
    let q_num = match months_after_fye {
        1..=3 => 1,
        4..=6 => 2,
        7..=9 => 3,
        _ => 4,
    };
    let fy = if eff_month == 12 && end.month() == 1 {
        end.year() - 1
    } else if fye_month < 12 && eff_month > fye_month {
        end.year() + 1
    } else {
        end.year()
    };
    (fy, format!("Q{q_num}"))
}

fn compute_ttm(
    annual: &[FinancialPeriod],
    quarterly: &[FinancialPeriod],
) -> Option<FinancialPeriod> {
    if quarterly.len() >= 4 {
        let last4 = &quarterly[quarterly.len() - 4..];
        let latest_q = last4.last().unwrap();
        let latest_fy_end = annual.last().map(|a| a.period_end.as_str()).unwrap_or("");

        // Only construct TTM from 4 quarters if latest quarter is newer than latest FY
        if latest_q.period_end.as_str() > latest_fy_end {
            let sum_opt = |f: fn(&FinancialPeriod) -> Option<f64>| -> Option<f64> {
                let vals: Vec<f64> = last4.iter().filter_map(f).collect();
                if vals.len() == 4 {
                    Some(vals.into_iter().sum())
                } else {
                    None
                }
            };

            let revenue = sum_opt(|p| p.revenue);
            let cost_of_revenue = sum_opt(|p| p.cost_of_revenue);
            let gross_profit = sum_opt(|p| p.gross_profit).or_else(|| {
                match (revenue, cost_of_revenue) {
                    (Some(r), Some(c)) => Some(r - c),
                    _ => None,
                }
            });
            let operating_income = sum_opt(|p| p.operating_income);
            let net_income = sum_opt(|p| p.net_income);
            let operating_cash_flow = sum_opt(|p| p.operating_cash_flow);
            let capex = sum_opt(|p| p.capex);
            let free_cash_flow = match (operating_cash_flow, capex) {
                (Some(o), Some(c)) => Some(o - c.abs()),
                _ => sum_opt(|p| p.free_cash_flow),
            };
            let ebitda = sum_opt(|p| p.ebitda);
            let interest_expense = sum_opt(|p| p.interest_expense);
            let eps_diluted = sum_opt(|p| p.eps_diluted).or_else(|| {
                match (net_income, latest_q.shares_outstanding) {
                    (Some(ni), Some(sh)) if sh > 0.0 => Some(ni / sh),
                    _ => None,
                }
            });

            if revenue.is_some() {
                return Some(FinancialPeriod {
                    period_end: latest_q.period_end.clone(),
                    fiscal_year: latest_q.fiscal_year,
                    fiscal_period: "TTM".to_string(),
                    revenue,
                    cost_of_revenue,
                    gross_profit,
                    operating_income,
                    net_income,
                    eps_diluted,
                    operating_cash_flow,
                    capex,
                    free_cash_flow,
                    ebitda,
                    cash_and_equivalents: latest_q.cash_and_equivalents,
                    total_debt: latest_q.total_debt,
                    total_assets: latest_q.total_assets,
                    total_liabilities: latest_q.total_liabilities,
                    stockholders_equity: latest_q.stockholders_equity,
                    current_assets: latest_q.current_assets,
                    current_liabilities: latest_q.current_liabilities,
                    interest_expense,
                    shares_outstanding: latest_q.shares_outstanding,
                });
            }
        }
    }

    annual.last().cloned()
}

pub fn compute_period_ratios(
    periods: &[FinancialPeriod],
    is_annual: bool,
    historical_prices: &[PricePoint],
    current_price: Option<f64>,
) -> Vec<FinancialRatios> {
    // Build fast lookup for quarterly YoY (same fiscal_period in fiscal_year - 1)
    let mut by_key: HashMap<(i32, &str), &FinancialPeriod> = HashMap::new();
    for p in periods {
        by_key.insert((p.fiscal_year, p.fiscal_period.as_str()), p);
    }

    let last_idx = periods.len().saturating_sub(1);
    periods
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let prev = if is_annual {
                if i > 0 {
                    Some(&periods[i - 1])
                } else {
                    None
                }
            } else {
                by_key
                    .get(&(p.fiscal_year - 1, p.fiscal_period.as_str()))
                    .copied()
            };

            let price = find_price_near_date(historical_prices, &p.period_end)
                .or_else(|| if i == last_idx { current_price } else { None });

            compute_single_ratio(p, prev, is_annual, price)
        })
        .collect()
}

pub fn compute_single_ratio(
    p: &FinancialPeriod,
    prev_yoy: Option<&FinancialPeriod>,
    is_annual: bool,
    price: Option<f64>,
) -> FinancialRatios {
    let ann_mult = if is_annual { 1.0 } else { 4.0 };

    let gross_margin = div_pos_denom(p.gross_profit, p.revenue);
    let operating_margin = div_pos_denom(p.operating_income, p.revenue);
    let net_margin = div_pos_denom(p.net_income, p.revenue);
    let fcf_margin = div_pos_denom(p.free_cash_flow, p.revenue);

    let rev_ann = p.revenue.map(|v| v * ann_mult);
    let oi_ann = p.operating_income.map(|v| v * ann_mult);
    let ni_ann = p.net_income.map(|v| v * ann_mult);
    let fcf_ann = p.free_cash_flow.map(|v| v * ann_mult);
    let ebitda_ann = p.ebitda.map(|v| v * ann_mult);

    let roe = div_pos_denom(ni_ann, p.stockholders_equity);
    let roa = div_pos_denom(ni_ann, p.total_assets);
    let roic = match (oi_ann, p.stockholders_equity) {
        (Some(oi), Some(eq)) if eq > 0.0 => {
            let nopat = oi * (1.0 - 0.21);
            let debt = p.total_debt.unwrap_or(0.0);
            let cash = p.cash_and_equivalents.unwrap_or(0.0);
            let invested_capital = (debt + eq - cash).max(eq * 0.5);
            if invested_capital > 0.0 {
                Some(nopat / invested_capital)
            } else {
                None
            }
        }
        _ => None,
    };

    let debt_to_equity = div_pos_denom(p.total_debt, p.stockholders_equity);
    let current_ratio = div_pos_denom(p.current_assets, p.current_liabilities);
    let interest_coverage = match (p.operating_income, p.interest_expense) {
        (Some(oi), Some(ie)) if ie.abs() > 1.0 => Some(oi / ie.abs()),
        _ => None,
    };
    let net_debt_to_ebitda = match (p.total_debt, p.cash_and_equivalents, ebitda_ann) {
        (Some(debt), Some(cash), Some(eb)) if eb > 0.0 => Some((debt - cash) / eb),
        (Some(debt), None, Some(eb)) if eb > 0.0 => Some(debt / eb),
        _ => None,
    };
    let asset_turnover = div_pos_denom(rev_ann, p.total_assets);

    let market_cap = match (price, p.shares_outstanding) {
        (Some(pr), Some(sh)) if pr > 0.0 && sh > 0.0 => Some(pr * sh),
        _ => None,
    };
    let enterprise_value = market_cap.map(|mc| {
        mc + p.total_debt.unwrap_or(0.0) - p.cash_and_equivalents.unwrap_or(0.0)
    });

    let pe_ratio = match (market_cap, ni_ann) {
        (Some(mc), Some(ni)) if ni > 0.0 => Some(mc / ni),
        _ => None,
    };
    let ev_to_ebitda = match (enterprise_value, ebitda_ann) {
        (Some(ev), Some(eb)) if ev > 0.0 && eb > 0.0 => Some(ev / eb),
        _ => None,
    };
    let ev_to_revenue = match (enterprise_value, rev_ann) {
        (Some(ev), Some(r)) if ev > 0.0 && r > 0.0 => Some(ev / r),
        _ => None,
    };
    let price_to_fcf = match (market_cap, fcf_ann) {
        (Some(mc), Some(fcf)) if fcf > 0.0 => Some(mc / fcf),
        _ => None,
    };
    let price_to_book = match (market_cap, p.stockholders_equity) {
        (Some(mc), Some(eq)) if eq > 0.0 => Some(mc / eq),
        _ => None,
    };
    let fcf_yield = match (fcf_ann, market_cap) {
        (Some(fcf), Some(mc)) if mc > 0.0 => Some(fcf / mc),
        _ => None,
    };

    let revenue_yoy = prev_yoy.and_then(|pr| yoy_change(p.revenue, pr.revenue));
    let net_income_yoy = prev_yoy.and_then(|pr| yoy_change(p.net_income, pr.net_income));
    let fcf_yoy = prev_yoy.and_then(|pr| yoy_change(p.free_cash_flow, pr.free_cash_flow));

    FinancialRatios {
        period_end: p.period_end.clone(),
        fiscal_year: p.fiscal_year,
        fiscal_period: p.fiscal_period.clone(),
        gross_margin,
        operating_margin,
        net_margin,
        fcf_margin,
        roe,
        roa,
        roic,
        debt_to_equity,
        current_ratio,
        interest_coverage,
        net_debt_to_ebitda,
        asset_turnover,
        pe_ratio,
        ev_to_ebitda,
        ev_to_revenue,
        price_to_fcf,
        price_to_book,
        fcf_yield,
        revenue_yoy,
        net_income_yoy,
        fcf_yoy,
    }
}

pub fn compute_growth_metrics(annual: &[FinancialPeriod]) -> GrowthMetrics {
    GrowthMetrics {
        revenue: compute_cagr_set(annual, |p| p.revenue),
        operating_income: compute_cagr_set(annual, |p| p.operating_income),
        net_income: compute_cagr_set(annual, |p| p.net_income),
        free_cash_flow: compute_cagr_set(annual, |p| p.free_cash_flow),
        eps_diluted: compute_cagr_set(annual, |p| p.eps_diluted),
    }
}

fn compute_cagr_set(
    annual: &[FinancialPeriod],
    extractor: fn(&FinancialPeriod) -> Option<f64>,
) -> CagrSet {
    let n = annual.len();
    if n < 2 {
        return CagrSet::default();
    }
    let latest = annual.last().and_then(extractor);
    let cagr_for_years = |years: usize| -> Option<f64> {
        if n <= years {
            return None;
        }
        let prev = extractor(&annual[n - 1 - years])?;
        let curr = latest?;
        cagr(prev, curr, years as f64)
    };
    CagrSet {
        cagr_1y: cagr_for_years(1),
        cagr_3y: cagr_for_years(3),
        cagr_5y: cagr_for_years(5),
    }
}

pub fn cagr(start_val: f64, end_val: f64, years: f64) -> Option<f64> {
    if years <= 0.0 || start_val <= 0.0 || end_val <= 0.0 {
        return None;
    }
    let res = (end_val / start_val).powf(1.0 / years) - 1.0;
    if res.is_finite() {
        Some(res)
    } else {
        None
    }
}

fn div_pos_denom(num: Option<f64>, denom: Option<f64>) -> Option<f64> {
    match (num, denom) {
        (Some(n), Some(d)) if d > 0.0 && n.is_finite() && d.is_finite() => Some(n / d),
        _ => None,
    }
}

fn yoy_change(curr: Option<f64>, prev: Option<f64>) -> Option<f64> {
    match (curr, prev) {
        (Some(c), Some(p)) if p.abs() > 1e-6 => {
            let v = (c - p) / p.abs();
            if v.is_finite() {
                Some(v)
            } else {
                None
            }
        }
        _ => None,
    }
}
