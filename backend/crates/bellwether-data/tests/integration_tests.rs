use bellwether_data::{
    compute_multiples_valuation, compute_sensitivity_matrix, compute_single_ratio,
    financials::{cagr, compute_growth_metrics},
    news::parse_rss_items,
    reverse_dcf_implied_growth, run_dcf,
    sec::strip_html_to_text,
    DataClient, DcfAssumptions, FinancialPeriod, FinancialsBundle, GrowthMetrics, ValuationInputs,
};

fn sample_period(year: i32, rev: f64, ni: f64, ocf: f64, capex: f64) -> FinancialPeriod {
    let cor = rev * 0.42;
    let gp = rev - cor;
    let oi = rev * 0.30;
    let fcf = ocf - capex;
    FinancialPeriod {
        period_end: format!("{year}-12-31"),
        fiscal_year: year,
        fiscal_period: "FY".to_string(),
        revenue: Some(rev),
        cost_of_revenue: Some(cor),
        gross_profit: Some(gp),
        operating_income: Some(oi),
        net_income: Some(ni),
        eps_diluted: Some(ni / 10_000_000_000.0),
        operating_cash_flow: Some(ocf),
        capex: Some(capex),
        free_cash_flow: Some(fcf),
        ebitda: Some(oi + 15_000_000_000.0),
        cash_and_equivalents: Some(100_000_000_000.0),
        total_debt: Some(25_000_000_000.0),
        total_assets: Some(400_000_000_000.0),
        total_liabilities: Some(120_000_000_000.0),
        stockholders_equity: Some(280_000_000_000.0),
        current_assets: Some(160_000_000_000.0),
        current_liabilities: Some(80_000_000_000.0),
        interest_expense: Some(500_000_000.0),
        shares_outstanding: Some(10_000_000_000.0),
    }
}

#[test]
fn test_ratios_and_cagr_math() {
    let p1 = sample_period(2020, 200e9, 40e9, 60e9, 20e9);
    let p2 = sample_period(2021, 240e9, 55e9, 75e9, 25e9);
    let p3 = sample_period(2022, 280e9, 65e9, 85e9, 25e9);
    let p4 = sample_period(2023, 307e9, 73e9, 101e9, 32e9);
    let p5 = sample_period(2024, 350e9, 100e9, 125e9, 52e9);
    let p6 = sample_period(2025, 400e9, 115e9, 145e9, 60e9);

    let ratios = compute_single_ratio(&p6, Some(&p5), true, Some(200.0));
    assert!((ratios.gross_margin.unwrap() - 0.58).abs() < 1e-6);
    assert!((ratios.operating_margin.unwrap() - 0.30).abs() < 1e-6);
    assert!((ratios.net_margin.unwrap() - 0.2875).abs() < 1e-6);
    assert!((ratios.fcf_margin.unwrap() - 0.2125).abs() < 1e-6);
    assert!((ratios.current_ratio.unwrap() - 2.0).abs() < 1e-6);
    assert!((ratios.debt_to_equity.unwrap() - (25.0 / 280.0)).abs() < 1e-6);
    assert!((ratios.pe_ratio.unwrap() - (2000e9 / 115e9)).abs() < 1e-4);
    assert!((ratios.revenue_yoy.unwrap() - (50.0 / 350.0)).abs() < 1e-6);

    let growth = compute_growth_metrics(&[p1, p2, p3, p4, p5, p6]);
    let expected_5y = (400.0_f64 / 200.0).powf(1.0 / 5.0) - 1.0;
    assert!((growth.revenue.cagr_5y.unwrap() - expected_5y).abs() < 1e-6);
    assert!(cagr(-10.0, 20.0, 3.0).is_none());
}

