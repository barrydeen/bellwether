<script lang="ts">
  import type { EChartsOption } from 'echarts';
  import { Calculator, Loader2, RotateCcw, SlidersHorizontal } from '@lucide/svelte';
  import EChart from '../EChart.svelte';
  import { api } from '../../lib/api';
  import { theme } from '../../lib/theme.svelte';
  import type {
    DcfAssumptions,
    DcfResult,
    SensitivityMatrix,
    StockOverview,
    ValuationResponse,
  } from '../../lib/types';
  import {
    deltaClass,
    fmtCompactCurrency,
    fmtNumber,
    fmtPercent,
    fmtPercentFromDecimal,
    fmtPrice,
  } from '../../lib/format';

  interface Props {
    ticker: string;
    overview: StockOverview | null;
    valuation: ValuationResponse | null;
  }

  let { ticker, overview, valuation }: Props = $props();

  // Interactive DCF state (in percent units for slider ergonomics, e.g. 10.5 = 10.5%)
  let growthPct = $state(10.0);
  let fcfMarginPct = $state(22.0);
  let waccPct = $state(9.0);
  let terminalPct = $state(2.5);

  let activePreset = $state<'base' | 'bull' | 'bear' | 'custom'>('base');
  let customDcf = $state<DcfResult | null>(null);
  let customSensitivity = $state<SensitivityMatrix | null>(null);
  let computing = $state(false);
  let dcfError = $state<string | null>(null);
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;

  function avgGrowth(a: DcfAssumptions | undefined): number {
    if (!a || !a.revenue_growth_rates || a.revenue_growth_rates.length === 0) return 10;
    const avg =
      a.revenue_growth_rates.reduce((acc, v) => acc + v, 0) / a.revenue_growth_rates.length;
    return Number((avg * 100).toFixed(1));
  }

  function applyScenario(kind: 'base' | 'bull' | 'bear') {
    if (!valuation) return;
    const dcf =
      kind === 'bull'
        ? valuation.bull_case
        : kind === 'bear'
          ? valuation.bear_case
          : valuation.base_case;
    if (!dcf) return;
    activePreset = kind;
    growthPct = avgGrowth(dcf.assumptions);
    fcfMarginPct = Number(((dcf.assumptions?.target_fcf_margin ?? 0.2) * 100).toFixed(1));
    waccPct = Number(((dcf.assumptions?.wacc ?? 0.09) * 100).toFixed(1));
    terminalPct = Number(((dcf.assumptions?.terminal_growth ?? 0.025) * 100).toFixed(1));
    customDcf = dcf;
    customSensitivity = kind === 'base' ? valuation.sensitivity : customSensitivity;
    dcfError = null;
  }

  // Initialize sliders whenever valuation arrives for a ticker
  $effect(() => {
    if (valuation?.base_case) {
      applyScenario('base');
      customSensitivity = valuation.sensitivity ?? null;
    }
  });

  function scheduleRecalc() {
    activePreset = 'custom';
    if (debounceTimer) clearTimeout(debounceTimer);
    debounceTimer = setTimeout(() => {
      void runCustomDcf();
    }, 220);
  }

  async function runCustomDcf() {
    if (!ticker) return;
    // Guard against terminal growth >= WACC
    const safeTerminal = Math.min(terminalPct, waccPct - 0.5);
    const years = valuation?.base_case?.assumptions?.projection_years ?? 5;
    const gDec = growthPct / 100;
    const assumptions: DcfAssumptions = {
      revenue_growth_rates: Array.from({ length: years }, () => gDec),
      target_fcf_margin: fcfMarginPct / 100,
      wacc: waccPct / 100,
      terminal_growth: Math.max(0.002, safeTerminal / 100),
      projection_years: years,
      net_debt_override: null,
    };

    computing = true;
    dcfError = null;
    try {
      const res = await api.computeCustomDcf(ticker, assumptions);
      customDcf = res.dcf;
      if (res.sensitivity) customSensitivity = res.sensitivity;
    } catch (err) {
      dcfError = err instanceof Error ? err.message : 'Failed to recalculate DCF.';
    } finally {
      computing = false;
    }
  }

  let displayedDcf = $derived(customDcf ?? valuation?.base_case ?? null);
  let displayedSensitivity = $derived(customSensitivity ?? valuation?.sensitivity ?? null);
  let currentPrice = $derived(valuation?.current_price ?? overview?.quote?.price ?? null);
  let grahamNumber = $derived(valuation?.multiples?.graham_number ?? null);

  // Football Field Horizontal Range Chart
  let footballOption = $derived.by<EChartsOption>(() => {
    const c = theme.chartColors;
    const palette = [c.blue, c.cyan, c.emerald, c.violet, c.slate];
    const rows: { name: string; low: number; mid: number | null; high: number; color: string }[] = [];

    if (valuation?.football_field && valuation.football_field.length > 0) {
      valuation.football_field.forEach((item, idx) => {
        if (item.high > 0) {
          rows.push({
            name: item.label,
            low: Math.max(0, item.low),
            mid: item.mid,
            high: item.high,
            color: palette[idx % palette.length],
          });
        }
      });
    } else {
      if (valuation?.bear_case && valuation?.bull_case) {
        const lo = Math.min(
          valuation.bear_case.intrinsic_value_per_share,
          valuation.base_case.intrinsic_value_per_share,
          valuation.bull_case.intrinsic_value_per_share
        );
        const hi = Math.max(
          valuation.bear_case.intrinsic_value_per_share,
          valuation.base_case.intrinsic_value_per_share,
          valuation.bull_case.intrinsic_value_per_share
        );
        if (hi > 0) {
          rows.push({
            name: 'DCF (Bear–Base–Bull)',
            low: Math.max(0, lo),
            mid: valuation.base_case.intrinsic_value_per_share,
            high: hi,
            color: c.blue,
          });
        }
      }

      const mult = valuation?.multiples;
      if (mult?.pe_valuation?.low_price && mult?.pe_valuation?.high_price) {
        rows.push({
          name: 'P/E Multiples',
          low: mult.pe_valuation.low_price,
          mid: mult.pe_valuation.mid_price ?? null,
          high: mult.pe_valuation.high_price,
          color: c.cyan,
        });
      }
      if (mult?.ev_ebitda_valuation?.low_price && mult?.ev_ebitda_valuation?.high_price) {
        rows.push({
          name: 'EV/EBITDA Multiples',
          low: mult.ev_ebitda_valuation.low_price,
          mid: mult.ev_ebitda_valuation.mid_price ?? null,
          high: mult.ev_ebitda_valuation.high_price,
          color: c.emerald,
        });
      }
      if (mult?.p_fcf_valuation?.low_price && mult?.p_fcf_valuation?.high_price) {
        rows.push({
          name: 'P/FCF Multiples',
          low: mult.p_fcf_valuation.low_price,
          mid: mult.p_fcf_valuation.mid_price ?? null,
          high: mult.p_fcf_valuation.high_price,
          color: c.violet,
        });
      }

      const low52 = valuation?.fifty_two_week_low ?? overview?.quote?.fifty_two_week_low;
      const high52 = valuation?.fifty_two_week_high ?? overview?.quote?.fifty_two_week_high;
      if (low52 && high52 && high52 > low52) {
        rows.push({
          name: '52-Week Trading Range',
          low: low52,
          mid: currentPrice,
          high: high52,
          color: c.slate,
        });
      }
    }

    const categories = rows.map((r) => r.name);
    const baseOffsets = rows.map((r) => Number(r.low.toFixed(2)));
    const spans = rows.map((r) => ({
      value: Number(Math.max(0.5, r.high - r.low).toFixed(2)),
      itemStyle: { color: r.color, borderRadius: 4 },
    }));

    return {
      backgroundColor: 'transparent',
      tooltip: {
        trigger: 'axis',
        axisPointer: { type: 'shadow' },
        backgroundColor: c.tooltipBg,
        borderColor: c.tooltipBorder,
        textStyle: { color: c.textStrong, fontSize: 12 },
        formatter: (params: unknown) => {
          const arr = Array.isArray(params) ? params : [];
          const idx = arr[0]?.dataIndex ?? 0;
          const row = rows[idx];
          if (!row) return '';
          return `
            <div style="font-weight:600;margin-bottom:4px;">${row.name}</div>
            <div>Low: <b>${fmtPrice(row.low)}</b></div>
            ${row.mid ? `<div>Mid / Base: <b>${fmtPrice(row.mid)}</b></div>` : ''}
            <div>High: <b>${fmtPrice(row.high)}</b></div>
          `;
        },
      },
      grid: { left: 160, right: 112, top: 28, bottom: 28 },
      xAxis: {
        type: 'value',
        splitLine: { lineStyle: { color: c.grid } },
        axisLabel: { color: c.text, fontSize: 11, formatter: (v: number) => `$${v}` },
      },
      yAxis: {
        type: 'category',
        data: categories,
        axisLine: { lineStyle: { color: c.axis } },
        axisLabel: { color: c.textStrong, fontSize: 11 },
      },
      series: [
        {
          name: 'Low',
          type: 'bar',
          stack: 'range',
          barWidth: 18,
          itemStyle: { color: 'transparent' },
          emphasis: { disabled: true },
          data: baseOffsets,
        },
        {
          name: 'Range',
          type: 'bar',
          stack: 'range',
          barWidth: 18,
          label: {
            show: true,
            position: 'right',
            color: c.text,
            fontSize: 11,
            formatter: (p: { dataIndex: number }) => {
              const r = rows[p.dataIndex];
              return r ? `${fmtPrice(r.low, 0)} – ${fmtPrice(r.high, 0)}` : '';
            },
          },
          data: spans,
          markLine: currentPrice
            ? {
                symbol: ['none', 'none'],
                silent: true,
                lineStyle: { color: c.amber, width: 2, type: 'dashed' },
                label: {
                  formatter: `Current ${fmtPrice(currentPrice)}`,
                  color: c.amber,
                  fontSize: 11,
                  fontWeight: 600,
                },
                data: [{ xAxis: currentPrice }],
              }
            : undefined,
        },
      ],
    };
  });

  function heatmapCellStyle(val: number | null): string {
    if (val === null || val === undefined || !currentPrice || currentPrice <= 0) {
      return 'bg-[var(--bg-elevated)] text-[var(--text-muted)] border-[var(--border-subtle)]';
    }
    const diff = (val - currentPrice) / currentPrice;
    if (diff >= 0.2) {
      return 'bg-emerald-500/25 text-[var(--accent-emerald)] border-[var(--accent-emerald)]/40';
    }
    if (diff >= 0.05) {
      return 'bg-emerald-500/12 text-[var(--accent-emerald)] border-[var(--accent-emerald)]/25';
    }
    if (diff >= -0.05) {
      return 'bg-amber-500/15 text-[var(--accent-amber)] border-[var(--accent-amber)]/30';
    }
    if (diff >= -0.2) {
      return 'bg-rose-500/12 text-[var(--accent-crimson)] border-[var(--accent-crimson)]/25';
    }
    return 'bg-rose-500/25 text-[var(--accent-crimson)] border-[var(--accent-crimson)]/40';
  }
