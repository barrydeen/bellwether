<script lang="ts">
  import type { EChartsOption } from 'echarts';
  import EChart from '../EChart.svelte';
  import { theme } from '../../lib/theme.svelte';
  import type { FinancialRatios, FinancialsResponse, GrowthMetrics } from '../../lib/types';
  import {
    deltaClass,
    fmtMultiple,
    fmtNumber,
    fmtPercentFromDecimal,
    periodLabel,
  } from '../../lib/format';

  interface Props {
    financials: FinancialsResponse | null;
  }

  let { financials }: Props = $props();

  let ratios = $derived.by<FinancialRatios[]>(() => {
    const list = financials?.annual_ratios ?? [];
    return [...list].sort((a, b) => a.period_end.localeCompare(b.period_end));
  });

  function pct(v: number | null | undefined): number | null {
    if (v === null || v === undefined || Number.isNaN(v)) return null;
    return Number((v * 100).toFixed(1));
  }

  function num(v: number | null | undefined, digits = 2): number | null {
    if (v === null || v === undefined || Number.isNaN(v)) return null;
    return Number(v.toFixed(digits));
  }

  function makeLineChart(
    labels: string[],
    seriesList: { name: string; color: string; data: (number | null)[] }[],
    ySuffix: string
  ): EChartsOption {
    const c = theme.chartColors;
    return {
      backgroundColor: 'transparent',
      tooltip: {
        trigger: 'axis',
        backgroundColor: c.tooltipBg,
        borderColor: c.tooltipBorder,
        textStyle: { color: c.textStrong, fontSize: 12 },
        valueFormatter: (v) => (typeof v === 'number' ? `${v}${ySuffix}` : '—'),
      },
      legend: {
        top: 0,
        textStyle: { color: c.text, fontSize: 11 },
        itemWidth: 12,
        itemHeight: 8,
      },
      grid: { left: 48, right: 18, top: 38, bottom: 26 },
      xAxis: {
        type: 'category',
        data: labels,
        axisLine: { lineStyle: { color: c.axis } },
        axisLabel: { color: c.text, fontSize: 11 },
      },
      yAxis: {
        type: 'value',
        splitLine: { lineStyle: { color: c.grid } },
        axisLabel: {
          color: c.text,
          fontSize: 11,
          formatter: (v: number) => `${v}${ySuffix}`,
        },
      },
      series: seriesList.map((s) => ({
        name: s.name,
        type: 'line',
        smooth: true,
        connectNulls: true,
        symbol: 'circle',
        symbolSize: 5,
        lineStyle: { color: s.color, width: 2.2 },
        itemStyle: { color: s.color },
        data: s.data,
      })),
    };
  }

  let labels = $derived(ratios.map((r) => periodLabel(r.fiscal_year, r.fiscal_period)));

  let marginsOption = $derived.by(() => {
    const c = theme.chartColors;
    return makeLineChart(
      labels,
      [
        { name: 'Gross Margin', color: c.blue, data: ratios.map((r) => pct(r.gross_margin)) },
        { name: 'Operating Margin', color: c.cyan, data: ratios.map((r) => pct(r.operating_margin)) },
        { name: 'Net Margin', color: c.emerald, data: ratios.map((r) => pct(r.net_margin)) },
        { name: 'FCF Margin', color: c.amber, data: ratios.map((r) => pct(r.fcf_margin)) },
      ],
      '%'
    );
  });

  let returnsOption = $derived.by(() => {
    const c = theme.chartColors;
    return makeLineChart(
      labels,
      [
        { name: 'ROE', color: c.emerald, data: ratios.map((r) => pct(r.roe)) },
        { name: 'ROIC', color: c.blue, data: ratios.map((r) => pct(r.roic)) },
        { name: 'ROA', color: c.violet, data: ratios.map((r) => pct(r.roa)) },
      ],
      '%'
    );
  });

  let leverageOption = $derived.by(() => {
    const c = theme.chartColors;
    return makeLineChart(
      labels,
      [
        { name: 'Debt / Equity', color: c.crimson, data: ratios.map((r) => num(r.debt_to_equity)) },
        { name: 'Current Ratio', color: c.emerald, data: ratios.map((r) => num(r.current_ratio)) },
        { name: 'Net Debt / EBITDA', color: c.amber, data: ratios.map((r) => num(r.net_debt_to_ebitda)) },
      ],
      'x'
    );
  });

  let valuationOption = $derived.by(() => {
    const c = theme.chartColors;
    return makeLineChart(
      labels,
      [
        { name: 'P/E', color: c.blue, data: ratios.map((r) => num(r.pe_ratio, 1)) },
        { name: 'EV / EBITDA', color: c.cyan, data: ratios.map((r) => num(r.ev_to_ebitda, 1)) },
        { name: 'P / FCF', color: c.emerald, data: ratios.map((r) => num(r.price_to_fcf, 1)) },
      ],
      'x'
    );
  });

  interface CagrRow {
    label: string;
    y1: number | null;
    y3: number | null;
    y5: number | null;
  }

  let cagrCards = $derived.by<CagrRow[]>(() => {
    const g: GrowthMetrics | null | undefined = financials?.growth;
    if (!g) return [];
    return [
      {
        label: 'Revenue CAGR',
        y1: g.revenue?.cagr_1y ?? null,
        y3: g.revenue?.cagr_3y ?? null,
        y5: g.revenue?.cagr_5y ?? null,
      },
      {
        label: 'Operating Inc. CAGR',
        y1: g.operating_income?.cagr_1y ?? null,
        y3: g.operating_income?.cagr_3y ?? null,
        y5: g.operating_income?.cagr_5y ?? null,
      },
      {
        label: 'Net Income CAGR',
        y1: g.net_income?.cagr_1y ?? null,
        y3: g.net_income?.cagr_3y ?? null,
        y5: g.net_income?.cagr_5y ?? null,
      },
      {
        label: 'Free Cash Flow CAGR',
        y1: g.free_cash_flow?.cagr_1y ?? null,
        y3: g.free_cash_flow?.cagr_3y ?? null,
        y5: g.free_cash_flow?.cagr_5y ?? null,
      },
      {
        label: 'Diluted EPS CAGR',
        y1: g.eps_diluted?.cagr_1y ?? null,
        y3: g.eps_diluted?.cagr_3y ?? null,
        y5: g.eps_diluted?.cagr_5y ?? null,
      },
    ];
  });

  type RatioRowDef = {
    label: string;
    group: string;
    format: 'pct' | 'mult' | 'num';
    get: (r: FinancialRatios) => number | null;
  };

  const matrixRows: RatioRowDef[] = [
    { label: 'Gross Margin', group: 'Profitability', format: 'pct', get: (r) => r.gross_margin },
    { label: 'Operating Margin', group: 'Profitability', format: 'pct', get: (r) => r.operating_margin },
    { label: 'Net Margin', group: 'Profitability', format: 'pct', get: (r) => r.net_margin },
    { label: 'FCF Margin', group: 'Profitability', format: 'pct', get: (r) => r.fcf_margin },
    { label: 'Return on Equity (ROE)', group: 'Capital Returns', format: 'pct', get: (r) => r.roe },
    { label: 'Return on Invested Capital (ROIC)', group: 'Capital Returns', format: 'pct', get: (r) => r.roic },
    { label: 'Return on Assets (ROA)', group: 'Capital Returns', format: 'pct', get: (r) => r.roa },
    { label: 'Debt / Equity', group: 'Leverage & Liquidity', format: 'mult', get: (r) => r.debt_to_equity },
    { label: 'Current Ratio', group: 'Leverage & Liquidity', format: 'mult', get: (r) => r.current_ratio },
    { label: 'Net Debt / EBITDA', group: 'Leverage & Liquidity', format: 'mult', get: (r) => r.net_debt_to_ebitda },
    { label: 'Interest Coverage', group: 'Leverage & Liquidity', format: 'mult', get: (r) => r.interest_coverage },
    { label: 'Asset Turnover', group: 'Efficiency', format: 'num', get: (r) => r.asset_turnover },
    { label: 'P/E Ratio', group: 'Valuation', format: 'mult', get: (r) => r.pe_ratio },
    { label: 'EV / EBITDA', group: 'Valuation', format: 'mult', get: (r) => r.ev_to_ebitda },
    { label: 'EV / Revenue', group: 'Valuation', format: 'mult', get: (r) => r.ev_to_revenue },
    { label: 'Price / FCF', group: 'Valuation', format: 'mult', get: (r) => r.price_to_fcf },
    { label: 'FCF Yield', group: 'Valuation', format: 'pct', get: (r) => r.fcf_yield },
    { label: 'Revenue YoY', group: 'Growth', format: 'pct', get: (r) => r.revenue_yoy },
    { label: 'Net Income YoY', group: 'Growth', format: 'pct', get: (r) => r.net_income_yoy },
    { label: 'FCF YoY', group: 'Growth', format: 'pct', get: (r) => r.fcf_yoy },
  ];

  function fmtCell(val: number | null, format: 'pct' | 'mult' | 'num'): string {
    if (format === 'pct') return fmtPercentFromDecimal(val, 1);
    if (format === 'mult') return fmtMultiple(val, 2);
    return fmtNumber(val, 2);
  }