#[test]
fn test_dcf_sensitivity_and_reverse_dcf_consistency() {
    let inputs = ValuationInputs {
        base_fiscal_year: 2025,
        base_revenue: 350_000_000_000.0,
        base_fcf: 77_000_000_000.0,
        base_net_income: Some(100_000_000_000.0),
        base_ebitda: Some(125_000_000_000.0),
        base_eps: Some(8.20),
        base_equity: Some(325_000_000_000.0),
        total_debt: 25_000_000_000.0,
        cash_and_equivalents: 95_000_000_000.0,
        shares_outstanding: 12_200_000_000.0,
        current_price: 185.0,
    };

    let assumptions = DcfAssumptions {
        revenue_growth_rates: vec![0.10; 5],
        target_fcf_margin: 0.22,
        wacc: 0.09,
        terminal_growth: 0.025,
        projection_years: 5,
        net_debt_override: None,
    };

    let res = run_dcf("base", &inputs, &assumptions).expect("DCF should succeed");
    assert_eq!(res.projections.len(), 5);
    assert!(res.enterprise_value > 0.0);
    // Net cash company -> equity value > enterprise value
    assert!(res.equity_value > res.enterprise_value);
    assert!((res.equity_value - (res.enterprise_value - res.net_debt)).abs() < 1.0);
    assert!(res.intrinsic_value_per_share > 100.0 && res.intrinsic_value_per_share < 300.0);

    // Reverse DCF check: if current price == DCF intrinsic value, implied growth must equal 0.10!
    let mut exact_inputs = inputs.clone();
    exact_inputs.current_price = res.intrinsic_value_per_share;
    let implied_g = reverse_dcf_implied_growth(&exact_inputs, &assumptions)
        .expect("Reverse DCF should converge");
    assert!(
        (implied_g - 0.10).abs() < 0.001,
        "Expected implied growth ~0.10, got {implied_g}"
    );

    // Sensitivity matrix checks: 5x5, strictly decreases with higher WACC, strictly increases with higher terminal growth
    let sens = compute_sensitivity_matrix(&inputs, &assumptions);
    assert_eq!(sens.wacc_values.len(), 5);
    assert_eq!(sens.terminal_growth_values.len(), 5);
    assert_eq!(sens.intrinsic_values.len(), 5);
    let center = sens.intrinsic_values[2][2].unwrap();
    assert!((center - res.intrinsic_value_per_share).abs() < 0.05);
    assert!(sens.intrinsic_values[0][2].unwrap() > sens.intrinsic_values[4][2].unwrap());
    assert!(sens.intrinsic_values[2][4].unwrap() > sens.intrinsic_values[2][0].unwrap());

    // Multiples + Graham number check
    let bundle = FinancialsBundle {
        ticker: "TEST".into(),
        cik: "0000000001".into(),
        company_name: "Test Corp".into(),
        annual: vec![sample_period(2025, 350e9, 100e9, 125e9, 48e9)],
        quarterly: vec![],
        annual_ratios: vec![],
        quarterly_ratios: vec![],
        ttm: None,
        ttm_ratios: None,
        growth: GrowthMetrics::default(),
        as_of: "2026-01-01T00:00:00Z".into(),
    };
    let mult = compute_multiples_valuation(&bundle, &inputs);
    assert!(mult.graham_number.unwrap() > 0.0);
    assert!(mult.pe_valuation.mid_price.unwrap() > 0.0);
    assert!(mult.ev_ebitda_valuation.mid_price.unwrap() > 0.0);
    assert!(mult.p_fcf_valuation.mid_price.unwrap() > 0.0);
}

