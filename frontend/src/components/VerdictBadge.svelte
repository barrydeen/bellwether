<script lang="ts">
  interface Props {
    type?: 'verdict' | 'sentiment' | 'materiality' | 'category' | 'conviction';
    value: string | null | undefined;
    size?: 'sm' | 'md';
  }

  let { type = 'verdict', value, size = 'sm' }: Props = $props();

  let styleClass = $derived.by(() => {
    const v = (value ?? '').toLowerCase().trim();
    if (!v) return 'bg-[var(--bg-elevated)] text-[var(--text-muted)] border-[var(--border-subtle)]';

    if (type === 'verdict') {
      if (v.includes('strong buy') || v === 'buy' || v.includes('outperform')) {
        return 'bg-[var(--accent-emerald-soft)] text-[var(--accent-emerald)] border-[var(--accent-emerald)]/30';
      }
      if (v.includes('hold') || v.includes('watch') || v.includes('neutral')) {
        return 'bg-[var(--accent-amber-soft)] text-[var(--accent-amber)] border-[var(--accent-amber)]/30';
      }
      if (v.includes('caution') || v.includes('avoid') || v.includes('sell') || v.includes('underperform')) {
        return 'bg-[var(--accent-crimson-soft)] text-[var(--accent-crimson)] border-[var(--accent-crimson)]/30';
      }
    }

    if (type === 'sentiment') {
      if (v === 'bullish' || v === 'positive') {
        return 'bg-[var(--accent-emerald-soft)] text-[var(--accent-emerald)] border-[var(--accent-emerald)]/30';
      }
      if (v === 'bearish' || v === 'negative') {
        return 'bg-[var(--accent-crimson-soft)] text-[var(--accent-crimson)] border-[var(--accent-crimson)]/30';
      }
      return 'bg-[var(--accent-amber-soft)] text-[var(--accent-amber)] border-[var(--accent-amber)]/30';
    }

    if (type === 'materiality') {
      if (v === 'high') {
        return 'bg-[var(--accent-crimson-soft)] text-[var(--accent-crimson)] border-[var(--accent-crimson)]/30';
      }
      if (v === 'medium') {
        return 'bg-[var(--accent-amber-soft)] text-[var(--accent-amber)] border-[var(--accent-amber)]/30';
      }
      return 'bg-[var(--bg-elevated)] text-[var(--text-secondary)] border-[var(--border-subtle)]';
    }

    if (type === 'category') {
      if (v === 'owned') {
        return 'bg-[var(--accent-primary-soft)] text-[var(--accent-primary)] border-[var(--accent-primary)]/30';
      }
      return 'bg-[var(--bg-elevated)] text-[var(--text-secondary)] border-[var(--border-subtle)]';
    }

    if (type === 'conviction') {
      if (v === 'high') {
        return 'bg-[var(--accent-primary-soft)] text-[var(--accent-primary)] border-[var(--accent-primary)]/30';
      }
      return 'bg-[var(--bg-elevated)] text-[var(--text-secondary)] border-[var(--border-subtle)]';
    }

    return 'bg-[var(--bg-elevated)] text-[var(--text-secondary)] border-[var(--border-subtle)]';
  });

  let label = $derived.by(() => {
    if (!value) return '—';
    if (type === 'materiality') return `${value.toUpperCase()} MAT`;
    if (type === 'sentiment' || type === 'category') {
      return value.charAt(0).toUpperCase() + value.slice(1).toLowerCase();
    }
    return value;
  });
</script>

{#if value}
  <span
    class="inline-flex items-center font-medium tracking-wide border rounded-md whitespace-nowrap {styleClass} {size === 'sm'
      ? 'text-[11px] px-2 py-0.5'
      : 'text-xs px-2.5 py-1'}"
  >
    {label}
  </span>
{/if}
