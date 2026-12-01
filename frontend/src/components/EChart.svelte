<script lang="ts">
  import { onMount } from 'svelte';
  import * as echarts from 'echarts';
  import type { EChartsOption } from 'echarts';

  interface Props {
    option: EChartsOption;
    height?: string;
    class?: string;
  }

  let { option, height = '320px', class: className = '' }: Props = $props();

  let container = $state<HTMLDivElement | null>(null);
  let chart: echarts.ECharts | null = null;

  onMount(() => {
    if (!container) return;
    chart = echarts.init(container, undefined, { renderer: 'canvas' });
    chart.setOption(option, { notMerge: true });

    const observer = new ResizeObserver(() => {
      chart?.resize();
    });
    observer.observe(container);

    return () => {
      observer.disconnect();
      chart?.dispose();
      chart = null;
    };
  });

  $effect(() => {
    if (chart && option) {
      chart.setOption(option, { notMerge: true });
    }
  });
</script>

<div
  bind:this={container}
  class="w-full {className}"
  style="height: {height};"
></div>
