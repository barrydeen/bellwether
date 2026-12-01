<script lang="ts">
  import type { EChartsOption } from 'echarts';
  import EChart from '../EChart.svelte';
  import { theme } from '../../lib/theme.svelte';
  import type { FinancialPeriod, FinancialsResponse, PricePoint, StockOverview } from '../../lib/types';
  import {
    deltaClass,
    fmtCompactCurrency,
    fmtMultiple,
    fmtNumber,
    fmtPercentFromDecimal,
    fmtPrice,
    fmtShares,
    periodLabel,
  } from '../../lib/format';

  interface Props {
    overview: StockOverview | null;
    financials: FinancialsResponse | null;
  }

  let { overview, financials }: Props = $props();

  let periodMode = $state<'annual' | 'quarterly'>('annual');
  let priceRange = $state<'1y' | '5y'>('1y');

  let periods = $derived.by<FinancialPeriod[]>(() => {
    if (!financials) return [];
    const list = periodMode === 'annual' ? financials.annual ?? [] : financials.quarterly ?? [];
    // Ensure chronological order (oldest -> newest) for charts
    return [...list].sort((a, b) => a.period_end.localeCompare(b.period_end));
  });

  let tablePeriods = $derived.by<FinancialPeriod[]>(() => {
    // Most recent first or oldest->newest (institutions show oldest left -> newest right)
    return periods.slice(-10);
  });

  let priceSeries = $derived.by<PricePoint[]>(() => {
    if (!overview) return [];
    const d1y = overview.daily_1y ?? [];
    const w5y = overview.weekly_5y ?? [];
    return priceRange === '1y' ? (d1y.length ? d1y : w5y) : w5y.length ? w5y : d1y;
  });

  function toBillions(v: number | null | undefined): number | null {
    if (v === null || v === undefined) return null;
    return Number((v / 1e9).toFixed(2));
  }

  function pctOrNull(num: number | null, den: number | null): number | null {
    if (num === null || den === null || den === 0) return null;
    return Number(((num / den) * 100).toFixed(1));
  }

  // Chart 1: Revenue, Operating Income, Net Income + Margins
  let incomeOption = $derived.by<EChartsOption>(() => {
    const c = theme.chartColors;
    const labels = periods.map((p) => periodLabel(p.fiscal_year, p.fiscal_period));
    return {
      backgroundColor: 'transparent',
      tooltip: {
        trigger: 'axis',
        backgroundColor: c.tooltipBg,
        borderColor: c.tooltipBorder,
        textStyle: { color: c.textStrong, fontSize: 12 },
        axisPointer: { type: 'shadow' },
      },
      legend: {
        top: 0,
        textStyle: { color: c.text, fontSize: 11 },
        itemWidth: 12,
        itemHeight: 8,
      },
      grid: { left: 54, right: 48, top: 38, bottom: 28 },
      xAxis: {
        type: 'category',
        data: labels,
        axisLine: { lineStyle: { color: c.axis } },
        axisLabel: { color: c.text, fontSize: 11 },
      },
      yAxis: [
        {
          type: 'value',
          name: '$B',
          nameTextStyle: { color: c.text, fontSize: 10 },
          splitLine: { lineStyle: { color: c.grid } },
          axisLabel: {
            color: c.text,
            fontSize: 11,
            formatter: (v: number) => `$${v}B`,
          },
        },
        {
          type: 'value',
          name: 'Margin',
          nameTextStyle: { color: c.text, fontSize: 10 },
          splitLine: { show: false },
          axisLabel: {
            color: c.text,
            fontSize: 11,
            formatter: (v: number) => `${v}%`,
          },
        },
      ],
      series: [
        {
          name: 'Revenue',
          type: 'bar',
          barMaxWidth: 20,
          itemStyle: { color: c.blue, borderRadius: [3, 3, 0, 0] },
          data: periods.map((p) => toBillions(p.revenue)),
        },
        {
          name: 'Operating Income',
          type: 'bar',
          barMaxWidth: 20,
          itemStyle: { color: c.cyan, borderRadius: [3, 3, 0, 0] },
          data: periods.map((p) => toBillions(p.operating_income)),
        },
        {
          name: 'Net Income',
          type: 'bar',
          barMaxWidth: 20,
          itemStyle: { color: c.emerald, borderRadius: [3, 3, 0, 0] },
          data: periods.map((p) => toBillions(p.net_income)),
        },
        {
          name: 'Op Margin %',
          type: 'line',
          yAxisIndex: 1,
          smooth: true,
          symbol: 'circle',
          symbolSize: 5,
          lineStyle: { color: c.amber, width: 2 },
          itemStyle: { color: c.amber },
          data: periods.map((p) => pctOrNull(p.operating_income, p.revenue)),
        },
      ],
    };
  });

  // Chart 2: Free Cash Flow vs Operating Cash Flow & CapEx
  let cashflowOption = $derived.by<EChartsOption>(() => {
    const c = theme.chartColors;
    const labels = periods.map((p) => periodLabel(p.fiscal_year, p.fiscal_period));
    return {
      backgroundColor: 'transparent',
      tooltip: {
        trigger: 'axis',
        backgroundColor: c.tooltipBg,
        borderColor: c.tooltipBorder,
        textStyle: { color: c.textStrong, fontSize: 12 },
        axisPointer: { type: 'shadow' },
      },
      legend: {
        top: 0,
        textStyle: { color: c.text, fontSize: 11 },
        itemWidth: 12,
        itemHeight: 8,
      },
      grid: { left: 54, right: 20, top: 38, bottom: 28 },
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
          formatter: (v: number) => `$${v}B`,
        },
      },
      series: [
        {
          name: 'Operating Cash Flow',
          type: 'bar',
          barMaxWidth: 20,
          itemStyle: { color: c.blue, borderRadius: [3, 3, 0, 0] },
          data: periods.map((p) => toBillions(p.operating_cash_flow)),
        },
        {
          name: 'CapEx',
          type: 'bar',
          barMaxWidth: 20,
          itemStyle: { color: c.crimson, borderRadius: [3, 3, 0, 0] },
          data: periods.map((p) => (p.capex !== null ? toBillions(Math.abs(p.capex)) : null)),
        },
        {
          name: 'Free Cash Flow',
          type: 'line',
          smooth: true,
          symbol: 'circle',
          symbolSize: 6,
          lineStyle: { color: c.emerald, width: 2.5 },
          itemStyle: { color: c.emerald },
          areaStyle: {
            color: {
              type: 'linear',
              x: 0,
              y: 0,
              x2: 0,
              y2: 1,
              colorStops: [
                { offset: 0, color: 'rgba(16, 185, 129, 0.22)' },
                { offset: 1, color: 'rgba(16, 185, 129, 0.0)' },
              ],
            },
          },
          data: periods.map((p) => toBillions(p.free_cash_flow)),
        },
      ],
    };
  });

  // Chart 3: Balance Sheet Strength
  let balanceOption = $derived.by<EChartsOption>(() => {
    const c = theme.chartColors;
    const labels = periods.map((p) => periodLabel(p.fiscal_year, p.fiscal_period));
    return {
      backgroundColor: 'transparent',
      tooltip: {
        trigger: 'axis',
        backgroundColor: c.tooltipBg,
        borderColor: c.tooltipBorder,
        textStyle: { color: c.textStrong, fontSize: 12 },
        axisPointer: { type: 'shadow' },
      },
      legend: {
        top: 0,
        textStyle: { color: c.text, fontSize: 11 },
        itemWidth: 12,
        itemHeight: 8,
      },
      grid: { left: 54, right: 20, top: 38, bottom: 28 },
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
          formatter: (v: number) => `$${v}B`,
        },
      },
      series: [
        {
          name: 'Cash & Equivalents',
          type: 'bar',
          barMaxWidth: 20,
          itemStyle: { color: c.emerald, borderRadius: [3, 3, 0, 0] },
          data: periods.map((p) => toBillions(p.cash_and_equivalents)),
        },
        {
          name: 'Total Debt',
          type: 'bar',
          barMaxWidth: 20,
          itemStyle: { color: c.crimson, borderRadius: [3, 3, 0, 0] },
          data: periods.map((p) => toBillions(p.total_debt)),
        },
        {
          name: 'Stockholders Equity',
          type: 'line',
          smooth: true,
          symbol: 'circle',
          symbolSize: 5,
          lineStyle: { color: c.violet, width: 2.5 },
          itemStyle: { color: c.violet },
          data: periods.map((p) => toBillions(p.stockholders_equity)),
        },
      ],
    };
  });

  // Chart 4: Stock Price History
  let priceOption = $derived.by<EChartsOption>(() => {
    const c = theme.chartColors;
    const pts = priceSeries;
    const first = pts[0]?.close ?? 0;
    const last = pts[pts.length - 1]?.close ?? 0;
    const isUp = last >= first;
    const stroke = isUp ? c.emerald : c.crimson;

    return {
      backgroundColor: 'transparent',
      tooltip: {
        trigger: 'axis',
        backgroundColor: c.tooltipBg,
        borderColor: c.tooltipBorder,
        textStyle: { color: c.textStrong, fontSize: 12 },
        valueFormatter: (v) => (typeof v === 'number' ? fmtPrice(v) : String(v)),
      },
      grid: { left: 54, right: 20, top: 20, bottom: 28 },
      xAxis: {
        type: 'category',
        boundaryGap: false,
        data: pts.map((p) => p.date),
        axisLine: { lineStyle: { color: c.axis } },
        axisLabel: { color: c.text, fontSize: 10, hideOverlap: true },
      },
      yAxis: {
        type: 'value',
        scale: true,
        splitLine: { lineStyle: { color: c.grid } },
        axisLabel: {
          color: c.text,
          fontSize: 11,
          formatter: (v: number) => `$${v.toFixed(0)}`,
        },
      },
      series: [
        {
          name: 'Close',
          type: 'line',
          showSymbol: false,
          lineStyle: { color: stroke, width: 2 },
          itemStyle: { color: stroke },
          areaStyle: {
            color: {
              type: 'linear',
              x: 0,
              y: 0,
              x2: 0,
              y2: 1,
              colorStops: [
                {
                  offset: 0,
                  color: isUp ? 'rgba(16, 185, 129, 0.25)' : 'rgba(239, 68, 68, 0.25)',
                },
                { offset: 1, color: 'rgba(16, 185, 129, 0.0)' },
              ],
            },
          },
          data: pts.map((p) => Number(p.close.toFixed(2))),
        },
      ],
    };
  });

  function yoyRevGrowth(idx: number): number | null {
    if (periodMode !== 'annual' || idx <= 0) return null;
    const prev = tablePeriods[idx - 1]?.revenue;
    const curr = tablePeriods[idx]?.revenue;
    if (!prev || !curr || prev <= 0) return null;
    return (curr - prev) / prev;
  }
