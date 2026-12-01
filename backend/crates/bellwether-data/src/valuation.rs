use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::{DataError, Result};
use crate::financials::{FinancialPeriod, FinancialsBundle};
use crate::market::MarketQuote;

/// All rates & margins are decimals (e.g., `0.09` = 9.0% WACC, `0.025` = 2.5% terminal growth,
/// `0.22` = 22.0% target FCF margin, `[0.12, 0.11, 0.10, 0.09, 0.08]` = yearly revenue growth rates).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DcfAssumptions {
    pub revenue_growth_rates: Vec<f64>,
    pub target_fcf_margin: f64,
    pub wacc: f64,
    pub terminal_growth: f64,
    pub projection_years: u32,
    pub net_debt_override: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DcfProjectionYear {
    pub year: u32,
    pub fiscal_year: i32,
    pub revenue_growth: f64,
    pub projected_revenue: f64,
    pub fcf_margin: f64,
    pub projected_fcf: f64,
    pub discount_factor: f64,
    pub pv_of_fcf: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DcfResult {
    pub scenario: String,
    pub assumptions: DcfAssumptions,
    pub projections: Vec<DcfProjectionYear>,
    pub sum_pv_fcf: f64,
    pub terminal_value: f64,
    pub pv_terminal_value: f64,
    pub enterprise_value: f64,
    pub total_debt: f64,
    pub cash_and_equivalents: f64,
    pub net_debt: f64,
    pub equity_value: f64,
    pub shares_outstanding: f64,
    pub intrinsic_value_per_share: f64,
    pub current_price: f64,
    /// Percentage points (e.g., `15.4` = +15.4% upside vs current price).
    pub upside_pct: f64,
    /// Percentage points (`(intrinsic - price) / intrinsic * 100.0`).
    pub margin_of_safety_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensitivityMatrix {
    /// 5 WACC decimal values (`-2%`, `-1%`, `0`, `+1%`, `+2%` around base WACC)
    pub wacc_values: Vec<f64>,
    /// 5 terminal growth decimal values (`-1%`, `-0.5%`, `0`, `+0.5%`, `+1%` around base terminal growth)
    pub terminal_growth_values: Vec<f64>,
    /// `intrinsic_values[wacc_idx][tg_idx]` -> intrinsic share price (`None` if `wacc <= tg`)
    pub intrinsic_values: Vec<Vec<Option<f64>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultipleRange {
    pub metric: String,
    pub low_multiple: f64,
    pub mid_multiple: f64,
    pub high_multiple: f64,
    pub current_multiple: Option<f64>,
    pub low_price: Option<f64>,
    pub mid_price: Option<f64>,
    pub high_price: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiplesValuation {
    pub pe_valuation: MultipleRange,
    pub ev_ebitda_valuation: MultipleRange,
    pub p_fcf_valuation: MultipleRange,
    pub graham_number: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FootballFieldItem {
    pub label: String,
    pub low: f64,
    pub mid: Option<f64>,
    pub high: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValuationSummary {
    pub ticker: String,
    pub current_price: f64,
    pub shares_outstanding: f64,
    pub market_cap: f64,
    pub enterprise_value: f64,
    pub base_revenue: f64,
    pub base_fcf: f64,
    pub base_fcf_margin: f64,
    pub base_case: DcfResult,
    pub bull_case: DcfResult,
    pub bear_case: DcfResult,
    pub sensitivity: SensitivityMatrix,
    /// Decimal 5-year revenue/FCF CAGR implied by current market price (e.g., `0.115` = 11.5%).
    pub reverse_dcf_implied_growth: Option<f64>,
    pub multiples: MultiplesValuation,
    pub football_field: Vec<FootballFieldItem>,
    pub fifty_two_week_low: Option<f64>,
    pub fifty_two_week_high: Option<f64>,
    pub as_of: String,
}

#[derive(Debug, Clone)]
pub struct ValuationInputs {
    pub base_fiscal_year: i32,
    pub base_revenue: f64,
    pub base_fcf: f64,
    pub base_net_income: Option<f64>,
    pub base_ebitda: Option<f64>,
    pub base_eps: Option<f64>,
    pub base_equity: Option<f64>,
    pub total_debt: f64,
    pub cash_and_equivalents: f64,
    pub shares_outstanding: f64,
    pub current_price: f64,
}

pub fn extract_valuation_inputs(
    bundle: &FinancialsBundle,
    current_price: f64,
) -> Result<ValuationInputs> {
    if current_price <= 0.0 || !current_price.is_finite() {
        return Err(DataError::InvalidInput(
            "Current market price must be positive".into(),
        ));
    }

    let latest_ann = bundle.annual.last();
    let ref_period: &FinancialPeriod = bundle
        .ttm
        .as_ref()
        .filter(|t| t.revenue.unwrap_or(0.0) > 0.0 && t.shares_outstanding.unwrap_or(0.0) > 0.0)
        .or(latest_ann)
        .ok_or_else(|| {
            DataError::NotFound(format!(
                "No financial periods available for valuation of {}",
                bundle.ticker
            ))
        })?;

    let base_revenue = ref_period
        .revenue
        .filter(|&r| r > 0.0)
        .or_else(|| latest_ann.and_then(|a| a.revenue).filter(|&r| r > 0.0))
        .ok_or_else(|| DataError::Parse("Missing positive revenue for DCF".into()))?;

    let shares_outstanding = ref_period
        .shares_outstanding
        .filter(|&s| s > 0.0)
        .or_else(|| {
            latest_ann
                .and_then(|a| a.shares_outstanding)
                .filter(|&s| s > 0.0)
        })
        .ok_or_else(|| DataError::Parse("Missing shares outstanding for DCF".into()))?;

    let base_fcf = ref_period
        .free_cash_flow
        .or_else(|| latest_ann.and_then(|a| a.free_cash_flow))
        .unwrap_or(base_revenue * 0.12);

    let total_debt = ref_period
        .total_debt
        .or_else(|| latest_ann.and_then(|a| a.total_debt))
        .unwrap_or(0.0);
    let cash_and_equivalents = ref_period
        .cash_and_equivalents
        .or_else(|| latest_ann.and_then(|a| a.cash_and_equivalents))
        .unwrap_or(0.0);

    let base_net_income = ref_period
        .net_income
        .or_else(|| latest_ann.and_then(|a| a.net_income));
    let base_ebitda = ref_period
        .ebitda
        .or_else(|| latest_ann.and_then(|a| a.ebitda));
    let base_eps = ref_period
        .eps_diluted
        .or_else(|| base_net_income.map(|ni| ni / shares_outstanding));
    let base_equity = ref_period
        .stockholders_equity
        .or_else(|| latest_ann.and_then(|a| a.stockholders_equity));

    Ok(ValuationInputs {
        base_fiscal_year: ref_period.fiscal_year,
        base_revenue,
        base_fcf,
        base_net_income,
        base_ebitda,
        base_eps,
        base_equity,
        total_debt,
        cash_and_equivalents,
        shares_outstanding,
        current_price,
    })
}

/// Auto-derives Base, Bull, and Bear DCF assumptions from historical financial performance.
pub fn derive_scenario_assumptions(
    bundle: &FinancialsBundle,
    inputs: &ValuationInputs,
) -> (DcfAssumptions, DcfAssumptions, DcfAssumptions) {
    // Blend 3Y CAGR, 5Y CAGR, and 1Y growth for a durable forward growth estimate
    let growth_samples: Vec<f64> = [
        bundle.growth.revenue.cagr_3y,
        bundle.growth.revenue.cagr_5y,
        bundle.growth.revenue.cagr_1y,
    ]
    .into_iter()
    .flatten()
    .filter(|g| g.is_finite())
    .collect();

    let raw_growth = if growth_samples.is_empty() {
        0.08
    } else {
        growth_samples.iter().sum::<f64>() / growth_samples.len() as f64
    };
    let start_growth = raw_growth.clamp(0.04, 0.22);
    let end_growth = (start_growth * 0.65).clamp(0.03, 0.14);

    let years = 5u32;
    let base_growth_rates: Vec<f64> = (0..years)
        .map(|i| {
            let t = i as f64 / (years - 1) as f64;
            round4(start_growth + (end_growth - start_growth) * t)
        })
        .collect();

    // Normalized FCF margin: use median of recent 3 annual FCF margins (falling back to TTM / operating margin proxy)
    let mut recent_fcf_margins: Vec<f64> = bundle
        .annual
        .iter()
        .rev()
        .take(3)
        .filter_map(|p| match (p.free_cash_flow, p.revenue) {
            (Some(fcf), Some(rev)) if rev > 0.0 && fcf > 0.0 => Some(fcf / rev),
            _ => None,
        })
        .collect();
    if recent_fcf_margins.is_empty() && inputs.base_revenue > 0.0 && inputs.base_fcf > 0.0 {
        recent_fcf_margins.push(inputs.base_fcf / inputs.base_revenue);
    }
    let normalized_fcf_margin = if let Some(med) = median(&recent_fcf_margins) {
        med.clamp(0.05, 0.40)
    } else {
        // Fallback from operating margin * 0.7 if company is in a temporary CapEx spike
        let op_m = bundle
            .annual_ratios
            .last()
            .and_then(|r| r.operating_margin)
            .unwrap_or(0.18);
        (op_m * 0.70).clamp(0.06, 0.35)
    };

    // Derive sensible WACC (8.5% - 10.0%) based on market cap & leverage
    let market_cap = inputs.current_price * inputs.shares_outstanding;
    let debt_to_mc = if market_cap > 0.0 {
        inputs.total_debt / market_cap
    } else {
        0.2
    };
    let base_wacc: f64 = if market_cap >= 200_000_000_000.0 && debt_to_mc < 0.25 {
        0.0875
    } else if debt_to_mc > 0.60 {
        0.0975
    } else {
        0.0925
    };
    let base_tg = 0.0275;

    let base = DcfAssumptions {
        revenue_growth_rates: base_growth_rates.clone(),
        target_fcf_margin: round4(normalized_fcf_margin),
        wacc: base_wacc,
        terminal_growth: base_tg,
        projection_years: years,
        net_debt_override: None,
    };

    let bull = DcfAssumptions {
        revenue_growth_rates: base_growth_rates
            .iter()
            .map(|&g| round4((g + 0.03).clamp(0.03, 0.30)))
            .collect(),
        target_fcf_margin: round4((normalized_fcf_margin + 0.025).clamp(0.06, 0.48)),
        wacc: round4((base_wacc - 0.005).clamp(0.075, 0.11)),
        terminal_growth: 0.03,
        projection_years: years,
        net_debt_override: None,
    };

    let bear = DcfAssumptions {
        revenue_growth_rates: base_growth_rates
            .iter()
            .map(|&g| round4((g - 0.035).clamp(0.01, 0.20)))
            .collect(),
        target_fcf_margin: round4((normalized_fcf_margin - 0.03).clamp(0.03, 0.40)),
        wacc: round4((base_wacc + 0.010).clamp(0.08, 0.13)),
        terminal_growth: 0.02,
        projection_years: years,
        net_debt_override: None,
    };

    (base, bull, bear)
}

/// Runs a deterministic multi-year Discounted Cash Flow (DCF) valuation.
pub fn run_dcf(
    scenario: &str,
    inputs: &ValuationInputs,
    assumptions: &DcfAssumptions,
) -> Result<DcfResult> {
    let years = assumptions.projection_years.clamp(1, 15);
    if assumptions.wacc <= assumptions.terminal_growth + 0.001 {
        return Err(DataError::InvalidInput(format!(
            "WACC ({:.2}%) must exceed terminal growth rate ({:.2}%)",
            assumptions.wacc * 100.0,
            assumptions.terminal_growth * 100.0
        )));
    }
    if inputs.shares_outstanding <= 0.0 {
        return Err(DataError::InvalidInput(
            "Shares outstanding must be positive".into(),
        ));
    }

    let default_g = assumptions
        .revenue_growth_rates
        .last()
        .copied()
        .unwrap_or(0.06);

    let mut projections = Vec::with_capacity(years as usize);
    let mut prev_rev = inputs.base_revenue;
    let mut sum_pv_fcf = 0.0;

    for yr in 1..=years {
        let g = assumptions
            .revenue_growth_rates
            .get((yr - 1) as usize)
            .copied()
            .unwrap_or(default_g);
        let projected_revenue = prev_rev * (1.0 + g);
        let fcf_margin = assumptions.target_fcf_margin;
        let projected_fcf = projected_revenue * fcf_margin;
        let discount_factor = 1.0 / (1.0 + assumptions.wacc).powi(yr as i32);
        let pv_of_fcf = projected_fcf * discount_factor;

        sum_pv_fcf += pv_of_fcf;
        projections.push(DcfProjectionYear {
            year: yr,
            fiscal_year: inputs.base_fiscal_year + yr as i32,
            revenue_growth: g,
            projected_revenue,
            fcf_margin,
            projected_fcf,
            discount_factor,
            pv_of_fcf,
        });
        prev_rev = projected_revenue;
    }

    let final_fcf = projections.last().map(|p| p.projected_fcf).unwrap_or(0.0);
    let terminal_value =
        (final_fcf * (1.0 + assumptions.terminal_growth)) / (assumptions.wacc - assumptions.terminal_growth);
    let pv_terminal_value =
        terminal_value / (1.0 + assumptions.wacc).powi(years as i32);

    let enterprise_value = sum_pv_fcf + pv_terminal_value;
    let net_debt = assumptions
        .net_debt_override
        .unwrap_or(inputs.total_debt - inputs.cash_and_equivalents);
    // Equity Value = EV - Total Debt + Cash = EV - Net Debt
    let equity_value = enterprise_value - net_debt;
    let intrinsic_value_per_share = (equity_value / inputs.shares_outstanding).max(0.0);

    let upside_pct = if inputs.current_price > 0.0 {
        ((intrinsic_value_per_share - inputs.current_price) / inputs.current_price) * 100.0
    } else {
        0.0
    };
    let margin_of_safety_pct = if intrinsic_value_per_share > 0.0 {
        ((intrinsic_value_per_share - inputs.current_price) / intrinsic_value_per_share) * 100.0
    } else {
        -100.0
    };

    Ok(DcfResult {
        scenario: scenario.to_string(),
        assumptions: assumptions.clone(),
        projections,
        sum_pv_fcf,
        terminal_value,
        pv_terminal_value,
        enterprise_value,
        total_debt: inputs.total_debt,
        cash_and_equivalents: inputs.cash_and_equivalents,
        net_debt,
        equity_value,
        shares_outstanding: inputs.shares_outstanding,
        intrinsic_value_per_share,
        current_price: inputs.current_price,
        upside_pct,
        margin_of_safety_pct,
    })
}

/// Builds a 5x5 Sensitivity Matrix across WACC (-2%, -1%, 0, +1%, +2%) x Terminal Growth (-1%, -0.5%, 0, +0.5%, +1%).
pub fn compute_sensitivity_matrix(
    inputs: &ValuationInputs,
    base: &DcfAssumptions,
) -> SensitivityMatrix {
    let wacc_deltas = [-0.02, -0.01, 0.0, 0.01, 0.02];
    let tg_deltas = [-0.01, -0.005, 0.0, 0.005, 0.01];

    let wacc_values: Vec<f64> = wacc_deltas
        .iter()
        .map(|d| round4((base.wacc + d).max(0.04)))
        .collect();
    let terminal_growth_values: Vec<f64> = tg_deltas
        .iter()
        .map(|d| round4((base.terminal_growth + d).max(0.005)))
        .collect();

    let mut intrinsic_values = Vec::with_capacity(5);
    for &w in &wacc_values {
        let mut row = Vec::with_capacity(5);
        for &tg in &terminal_growth_values {
            if w <= tg + 0.002 {
                row.push(None);
            } else {
                let mut a = base.clone();
                a.wacc = w;
                a.terminal_growth = tg;
                row.push(run_dcf("grid", inputs, &a).ok().map(|r| r.intrinsic_value_per_share));
            }
        }
        intrinsic_values.push(row);
    }

    SensitivityMatrix {
        wacc_values,
        terminal_growth_values,
        intrinsic_values,
    }
}

/// Binary searches for the constant 5-year revenue/FCF CAGR implied by `inputs.current_price`.
pub fn reverse_dcf_implied_growth(
    inputs: &ValuationInputs,
    base: &DcfAssumptions,
) -> Option<f64> {
    if inputs.current_price <= 0.0 || base.target_fcf_margin <= 0.0 {
        return None;
    }

    let eval = |g: f64| -> Option<f64> {
        let mut a = base.clone();
        let n = a.projection_years.clamp(1, 15) as usize;
        a.revenue_growth_rates = vec![g; n];
        run_dcf("reverse", inputs, &a)
            .ok()
            .map(|r| r.intrinsic_value_per_share)
    };

    let mut lo = -0.25_f64;
    let mut hi = 0.65_f64;
    let v_lo = eval(lo)?;
    let v_hi = eval(hi)?;

    if inputs.current_price < v_lo || inputs.current_price > v_hi {
        return None;
    }

    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        let v_mid = eval(mid)?;
        if v_mid < inputs.current_price {
            lo = mid;
        } else {
            hi = mid;
        }
    }

    Some(round4(0.5 * (lo + hi)))
}

/// Computes implied share prices from historical/peer P/E, EV/EBITDA, and P/FCF ranges + Graham Number.
pub fn compute_multiples_valuation(
    bundle: &FinancialsBundle,
    inputs: &ValuationInputs,
) -> MultiplesValuation {
    let market_cap = inputs.current_price * inputs.shares_outstanding;
    let ev = market_cap + inputs.total_debt - inputs.cash_and_equivalents;

    // Gather historical multiples from annual_ratios
    let hist_pe: Vec<f64> = bundle
        .annual_ratios
        .iter()
        .filter_map(|r| r.pe_ratio)
        .filter(|&v| v > 5.0 && v < 80.0)
        .collect();
    let hist_ev_ebitda: Vec<f64> = bundle
        .annual_ratios
        .iter()
        .filter_map(|r| r.ev_to_ebitda)
        .filter(|&v| v > 3.0 && v < 50.0)
        .collect();
    let hist_p_fcf: Vec<f64> = bundle
        .annual_ratios
        .iter()
        .filter_map(|r| r.price_to_fcf)
        .filter(|&v| v > 5.0 && v < 80.0)
        .collect();

    let (pe_low, pe_mid, pe_high) = build_multiple_band(&hist_pe, (18.0, 23.0, 28.0));
    let (eb_low, eb_mid, eb_high) = build_multiple_band(&hist_ev_ebitda, (12.0, 16.0, 20.0));
    let (fcf_low, fcf_mid, fcf_high) = build_multiple_band(&hist_p_fcf, (18.0, 24.0, 30.0));

    let current_pe = inputs
        .base_net_income
        .filter(|&ni| ni > 0.0)
        .map(|ni| market_cap / ni);
    let current_ev_ebitda = inputs
        .base_ebitda
        .filter(|&eb| eb > 0.0 && ev > 0.0)
        .map(|eb| ev / eb);
    let current_p_fcf = if inputs.base_fcf > 0.0 {
        Some(market_cap / inputs.base_fcf)
    } else {
        None
    };

    let eps = inputs.base_eps.filter(|&e| e > 0.0);
    let pe_valuation = MultipleRange {
        metric: "P/E".to_string(),
        low_multiple: round2(pe_low),
        mid_multiple: round2(pe_mid),
        high_multiple: round2(pe_high),
        current_multiple: current_pe.map(round2),
        low_price: eps.map(|e| round2(e * pe_low)),
        mid_price: eps.map(|e| round2(e * pe_mid)),
        high_price: eps.map(|e| round2(e * pe_high)),
    };

    let net_debt = inputs.total_debt - inputs.cash_and_equivalents;
    let ev_ebitda_price = |mult: f64| -> Option<f64> {
        let eb = inputs.base_ebitda.filter(|&v| v > 0.0)?;
        let implied_eq = (eb * mult) - net_debt;
        Some(round2((implied_eq / inputs.shares_outstanding).max(0.0)))
    };
    let ev_ebitda_valuation = MultipleRange {
        metric: "EV/EBITDA".to_string(),
        low_multiple: round2(eb_low),
        mid_multiple: round2(eb_mid),
        high_multiple: round2(eb_high),
        current_multiple: current_ev_ebitda.map(round2),
        low_price: ev_ebitda_price(eb_low),
        mid_price: ev_ebitda_price(eb_mid),
        high_price: ev_ebitda_price(eb_high),
    };

    // For P/FCF implied price, use normalized FCF if current FCF is temporarily depressed by CapEx cycle
    let fcf_per_share = if inputs.base_fcf > 0.0 {
        Some(inputs.base_fcf / inputs.shares_outstanding)
    } else {
        bundle
            .annual
            .last()
            .and_then(|a| a.free_cash_flow)
            .filter(|&f| f > 0.0)
            .map(|f| f / inputs.shares_outstanding)
    };
    let p_fcf_valuation = MultipleRange {
        metric: "P/FCF".to_string(),
        low_multiple: round2(fcf_low),
        mid_multiple: round2(fcf_mid),
        high_multiple: round2(fcf_high),
        current_multiple: current_p_fcf.map(round2),
        low_price: fcf_per_share.map(|f| round2(f * fcf_low)),
        mid_price: fcf_per_share.map(|f| round2(f * fcf_mid)),
        high_price: fcf_per_share.map(|f| round2(f * fcf_high)),
    };

    let bvps = inputs
        .base_equity
        .filter(|&eq| eq > 0.0)
        .map(|eq| eq / inputs.shares_outstanding);
    let graham_number = match (eps, bvps) {
        (Some(e), Some(b)) if e > 0.0 && b > 0.0 => Some(round2((22.5 * e * b).sqrt())),
        _ => None,
    };

    MultiplesValuation {
        pe_valuation,
        ev_ebitda_valuation,
        p_fcf_valuation,
        graham_number,
    }
}

/// Computes the complete `ValuationSummary` (Base/Bull/Bear DCF, 5x5 Sensitivity, Reverse DCF, Multiples, Football Field).
pub fn compute_valuation_summary(
    bundle: &FinancialsBundle,
    quote: &MarketQuote,
) -> Result<ValuationSummary> {
    let inputs = extract_valuation_inputs(bundle, quote.price)?;
    let (base_a, bull_a, bear_a) = derive_scenario_assumptions(bundle, &inputs);

    let base_case = run_dcf("base", &inputs, &base_a)?;
    let bull_case = run_dcf("bull", &inputs, &bull_a)?;
    let bear_case = run_dcf("bear", &inputs, &bear_a)?;
    let sensitivity = compute_sensitivity_matrix(&inputs, &base_a);
    let reverse_dcf = reverse_dcf_implied_growth(&inputs, &base_a);
    let multiples = compute_multiples_valuation(bundle, &inputs);

    let market_cap = quote.price * inputs.shares_outstanding;
    let enterprise_value = market_cap + inputs.total_debt - inputs.cash_and_equivalents;
    let base_fcf_margin = if inputs.base_revenue > 0.0 {
        inputs.base_fcf / inputs.base_revenue
    } else {
        0.0
    };

    let mut football_field = Vec::new();
    football_field.push(FootballFieldItem {
        label: "DCF (Bear – Base – Bull)".to_string(),
        low: round2(bear_case.intrinsic_value_per_share.min(bull_case.intrinsic_value_per_share)),
        mid: Some(round2(base_case.intrinsic_value_per_share)),
        high: round2(bull_case.intrinsic_value_per_share.max(bear_case.intrinsic_value_per_share)),
    });
    if let (Some(lo), Some(hi)) = (multiples.pe_valuation.low_price, multiples.pe_valuation.high_price) {
        football_field.push(FootballFieldItem {
            label: "P/E Multiples".to_string(),
            low: lo,
            mid: multiples.pe_valuation.mid_price,
            high: hi,
        });
    }
    if let (Some(lo), Some(hi)) = (
        multiples.ev_ebitda_valuation.low_price,
        multiples.ev_ebitda_valuation.high_price,
    ) {
        football_field.push(FootballFieldItem {
            label: "EV/EBITDA Multiples".to_string(),
            low: lo,
            mid: multiples.ev_ebitda_valuation.mid_price,
            high: hi,
        });
    }
    if let (Some(lo), Some(hi)) = (
        multiples.p_fcf_valuation.low_price,
        multiples.p_fcf_valuation.high_price,
    ) {
        football_field.push(FootballFieldItem {
            label: "P/FCF Multiples".to_string(),
            low: lo,
            mid: multiples.p_fcf_valuation.mid_price,
            high: hi,
        });
    }
    if let (Some(lo), Some(hi)) = (quote.fifty_two_week_low, quote.fifty_two_week_high) {
        football_field.push(FootballFieldItem {
            label: "52-Week Trading Range".to_string(),
            low: round2(lo),
            mid: Some(round2(quote.price)),
            high: round2(hi),
        });
    }

    Ok(ValuationSummary {
        ticker: bundle.ticker.clone(),
        current_price: quote.price,
        shares_outstanding: inputs.shares_outstanding,
        market_cap,
        enterprise_value,
        base_revenue: inputs.base_revenue,
        base_fcf: inputs.base_fcf,
        base_fcf_margin,
        base_case,
        bull_case,
        bear_case,
        sensitivity,
        reverse_dcf_implied_growth: reverse_dcf,
        multiples,
        football_field,
        fifty_two_week_low: quote.fifty_two_week_low,
        fifty_two_week_high: quote.fifty_two_week_high,
        as_of: Utc::now().to_rfc3339(),
    })
}

fn build_multiple_band(history: &[f64], defaults: (f64, f64, f64)) -> (f64, f64, f64) {
    if history.len() >= 2 {
        let med = median(history).unwrap_or(defaults.1);
        let lo = (med * 0.80).max(5.0);
        let hi = med * 1.20;
        (lo, med, hi)
    } else if history.len() == 1 {
        let mid = 0.5 * (history[0] + defaults.1);
        ((mid * 0.80).max(5.0), mid, mid * 1.20)
    } else {
        defaults
    }
}

fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        Some(sorted[mid])
    } else {
        Some(0.5 * (sorted[mid - 1] + sorted[mid]))
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}