#[test]
fn test_html_strip_and_rss_parse() {
    let html = "<html><head><style>body{color:red}</style></head><body><ix:hidden>2025-12-31</ix:hidden><div><p>Item 1. Business &amp; Overview</p><p>Alphabet&#8217;s mission.</p></div></body></html>";
    let text = strip_html_to_text(html);
    assert!(text.contains("Item 1. Business & Overview"));
    assert!(text.contains("Alphabet's mission."));
    assert!(!text.contains("color:red"));
    assert!(!text.contains("2025-12-31"));

    let rss = r#"<?xml version="1.0" encoding="UTF-8"?>
    <rss version="2.0"><channel>
      <item>
        <title>Alphabet Cloud Revenue Surges - Reuters</title>
        <link>https://example.com/news/1</link>
        <pubDate>Mon, 30 Nov 2026 14:30:00 GMT</pubDate>
        <description>&lt;p&gt;Strong AI demand boosted Google Cloud.&lt;/p&gt;</description>
      </item>
    </channel></rss>"#;
    let items = parse_rss_items(rss, "Google News");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Alphabet Cloud Revenue Surges");
    assert_eq!(items[0].source, "Reuters");
    assert!(items[0].published_at.starts_with("2026-11-30T14:30:00"));
    assert_eq!(
        items[0].snippet.as_deref(),
        Some("Strong AI demand boosted Google Cloud.")
    );
}