</script>

<div class="space-y-5">
  <!-- CAGR Summary Cards -->
  {#if cagrCards.length > 0}
    <div class="grid grid-cols-2 md:grid-cols-3 lg:grid-cols-5 gap-3">
      {#each cagrCards as c (c.label)}
        <div class="card p-3.5 space-y-2">
          <div class="text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
            {c.label}
          </div>
          <div class="grid grid-cols-3 gap-1 pt-0.5 mono-num">
            <div>
              <div class="text-[10px] text-[var(--text-muted)]">1Y</div>
              <div class="text-xs font-semibold {deltaClass(c.y1)}">
                {fmtPercentFromDecimal(c.y1, 1, true)}
              </div>
            </div>
            <div>
              <div class="text-[10px] text-[var(--text-muted)]">3Y</div>
              <div class="text-xs font-semibold {deltaClass(c.y3)}">
                {fmtPercentFromDecimal(c.y3, 1, true)}
              </div>
            </div>
            <div>
              <div class="text-[10px] text-[var(--text-muted)]">5Y</div>
              <div class="text-xs font-semibold {deltaClass(c.y5)}">
                {fmtPercentFromDecimal(c.y5, 1, true)}
              </div>
            </div>
          </div>
        </div>
      {/each}
    </div>
  {/if}

  <!-- 2x2 Ratios Trend Charts -->
  <div class="grid grid-cols-1 lg:grid-cols-2 gap-4">
    <div class="card p-4">
      <div class="mb-3">
        <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
          Profitability Margins Over Time
        </h3>
        <p class="text-[11px] text-[var(--text-muted)]">Gross, Operating, Net, and Free Cash Flow Margin</p>
      </div>
      {#if ratios.length > 0}
        <EChart option={marginsOption} height="280px" />
      {:else}
        <div class="h-[280px] flex items-center justify-center text-xs text-[var(--text-muted)]">
          No ratio history available
        </div>
      {/if}
    </div>

    <div class="card p-4">
      <div class="mb-3">
        <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
          Capital Returns (ROE / ROIC / ROA)
        </h3>
        <p class="text-[11px] text-[var(--text-muted)]">Compounding efficiency on capital deployed</p>
      </div>
      {#if ratios.length > 0}
        <EChart option={returnsOption} height="280px" />
      {:else}
        <div class="h-[280px] flex items-center justify-center text-xs text-[var(--text-muted)]">
          No return history available
        </div>
      {/if}
    </div>

    <div class="card p-4">
      <div class="mb-3">
        <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
          Leverage & Liquidity
        </h3>
        <p class="text-[11px] text-[var(--text-muted)]">Debt/Equity, Current Ratio, Net Debt/EBITDA</p>
      </div>
      {#if ratios.length > 0}
        <EChart option={leverageOption} height="280px" />
      {:else}
        <div class="h-[280px] flex items-center justify-center text-xs text-[var(--text-muted)]">
          No leverage history available
        </div>
      {/if}
    </div>

    <div class="card p-4">
      <div class="mb-3">
        <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
          Valuation Multiples
        </h3>
        <p class="text-[11px] text-[var(--text-muted)]">Historical P/E, EV/EBITDA, and Price/FCF</p>
      </div>
      {#if ratios.length > 0}
        <EChart option={valuationOption} height="280px" />
      {:else}
        <div class="h-[280px] flex items-center justify-center text-xs text-[var(--text-muted)]">
          No valuation multiple history available
        </div>
      {/if}
    </div>
  </div>

  <!-- Complete Multi-Year Ratios Matrix Table -->
  <section class="card overflow-hidden">
    <div class="px-4 py-3 hairline-b flex items-center justify-between">
      <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
        Multi-Year Financial Ratios Matrix
      </h3>
      <span class="text-[11px] text-[var(--text-muted)]">Chronological fiscal years</span>
    </div>

    {#if ratios.length === 0}
      <div class="p-8 text-center text-xs text-[var(--text-muted)]">No ratios calculated.</div>
    {:else}
      <div class="overflow-x-auto">
        <table class="w-full text-left border-collapse text-xs">
          <thead>
            <tr class="hairline-b bg-[var(--bg-elevated)]/60 text-[11px] font-semibold text-[var(--text-muted)]">
              <th class="py-2.5 pl-4 pr-3 sticky left-0 bg-[var(--bg-elevated)] min-w-[215px]">
                Ratio
              </th>
              {#each ratios as r (r.period_end)}
                <th class="py-2.5 px-3 text-right mono-num whitespace-nowrap">
                  {periodLabel(r.fiscal_year, r.fiscal_period)}
                </th>
              {/each}
            </tr>
          </thead>
          <tbody class="divide-y divide-[var(--border-subtle)] mono-num">
            {#each matrixRows as row (row.label)}
              <tr class="hover:bg-[var(--bg-hover)]/35">
                <td class="py-2 pl-4 pr-3 font-sans text-[var(--text-secondary)] sticky left-0 bg-[var(--bg-surface)]">
                  {row.label}
                </td>
                {#each ratios as r, i}
                  {@const v = row.get(r)}
                  {@const prev = i > 0 ? row.get(ratios[i - 1]) : null}
                  {@const isGrowthRow = row.group === 'Growth'}
                  {@const trendColor = isGrowthRow
                    ? deltaClass(v)
                    : row.group === 'Profitability' || row.group === 'Capital Returns'
                      ? v !== null && prev !== null
                        ? v > prev
                          ? 'text-[var(--accent-emerald)]'
                          : v < prev
                            ? 'text-[var(--accent-crimson)]'
                            : 'text-[var(--text-primary)]'
                        : 'text-[var(--text-primary)]'
                      : 'text-[var(--text-primary)]'}
                  <td class="py-2 px-3 text-right {trendColor}">
                    {fmtCell(v, row.format)}
                  </td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>
</div>
