export type ThemeMode = 'dark' | 'light';

class ThemeStore {
  mode = $state<ThemeMode>('dark');

  constructor() {
    if (typeof window !== 'undefined') {
      const saved = localStorage.getItem('bellwether_theme') as ThemeMode | null;
      this.mode = saved === 'light' ? 'light' : 'dark';
      this.apply();
    }
  }

  toggle() {
    this.mode = this.mode === 'dark' ? 'light' : 'dark';
    if (typeof window !== 'undefined') {
      localStorage.setItem('bellwether_theme', this.mode);
    }
    this.apply();
  }

  private apply() {
    if (typeof document !== 'undefined') {
      document.documentElement.classList.toggle('dark', this.mode === 'dark');
    }
  }

  get isDark() {
    return this.mode === 'dark';
  }

  get chartColors() {
    return this.mode === 'dark'
      ? {
          text: '#94a3b8',
          textStrong: '#e2e8f0',
          grid: 'rgba(148, 163, 184, 0.12)',
          axis: '#334155',
          tooltipBg: '#0f172a',
          tooltipBorder: '#334155',
          blue: '#3b82f6',
          cyan: '#06b6d4',
          emerald: '#10b981',
          amber: '#f59e0b',
          crimson: '#ef4444',
          violet: '#8b5cf6',
          slate: '#64748b',
        }
      : {
          text: '#475569',
          textStrong: '#0f172a',
          grid: 'rgba(15, 23, 42, 0.08)',
          axis: '#cbd5e1',
          tooltipBg: '#ffffff',
          tooltipBorder: '#cbd5e1',
          blue: '#2563eb',
          cyan: '#0891b2',
          emerald: '#059669',
          amber: '#d97706',
          crimson: '#dc2626',
          violet: '#7c3aed',
          slate: '#64748b',
        };
  }
}

export const theme = new ThemeStore();