</script>

{#if !valuation}
  <div class="card p-10 text-center text-xs text-[var(--text-muted)]">
    Valuation model not available for this security.
  </div>
{:else}
  <div class="space-y-5">
    <!-- Valuation Summary Cards -->
    <div class="grid grid-cols-2 md:grid-cols-3 lg:grid-cols-5 gap-3">
      <div class="card p-4">
        <div class="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
          Current Market Price
        </div>
        <div class="text-xl font-bold mono-num text-[var(--text-primary)] mt-1">
          {fmtPrice(currentPrice)}
        </div>
        <div class="text-[11px] text-[var(--text-muted)] mt-0.5">Live market quote</div>
      </div>

      <div class="card p-4 border-[var(--accent-primary)]/40">
        <div class="text-[10px] font-semibold uppercase tracking-wider text-[var(--accent-primary)]">
          {activePreset === 'custom' ? 'Custom DCF Value' : 'Base Intrinsic Value'}
        </div>
        <div class="text-xl font-bold mono-num text-[var(--text-primary)] mt-1">
          {fmtPrice(displayedDcf?.intrinsic_value_per_share)}
        </div>
        <div class="text-[11px] mono-num font-medium mt-0.5 {deltaClass(displayedDcf?.upside_pct)}">
          {displayedDcf?.upside_pct !== null && displayedDcf?.upside_pct !== undefined
            ? `${fmtPercent(displayedDcf.upside_pct, 1, true)} vs market`
            : '—'}
        </div>
      </div>

      <div class="card p-4">
        <div class="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
          Bear / Bull DCF Range
        </div>
        <div class="text-base font-bold mono-num text-[var(--text-primary)] mt-1.5">
          {fmtPrice(valuation.bear_case?.intrinsic_value_per_share, 0)} –
          {fmtPrice(valuation.bull_case?.intrinsic_value_per_share, 0)}
        </div>
        <div class="text-[11px] text-[var(--text-muted)] mt-1">
          MoS: <span class="mono-num">{fmtPercent(displayedDcf?.margin_of_safety_pct, 1)}</span>
        </div>
      </div>

      <div class="card p-4">
        <div class="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
          Reverse DCF Growth
        </div>
        <div class="text-xl font-bold mono-num text-[var(--text-primary)] mt-1">
          {fmtPercentFromDecimal(valuation.reverse_dcf_implied_growth, 1)}
        </div>
        <div class="text-[11px] text-[var(--text-muted)] mt-0.5">Market-implied 5Y CAGR</div>
      </div>

      <div class="card p-4">
        <div class="text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
          Graham Number
        </div>
        <div class="text-xl font-bold mono-num text-[var(--text-primary)] mt-1">
          {fmtPrice(grahamNumber)}
        </div>
        <div class="text-[11px] text-[var(--text-muted)] mt-0.5">√(22.5 × EPS × BVPS)</div>
      </div>
    </div>

    <!-- Valuation Football Field Chart -->
    <section class="card p-4">
      <div class="flex items-center justify-between mb-2">
        <div>
          <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
            Valuation Football Field
          </h3>
          <p class="text-[11px] text-[var(--text-muted)]">
            Implied per-share valuation ranges across DCF scenarios, peer multiples, and 52-week trading
            band vs Current Price.
          </p>
        </div>
      </div>
      <EChart option={footballOption} height="260px" />
    </section>

    <!-- Interactive DCF Panel + 5x5 Sensitivity Heatmap -->
    <div class="grid grid-cols-1 xl:grid-cols-12 gap-5 items-start">
      <!-- Interactive DCF Sliders & Controls -->
      <section class="xl:col-span-5 card overflow-hidden">
        <div class="px-4 py-3 hairline-b flex items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            <SlidersHorizontal class="w-4 h-4 text-[var(--accent-primary)]" />
            <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
              Interactive DCF Model
            </h3>
          </div>
          <div class="flex items-center gap-1">
            {#each ['bear', 'base', 'bull'] as sc}
              <button
                onclick={() => applyScenario(sc as 'bear' | 'base' | 'bull')}
                class="px-2 py-0.5 rounded text-[11px] font-medium capitalize cursor-pointer transition-colors {activePreset ===
                sc
                  ? 'bg-[var(--accent-primary)] text-white'
                  : 'bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
              >
                {sc}
              </button>
            {/each}
            <button
              onclick={() => applyScenario('base')}
              class="p-1 rounded text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer"
              title="Reset to Base Case"
            >
              <RotateCcw class="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        <div class="p-4 space-y-4">
          <!-- Slider 1: Revenue Growth -->
          <div class="space-y-1.5">
            <div class="flex items-center justify-between text-xs">
              <label for="dcf-growth" class="text-[var(--text-secondary)] font-medium">
                5-Year Revenue Growth (CAGR)
              </label>
              <span class="mono-num font-semibold text-[var(--text-primary)]">
                {growthPct.toFixed(1)}%
              </span>
            </div>
            <input
              id="dcf-growth"
              type="range"
              min="-5"
              max="35"
              step="0.5"
              bind:value={growthPct}
              oninput={scheduleRecalc}
              class="dcf-slider"
            />
          </div>

          <!-- Slider 2: Target FCF Margin -->
          <div class="space-y-1.5">
            <div class="flex items-center justify-between text-xs">
              <label for="dcf-fcf" class="text-[var(--text-secondary)] font-medium">
                Target Free Cash Flow Margin
              </label>
              <span class="mono-num font-semibold text-[var(--text-primary)]">
                {fcfMarginPct.toFixed(1)}%
              </span>
            </div>
            <input
              id="dcf-fcf"
              type="range"
              min="2"
              max="55"
              step="0.5"
              bind:value={fcfMarginPct}
              oninput={scheduleRecalc}
              class="dcf-slider"
            />
          </div>

          <!-- Slider 3: WACC -->
          <div class="space-y-1.5">
            <div class="flex items-center justify-between text-xs">
              <label for="dcf-wacc" class="text-[var(--text-secondary)] font-medium">
                Discount Rate (WACC)
              </label>
              <span class="mono-num font-semibold text-[var(--text-primary)]">
                {waccPct.toFixed(1)}%
              </span>
            </div>
            <input
              id="dcf-wacc"
              type="range"
              min="5"
              max="16"
              step="0.25"
              bind:value={waccPct}
              oninput={scheduleRecalc}
              class="dcf-slider"
            />
          </div>

          <!-- Slider 4: Terminal Growth -->
          <div class="space-y-1.5">
            <div class="flex items-center justify-between text-xs">
              <label for="dcf-term" class="text-[var(--text-secondary)] font-medium">
                Terminal Growth Rate
              </label>
              <span class="mono-num font-semibold text-[var(--text-primary)]">
                {terminalPct.toFixed(2)}%
              </span>
            </div>
            <input
              id="dcf-term"
              type="range"
              min="0.5"
              max="4.5"
              step="0.25"
              bind:value={terminalPct}
              oninput={scheduleRecalc}
              class="dcf-slider"
            />
          </div>

          {#if dcfError}
            <div class="text-xs text-[var(--accent-crimson)]">{dcfError}</div>
          {/if}

          <!-- Enterprise -> Equity Bridge -->
          {#if displayedDcf}
            <div class="card-elevated p-3.5 space-y-2 text-xs">
              <div class="flex items-center justify-between pb-1.5 hairline-b">
                <span class="font-semibold text-[var(--text-primary)] flex items-center gap-1.5">
                  <Calculator class="w-3.5 h-3.5 text-[var(--accent-primary)]" />
                  Intrinsic Valuation Bridge
                </span>
                {#if computing}
                  <Loader2 class="w-3.5 h-3.5 animate-spin text-[var(--accent-primary)]" />
                {/if}
              </div>
              <div class="flex justify-between">
                <span class="text-[var(--text-secondary)]">PV of Projected FCF</span>
                <span class="mono-num text-[var(--text-primary)]">
                  {fmtCompactCurrency(
                    displayedDcf.sum_pv_fcf ??
                      displayedDcf.projections?.reduce((s, p) => s + p.pv_of_fcf, 0)
                  )}
                </span>
              </div>
              <div class="flex justify-between">
                <span class="text-[var(--text-secondary)]">PV of Terminal Value</span>
                <span class="mono-num text-[var(--text-primary)]">
                  {fmtCompactCurrency(displayedDcf.pv_terminal_value)}
                </span>
              </div>
              <div class="flex justify-between font-medium pt-1 hairline-t">
                <span class="text-[var(--text-primary)]">Enterprise Value</span>
                <span class="mono-num text-[var(--text-primary)]">
                  {fmtCompactCurrency(displayedDcf.enterprise_value)}
                </span>
              </div>
              <div class="flex justify-between font-medium">
                <span class="text-[var(--text-primary)]">Implied Equity Value</span>
                <span class="mono-num text-[var(--text-primary)]">
                  {fmtCompactCurrency(displayedDcf.equity_value)}
                </span>
              </div>
              <div class="flex justify-between items-baseline pt-1.5 hairline-t">
                <span class="font-semibold text-[var(--text-primary)]">Intrinsic Value / Share</span>
                <div class="text-right">
                  <span class="text-base font-bold mono-num text-[var(--accent-primary)]">
                    {fmtPrice(displayedDcf.intrinsic_value_per_share)}
                  </span>
                  {#if displayedDcf.upside_pct !== null}
                    <span class="ml-1.5 text-[11px] mono-num font-semibold {deltaClass(displayedDcf.upside_pct)}">
                      ({fmtPercent(displayedDcf.upside_pct, 1, true)})
                    </span>
                  {/if}
                </div>
              </div>
            </div>
          {/if}
        </div>
      </section>

      <!-- Right Column: 5x5 Sensitivity Heatmap + Projected FCF Table -->
      <div class="xl:col-span-7 space-y-5">
        <!-- 5x5 WACC vs Terminal Growth Sensitivity Heatmap -->
        <section class="card overflow-hidden">
          <div class="px-4 py-3 hairline-b flex items-center justify-between gap-2">
            <div>
              <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                5×5 WACC vs Terminal Growth Sensitivity Matrix
              </h3>
              <p class="text-[11px] text-[var(--text-muted)]">
                Implied share price shaded relative to current market price ({fmtPrice(currentPrice)})
              </p>
            </div>
          </div>

          {#if displayedSensitivity && displayedSensitivity.intrinsic_values?.length > 0}
            <div class="p-4 overflow-x-auto">
              <table class="w-full border-separate border-spacing-1 text-center text-xs mono-num">
                <thead>
                  <tr>
                    <th class="py-1.5 px-2 text-left text-[10px] font-sans uppercase tracking-wider text-[var(--text-muted)]">
                      WACC \ Term. g
                    </th>
                    {#each displayedSensitivity.terminal_growth_values as tg}
                      <th class="py-1.5 px-2 text-[11px] font-semibold text-[var(--text-secondary)]">
                        {fmtPercentFromDecimal(tg, 2)}
                      </th>
                    {/each}
                  </tr>
                </thead>
                <tbody>
                  {#each displayedSensitivity.wacc_values as waccVal, rIdx}
                    <tr>
                      <td class="py-2 px-2 text-left text-[11px] font-semibold text-[var(--text-secondary)]">
                        {fmtPercentFromDecimal(waccVal, 1)}
                      </td>
                      {#each displayedSensitivity.intrinsic_values[rIdx] ?? [] as cellVal, cIdx}
                        {@const isCenter =
                          rIdx === Math.floor(displayedSensitivity.wacc_values.length / 2) &&
                          cIdx === Math.floor(displayedSensitivity.terminal_growth_values.length / 2)}
                        <td
                          class="py-2 px-2 rounded border font-semibold transition-transform {heatmapCellStyle(
                            cellVal
                          )} {isCenter ? 'ring-2 ring-[var(--accent-primary)]' : ''}"
                        >
                          {fmtPrice(cellVal, 2)}
                        </td>
                      {/each}
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {:else}
            <div class="p-8 text-center text-xs text-[var(--text-muted)]">
              Sensitivity matrix unavailable.
            </div>
          {/if}
        </section>

        <!-- Projected Free Cash Flow Table -->
        {#if displayedDcf?.projections && displayedDcf.projections.length > 0}
          <section class="card overflow-hidden">
            <div class="px-4 py-3 hairline-b flex items-center justify-between">
              <h3 class="text-xs font-semibold uppercase tracking-wider text-[var(--text-primary)]">
                Projected Free Cash Flow Schedule
              </h3>
              <span class="text-[11px] text-[var(--text-muted)]">
                Terminal Value: <span class="mono-num font-medium text-[var(--text-primary)]">{fmtCompactCurrency(displayedDcf.terminal_value)}</span>
              </span>
            </div>
            <div class="overflow-x-auto">
              <table class="w-full text-left border-collapse text-xs">
                <thead>
                  <tr class="hairline-b bg-[var(--bg-elevated)]/60 text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
                    <th class="py-2 pl-4 pr-3">Year</th>
                    <th class="py-2 px-3 text-right">Growth</th>
                    <th class="py-2 px-3 text-right">Proj. Revenue</th>
                    <th class="py-2 px-3 text-right">FCF Margin</th>
                    <th class="py-2 px-3 text-right">Proj. FCF</th>
                    <th class="py-2 px-3 text-right">Disc. Factor</th>
                    <th class="py-2 pl-3 pr-4 text-right">PV of FCF</th>
                  </tr>
                </thead>
                <tbody class="divide-y divide-[var(--border-subtle)] mono-num">
                  {#each displayedDcf.projections as row (row.year)}
                    <tr class="hover:bg-[var(--bg-hover)]/35">
                      <td class="py-2 pl-4 pr-3 font-semibold text-[var(--text-primary)] whitespace-nowrap">
                        FY{row.fiscal_year} <span class="text-[10px] text-[var(--text-muted)]">(Y{row.year})</span>
                      </td>
                      <td class="py-2 px-3 text-right text-[var(--text-secondary)]">
                        {fmtPercentFromDecimal(row.revenue_growth, 1)}
                      </td>
                      <td class="py-2 px-3 text-right text-[var(--text-secondary)]">
                        {fmtCompactCurrency(row.projected_revenue)}
                      </td>
                      <td class="py-2 px-3 text-right text-[var(--text-secondary)]">
                        {fmtPercentFromDecimal(row.fcf_margin, 1)}
                      </td>
                      <td class="py-2 px-3 text-right text-[var(--accent-emerald)] font-medium">
                        {fmtCompactCurrency(row.projected_fcf)}
                      </td>
                      <td class="py-2 px-3 text-right text-[var(--text-muted)]">
                        {fmtNumber(row.discount_factor, 3)}x
                      </td>
                      <td class="py-2 pl-3 pr-4 text-right font-semibold text-[var(--text-primary)]">
                        {fmtCompactCurrency(row.pv_of_fcf)}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </section>
        {/if}
      </div>
    </div>
  </div>
{/if}