#[test]
fn test_decode_html_entities_linear_on_bare_ampersands() {
    // Regression test: thousands of bare '&' without ';' must remain linear-time (no O(N^2) scan)
    let input = "A & B ".repeat(50_000);
    let started = std::time::Instant::now();
    let out = bellwether_data::sec::decode_html_entities(&input);
    assert_eq!(out.len(), input.len());
    assert!(
        started.elapsed().as_millis() < 500,
        "decode_html_entities took too long: {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn test_live_googl_end_to_end() {
    let client = DataClient::new(None).expect("DataClient init");

    // 1. Ticker search & resolution
    let search = client.search_tickers("GOOG", 5).await.expect("search_tickers");
    assert!(
        search.iter().any(|t| t.ticker == "GOOGL" && t.cik == "0001652044"),
        "GOOGL should appear in search results: {search:?}"
    );
    let resolved = client.resolve_ticker("googl").await.expect("resolve_ticker");
    assert_eq!(resolved.cik, "0001652044");

    // 2. Full bundle: Overview + Financials + Valuation
    let full = client
        .fetch_full_bundle("GOOGL")
        .await
        .expect("fetch_full_bundle GOOGL");

    println!(
        "GOOGL Overview: {} ({}), price=${:.2} ({:+.2}%), mcap=${:.1}B, source={}",
        full.overview.company_name,
        full.overview.cik,
        full.overview.quote.price,
        full.overview.quote.change_pct.unwrap_or(0.0),
        full.overview.market_cap.unwrap_or(0.0) / 1e9,
        full.overview.quote.source,
    );

    assert!(full.overview.company_name.to_lowercase().contains("alphabet"));
    assert!(full.overview.quote.price > 50.0);
    assert!(full.overview.daily_1y.len() >= 150, "Expected >=150 daily bars");
    assert!(full.overview.weekly_5y.len() >= 200, "Expected >=200 weekly bars");
    assert!(!full.overview.recent_filings.is_empty());

    // Financials checks
    assert!(
        full.financials.annual.len() >= 6,
        "Expected multi-year annual data, got {}",
        full.financials.annual.len()
    );
    assert!(
        full.financials.quarterly.len() >= 12,
        "Expected >=12 quarters, got {}",
        full.financials.quarterly.len()
    );

    for p in &full.financials.annual {
        println!(
            "  FY{} ({}): rev=${:.1}B, opinc=${:.1}B, ni=${:.1}B, ocf=${:.1}B, capex=${:.1}B, fcf=${:.1}B, cash=${:.1}B, debt=${:.1}B, shares={:.2}B",
            p.fiscal_year,
            p.period_end,
            p.revenue.unwrap_or(0.0) / 1e9,
            p.operating_income.unwrap_or(0.0) / 1e9,
            p.net_income.unwrap_or(0.0) / 1e9,
            p.operating_cash_flow.unwrap_or(0.0) / 1e9,
            p.capex.unwrap_or(0.0) / 1e9,
            p.free_cash_flow.unwrap_or(0.0) / 1e9,
            p.cash_and_equivalents.unwrap_or(0.0) / 1e9,
            p.total_debt.unwrap_or(0.0) / 1e9,
            p.shares_outstanding.unwrap_or(0.0) / 1e9,
        );
    }

    let latest_fy = full.financials.annual.last().unwrap();
    let rev_b = latest_fy.revenue.expect("latest FY revenue") / 1e9;
    let ni_b = latest_fy.net_income.expect("latest FY net income") / 1e9;
    let fcf_b = latest_fy.free_cash_flow.expect("latest FY FCF") / 1e9;
    let shares_b = latest_fy.shares_outstanding.expect("latest FY shares") / 1e9;
    assert!(rev_b > 300.0, "Alphabet FY revenue should exceed $300B, got {rev_b:.1}B");
    assert!(ni_b > 65.0, "Alphabet FY net income should exceed $65B, got {ni_b:.1}B");
    assert!(fcf_b > 50.0, "Alphabet FY FCF should exceed $50B, got {fcf_b:.1}B");
    assert!(shares_b > 10.0 && shares_b < 16.0, "Alphabet shares should be ~12B, got {shares_b:.2}B");

    let latest_ratio = full.financials.annual_ratios.last().unwrap();
    println!(
        "  Latest FY Ratios: GM={:.1}%, OM={:.1}%, NM={:.1}%, ROE={:.1}%, ROIC={:.1}%, P/E={:?}, EV/EBITDA={:?}",
        latest_ratio.gross_margin.unwrap_or(0.0) * 100.0,
        latest_ratio.operating_margin.unwrap_or(0.0) * 100.0,
        latest_ratio.net_margin.unwrap_or(0.0) * 100.0,
        latest_ratio.roe.unwrap_or(0.0) * 100.0,
        latest_ratio.roic.unwrap_or(0.0) * 100.0,
        latest_ratio.pe_ratio,
        latest_ratio.ev_to_ebitda,
    );
    assert!(latest_ratio.gross_margin.unwrap() > 0.50);
    assert!(latest_ratio.operating_margin.unwrap() > 0.25);
    assert!(latest_ratio.roe.unwrap() > 0.15);

    // Valuation checks
    println!(
        "  Valuation: current=${:.2}, Bear=${:.2}, Base=${:.2} ({:+.1}%), Bull=${:.2}, ReverseDCF={:?}, Graham={:?}",
        full.valuation.current_price,
        full.valuation.bear_case.intrinsic_value_per_share,
        full.valuation.base_case.intrinsic_value_per_share,
        full.valuation.base_case.upside_pct,
        full.valuation.bull_case.intrinsic_value_per_share,
        full.valuation.reverse_dcf_implied_growth,
        full.valuation.multiples.graham_number,
    );
    assert!(full.valuation.bear_case.intrinsic_value_per_share > 0.0);
    assert!(
        full.valuation.bull_case.intrinsic_value_per_share
            > full.valuation.base_case.intrinsic_value_per_share
    );
    assert!(
        full.valuation.base_case.intrinsic_value_per_share
            > full.valuation.bear_case.intrinsic_value_per_share
    );
    assert_eq!(full.valuation.sensitivity.intrinsic_values.len(), 5);

    // 3. SEC 10-K / 10-Q filing excerpts
    let excerpts = client
        .fetch_filing_excerpts("GOOGL")
        .await
        .expect("fetch_filing_excerpts");
    let k10 = excerpts.latest_10k.as_ref().expect("10-K excerpt should exist");
    println!(
        "  10-K ({}): business={} chars, risk={} chars, mda={} chars, total={} chars",
        k10.filing_date,
        k10.business.as_ref().map(|s| s.len()).unwrap_or(0),
        k10.risk_factors.as_ref().map(|s| s.len()).unwrap_or(0),
        k10.mda.as_ref().map(|s| s.len()).unwrap_or(0),
        k10.full_excerpt.len(),
    );
    assert!(k10.business.as_deref().unwrap_or("").len() > 1000);
    assert!(k10.risk_factors.as_deref().unwrap_or("").len() > 1000);
    assert!(k10.mda.as_deref().unwrap_or("").len() > 1000);
    assert!(k10.full_excerpt.len() > 5000);

    // 4. Public News + SEC 8-K
    let news = client
        .fetch_raw_news("GOOGL", Some("Alphabet Inc."))
        .await
        .expect("fetch_raw_news");
    println!("  Fetched {} deduplicated news/8-K items for GOOGL", news.len());
    for item in news.iter().take(5) {
        println!("    [{}] {} ({}) - {}", item.item_type, item.title, item.source, item.published_at);
    }
    assert!(news.len() >= 5, "Expected >=5 news/8-K items for GOOGL");
}

#[tokio::test]
async fn test_live_visa_multiclass_shares_end_to_end() {
    // Regression test for Visa (V, CIK 0001403161): multi-class share counts are dimensional in XBRL
    // and omitted from SEC companyfacts, so DataClient must backfill shares via MarketCap/EntityPublicFloat.
    let client = DataClient::new(None).expect("DataClient init");
    let full = client
        .fetch_full_bundle("V")
        .await
        .expect("fetch_full_bundle V should succeed");

    println!(
        "V Overview: {} ({}), price=${:.2}, mcap=${:.1}B, shares={:.2}B, P/E={:?}, EV/EBITDA={:?}",
        full.overview.company_name,
        full.overview.cik,
        full.overview.quote.price,
        full.overview.market_cap.unwrap_or(0.0) / 1e9,
        full.overview.shares_outstanding.unwrap_or(0.0) / 1e9,
        full.overview.pe_ratio,
        full.overview.ev_to_ebitda,
    );

    assert_eq!(full.overview.cik, "0001403161");
    assert!(full.overview.company_name.to_lowercase().contains("visa"));
    let shares_b = full.overview.shares_outstanding.expect("V shares") / 1e9;
    assert!(
        shares_b > 1.2 && shares_b < 2.8,
        "Expected Visa shares ~1.8B, got {shares_b:.2}B"
    );

    let latest_fy = full.financials.annual.last().expect("V annual");
    let rev_b = latest_fy.revenue.expect("V revenue") / 1e9;
    let ni_b = latest_fy.net_income.expect("V net income") / 1e9;
    let fcf_b = latest_fy.free_cash_flow.expect("V FCF") / 1e9;
    println!(
        "  V FY{}: rev=${:.2}B, ni=${:.2}B, fcf=${:.2}B, eq=${:.2}B, DCF Bear=${:.2} / Base=${:.2} / Bull=${:.2}",
        latest_fy.fiscal_year,
        rev_b,
        ni_b,
        fcf_b,
        latest_fy.stockholders_equity.unwrap_or(0.0) / 1e9,
        full.valuation.bear_case.intrinsic_value_per_share,
        full.valuation.base_case.intrinsic_value_per_share,
        full.valuation.bull_case.intrinsic_value_per_share,
    );

    assert!(rev_b > 35.0, "Visa revenue should exceed $35B, got {rev_b:.2}B");
    assert!(ni_b > 18.0, "Visa net income should exceed $18B, got {ni_b:.2}B");
    assert!(fcf_b > 15.0, "Visa FCF should exceed $15B, got {fcf_b:.2}B");
    assert!(full.valuation.bear_case.intrinsic_value_per_share > 0.0);
    assert!(
        full.valuation.bull_case.intrinsic_value_per_share
            > full.valuation.base_case.intrinsic_value_per_share
    );
    assert!(
        full.valuation.base_case.intrinsic_value_per_share
            > full.valuation.bear_case.intrinsic_value_per_share
    );
}