</script>

<div class="space-y-5">
  <!-- Key Fundamental Snapshot Strip -->
  {#if overview}
    <div class="grid grid-cols-2 md:grid-cols-3 lg:grid-cols-6 gap-3">
      <div class="card p-3.5">
        <div class="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
          Latest Revenue
        </div>
        <div class="text-base font-bold mono-num text-[var(--text-primary)] mt-1">
          {fmtCompactCurrency(overview.latest_revenue ?? financials?.ttm?.revenue)}
        </div>
      </div>
      <div class="card p-3.5">
        <div class="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
          Net Income
        </div>
        <div class="text-base font-bold mono-num text-[var(--text-primary)] mt-1">
          {fmtCompactCurrency(overview.latest_net_income ?? financials?.ttm?.net_income)}
        </div>
      </div>
      <div class="card p-3.5">
        <div class="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
          Free Cash Flow
        </div>
        <div class="text-base font-bold mono-num text-[var(--accent-emerald)] mt-1">
          {fmtCompactCurrency(overview.latest_free_cash_flow ?? financials?.ttm?.free_cash_flow)}
        </div>
      </div>
      <div class="card p-3.5">
        <div class="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
          P/E Ratio
        </div>
        <div class="text-base font-bold mono-num text-[var(--text-primary)] mt-1">
          {fmtMultiple(overview.pe_ratio, 1)}
        </div>
      </div>
      <div class="card p-3.5">
        <div class="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
          EV / EBITDA
        </div>
        <div class="text-base font-bold mono-num text-[var(--text-primary)] mt-1">
          {fmtMultiple(overview.ev_to_ebitda, 1)}
        </div>
      </div>
      <div class="card p-3.5">
        <div class="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
          Price / FCF
        </div>
        <div class="text-base font-bold mono-num text-[var(--text-primary)] mt-1">
          {fmtMultiple(overview.price_to_fcf, 1)}
        </div>
      </div>
    </div>
  {/if}

  <!-- Period Toggle Strip -->
  <div class="flex flex-wrap items-center justify-between gap-3">
    <div>
      <h2 class="text-sm font-semibold text-[var(--text-primary)]">
        Financial Performance & Price History
      </h2>
      <p class="text-xs text-[var(--text-secondary)]">
        Multi-year SEC EDGAR XBRL financials normalized in USD ($B / $M).
      </p>
    </div>

    <div class="flex items-center gap-1 bg-[var(--bg-elevated)] p-1 rounded-md border border-[var(--border-subtle)]">
      <button
        onclick={() => (periodMode = 'annual')}
        class="px-3 py-1 rounded text-xs font-medium cursor-pointer transition-colors {periodMode ===
        'annual'
          ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
          : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
      >
        Annual (10Y)
      </button>
      <button
        onclick={() => (periodMode = 'quarterly')}
        class="px-3 py-1 rounded text-xs font-medium cursor-pointer transition-colors {periodMode ===
        'quarterly'
          ? 'bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs'
          : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
      >
        Quarterly
      </button>
    </div>
  </div>

  <!-- 2x2 Charts Grid -->
  <div class="grid grid-cols-1 lg:grid-cols-2 gap-4">
    <!-- Chart 1: Income Statement -->
    <div class="card p-4">
      <div class="flex items-center justify-between mb-3">
        <div>
          <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
            Revenue, Operating Income & Net Income
          </h3>
          <p class="text-[11px] text-[var(--text-muted)]">USD Billions with Operating Margin (%)</p>
        </div>
      </div>
      {#if periods.length > 0}
        <EChart option={incomeOption} height="290px" />
      {:else}
        <div class="h-[290px] flex items-center justify-center text-xs text-[var(--text-muted)]">
          No income statement data available
        </div>
      {/if}
    </div>

    <!-- Chart 2: Cash Flow -->
    <div class="card p-4">
      <div class="flex items-center justify-between mb-3">
        <div>
          <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
            Free Cash Flow vs Operating Cash Flow & CapEx
          </h3>
          <p class="text-[11px] text-[var(--text-muted)]">Cash generation & capital intensity ($B)</p>
        </div>
      </div>
      {#if periods.length > 0}
        <EChart option={cashflowOption} height="290px" />
      {:else}
        <div class="h-[290px] flex items-center justify-center text-xs text-[var(--text-muted)]">
          No cash flow data available
        </div>
      {/if}
    </div>

    <!-- Chart 3: Balance Sheet -->
    <div class="card p-4">
      <div class="flex items-center justify-between mb-3">
        <div>
          <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
            Balance Sheet Strength
          </h3>
          <p class="text-[11px] text-[var(--text-muted)]">
            Cash & Equivalents vs Total Debt & Stockholders' Equity ($B)
          </p>
        </div>
      </div>
      {#if periods.length > 0}
        <EChart option={balanceOption} height="290px" />
      {:else}
        <div class="h-[290px] flex items-center justify-center text-xs text-[var(--text-muted)]">
          No balance sheet data available
        </div>
      {/if}
    </div>

    <!-- Chart 4: Stock Price History -->
    <div class="card p-4">
      <div class="flex items-center justify-between gap-2 mb-3">
        <div>
          <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
            Stock Price History
          </h3>
          <p class="text-[11px] text-[var(--text-muted)]">
            {#if overview?.quote?.fifty_two_week_low && overview?.quote?.fifty_two_week_high}
              52W Range: <span class="mono-num">{fmtPrice(overview.quote.fifty_two_week_low)}</span> –
              <span class="mono-num">{fmtPrice(overview.quote.fifty_two_week_high)}</span>
            {:else}
              Historical adjusted close price
            {/if}
          </p>
        </div>
        <div class="flex items-center gap-1 bg-[var(--bg-elevated)] p-0.5 rounded border border-[var(--border-subtle)]">
          <button
            onclick={() => (priceRange = '1y')}
            class="px-2 py-0.5 rounded text-[11px] font-medium cursor-pointer {priceRange === '1y'
              ? 'bg-[var(--bg-surface)] text-[var(--text-primary)]'
              : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'}"
          >
            1Y
          </button>
          <button
            onclick={() => (priceRange = '5y')}
            class="px-2 py-0.5 rounded text-[11px] font-medium cursor-pointer {priceRange === '5y'
              ? 'bg-[var(--bg-surface)] text-[var(--text-primary)]'
              : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'}"
          >
            5Y
          </button>
        </div>
      </div>
      {#if priceSeries.length > 0}
        <EChart option={priceOption} height="290px" />
      {:else}
        <div class="h-[290px] flex items-center justify-center text-xs text-[var(--text-muted)]">
          No market price history available
        </div>
      {/if}
    </div>
  </div>

  <!-- Standardized Financial Statements Summary Table -->
  <section class="card overflow-hidden">
    <div class="px-4 py-3 hairline-b flex items-center justify-between gap-2">
      <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
        Standardized Financial Summary ({periodMode === 'annual' ? 'Annual' : 'Quarterly'})
      </h3>
      <span class="text-[11px] text-[var(--text-muted)]">Figures in USD ($B / $M)</span>
    </div>

    {#if tablePeriods.length === 0}
      <div class="p-8 text-center text-xs text-[var(--text-muted)]">
        No financial periods available.
      </div>
    {:else}
      <div class="overflow-x-auto">
        <table class="w-full text-left border-collapse text-xs">
          <thead>
            <tr class="hairline-b bg-[var(--bg-elevated)]/60 text-[11px] font-semibold text-[var(--text-muted)]">
              <th class="py-2.5 pl-4 pr-3 sticky left-0 bg-[var(--bg-elevated)] min-w-[190px]">
                Line Item
              </th>
              {#each tablePeriods as p (p.period_end + p.fiscal_period)}
                <th class="py-2.5 px-3 text-right mono-num whitespace-nowrap">
                  {periodLabel(p.fiscal_year, p.fiscal_period)}
                </th>
              {/each}
            </tr>
          </thead>
          <tbody class="divide-y divide-[var(--border-subtle)] mono-num">
            <tr class="hover:bg-[var(--bg-hover)]/35 font-semibold text-[var(--text-primary)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">Revenue</td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">{fmtCompactCurrency(p.revenue)}</td>
              {/each}
            </tr>

            {#if periodMode === 'annual'}
              <tr class="hover:bg-[var(--bg-hover)]/35 text-[11px]">
                <td class="py-1.5 pl-4 pr-3 font-sans text-[var(--text-muted)] sticky left-0 bg-[var(--bg-surface)]">
                  Revenue YoY Growth
                </td>
                {#each tablePeriods as _, i}
                  {@const g = yoyRevGrowth(i)}
                  <td class="py-1.5 px-3 text-right {deltaClass(g)}">
                    {fmtPercentFromDecimal(g, 1, true)}
                  </td>
                {/each}
              </tr>
            {/if}

            <tr class="hover:bg-[var(--bg-hover)]/35 text-[var(--text-secondary)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">Gross Profit</td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">{fmtCompactCurrency(p.gross_profit)}</td>
              {/each}
            </tr>

            <tr class="hover:bg-[var(--bg-hover)]/35 text-[var(--text-secondary)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">Operating Income</td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">{fmtCompactCurrency(p.operating_income)}</td>
              {/each}
            </tr>

            <tr class="hover:bg-[var(--bg-hover)]/35 text-[var(--text-secondary)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">EBITDA</td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">{fmtCompactCurrency(p.ebitda)}</td>
              {/each}
            </tr>

            <tr class="hover:bg-[var(--bg-hover)]/35 font-semibold text-[var(--text-primary)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">Net Income</td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">{fmtCompactCurrency(p.net_income)}</td>
              {/each}
            </tr>

            <tr class="hover:bg-[var(--bg-hover)]/35 text-[var(--text-secondary)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">EPS (Diluted)</td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">
                  {p.eps_diluted !== null ? `$${fmtNumber(p.eps_diluted, 2)}` : '—'}
                </td>
              {/each}
            </tr>

            <tr class="hover:bg-[var(--bg-hover)]/35 text-[var(--text-secondary)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">
                Operating Cash Flow
              </td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">{fmtCompactCurrency(p.operating_cash_flow)}</td>
              {/each}
            </tr>

            <tr class="hover:bg-[var(--bg-hover)]/35 text-[var(--text-secondary)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">CapEx</td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">{fmtCompactCurrency(p.capex)}</td>
              {/each}
            </tr>

            <tr class="hover:bg-[var(--bg-hover)]/35 font-semibold text-[var(--accent-emerald)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">Free Cash Flow</td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">{fmtCompactCurrency(p.free_cash_flow)}</td>
              {/each}
            </tr>

            <tr class="hover:bg-[var(--bg-hover)]/35 text-[var(--text-secondary)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">
                Cash & Equivalents
              </td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">{fmtCompactCurrency(p.cash_and_equivalents)}</td>
              {/each}
            </tr>

            <tr class="hover:bg-[var(--bg-hover)]/35 text-[var(--text-secondary)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">Total Debt</td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">{fmtCompactCurrency(p.total_debt)}</td>
              {/each}
            </tr>

            <tr class="hover:bg-[var(--bg-hover)]/35 text-[var(--text-secondary)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">
                Stockholders' Equity
              </td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">{fmtCompactCurrency(p.stockholders_equity)}</td>
              {/each}
            </tr>

            <tr class="hover:bg-[var(--bg-hover)]/35 text-[var(--text-muted)]">
              <td class="py-2 pl-4 pr-3 font-sans sticky left-0 bg-[var(--bg-surface)]">
                Shares Outstanding
              </td>
              {#each tablePeriods as p}
                <td class="py-2 px-3 text-right">{fmtShares(p.shares_outstanding)}</td>
              {/each}
            </tr>
          </tbody>
        </table>
      </div>
    {/if}
  </section>
</div>
