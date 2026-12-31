import { afterEach, describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import HomeReadings from '../lib/components/performance/HomeReadings.svelte';
import OverviewView from '../routes/dashboard/OverviewView.svelte';
import type { CpuMetrics, HeatLevel, HeatReading, MemoryMetrics } from '../lib/models/types';
import { diskGrowthStore } from '../lib/stores/diskGrowth.svelte';
import { memoryStore } from '../lib/stores/memory.svelte';
import { platformCapabilitiesStore } from '../lib/stores/platformCapabilities.svelte';
import { systemMetricsStore } from '../lib/stores/systemMetrics.svelte';
import { busiestApps, cpuReading, heatHeadline, heatReading, heatTone, largestApps } from '../lib/utils/systemReadings';
import { goldenCapabilitiesByPlatform } from '../lib/models/platformCapabilities';

const heat = (level: HeatLevel | null, chip_celsius: number | null = null): HeatReading => ({ level, chip_celsius });
const cpu = (usage_percent: number | null, reading: HeatReading): CpuMetrics => ({
  state: 'fresh', usage_percent, sample_interval_ms: 2500, sampled_at: Date.now(), stale_after_ms: 3000, cores: 8, reason: null, heat: reading,
});
const memory = (busiest_apps: MemoryMetrics['busiest_apps']): MemoryMetrics => ({
  total_bytes: 16 * 1024 ** 3, used_bytes: 10 * 1024 ** 3, available_bytes: 6 * 1024 ** 3, free_bytes: 1024 ** 3,
  compressed_bytes: 0, swap_used_bytes: 0, swap_total_bytes: 0, pressure: 'normal', timestamp: 1_800_000_000,
  top_processes: Array.from({ length: 7 }, (_, index) => ({
    pid: index + 1, pids: [index + 1], name: `App ${index + 1}`, memory_bytes: (7 - index) * 1024 ** 3, process_count: 1, can_terminate: false, termination_lease_id: null,
  })),
  busiest_apps,
});

afterEach(() => {
  systemMetricsStore.reset();
  memoryStore.memory = null;
  memoryStore.disk = null;
  diskGrowthStore.growth = null;
  platformCapabilitiesStore.reset();
});

describe('heat (#624)', () => {
  it('shows the temperature until macOS reports heat, then its word', () => {
    expect(cpuReading(cpu(12.4, heat('normal', 47.6)))).toBe('12% · 48°C');
    expect(cpuReading(cpu(91, heat('warm', 90)))).toBe('91% · Warm');
    expect(cpuReading(cpu(91, heat('hot', 98)))).toBe('91% · Hot');
    // A chip whose sensors are not known, and a system that states nothing.
    expect(cpuReading(cpu(12, heat('normal')))).toBe('12%');
    expect(cpuReading(cpu(12, heat(null)))).toBe('12%');
  });

  it('never turns a number of degrees into a verdict', () => {
    expect(heatReading(heat('normal', 101))).toBe('Normal heat · 101°C on the chip');
    expect(heatTone(heat('normal', 101))).toBe('default');
    expect(heatHeadline(heat('normal', 101), memory([]))).toBeNull();
    expect(heatReading(heat(null, 60))).toBe('60°C on the chip');
    expect(heatReading(heat(null))).toBeNull();
  });

  it('names an app for the heat only when it does enough of the work', () => {
    const app = (percent: number) => [{ name: 'Xcode', percent, process_count: 3 }];
    expect(heatHeadline(heat('hot'), memory(app(62.3)))).toBe('This Mac is hot. Xcode uses 62% of the processor.');
    expect(heatHeadline(heat('critical'), memory(app(3)))).toBe('This Mac is hot, so macOS is slowing it down.');
    expect(heatHeadline(heat('hot'), memory(null))).toBe('This Mac is hot, so macOS is slowing it down.');
    expect(heatHeadline(heat('warm'), memory(app(62)))).toBeNull();
  });

  it('tells no busy app from not measured yet', () => {
    expect(busiestApps(memory(null))).toBeNull();
    expect(busiestApps(memory([]))).toEqual([]);
    // Listed means it did something, so it never reads as zero.
    expect(busiestApps(memory([{ name: 'Mail', percent: 0.5, process_count: 1 }]))).toEqual([{ name: 'Mail', amount: '1%' }]);
    expect(largestApps(memory(null)).map((app) => app.name)).toEqual(['App 1', 'App 2', 'App 3', 'App 4', 'App 5']);
  });
});

describe('Home readings (#624)', () => {
  const props = { memoryAvailable: true, cpuAvailable: true };

  it('says the heat in the button, for people who cannot see the gauge', () => {
    systemMetricsStore.cpu = cpu(91, heat('hot', 98.2));
    const body = render(HomeReadings, { props }).body;
    expect(body).toContain('aria-label="CPU, 91%, Hot · 98°C on the chip, Open CPU details"');
    expect(body).toContain('data-tone="warning"');
  });

  it('shows the first app without pointing at anything, and says it', () => {
    memoryStore.memory = memory([{ name: 'Xcode', percent: 62, process_count: 3 }]);
    systemMetricsStore.cpu = cpu(91, heat('normal', 60));
    const body = render(HomeReadings, { props }).body;
    expect(body).toContain('App 1 7 GB, Open memory details"');
    expect(body).toContain('Xcode 62%, Open CPU details"');
    // The rest waits in the card.
    expect(body).not.toContain('App 2');
  });

  it('says that no app is busy, and nothing while that is not known', () => {
    systemMetricsStore.cpu = cpu(3, heat('normal', 40));
    memoryStore.memory = memory(null);
    expect(render(HomeReadings, { props }).body).not.toContain('No busy app');
    memoryStore.memory = memory([]);
    expect(render(HomeReadings, { props }).body).toContain('No busy app');
  });

  it('offers a card only when there is something behind the reading', () => {
    const cards = () => render(HomeReadings, { props }).body.match(/aria-haspopup/g)?.length ?? 0;
    expect(cards()).toBe(0);
    memoryStore.memory = memory(null);
    systemMetricsStore.cpu = cpu(12, heat('normal', 40));
    expect(cards()).toBe(1);
    memoryStore.memory = memory([]);
    expect(cards()).toBe(2);
  });

  it('names what grew under Disk, and heat at the top only while it is hot', () => {
    platformCapabilitiesStore.capabilities = goldenCapabilitiesByPlatform.macos;
    memoryStore.memory = memory([{ name: 'Xcode', percent: 62, process_count: 3 }]);
    memoryStore.disk = { total_bytes: 2e11, used_bytes: 1e11, available_bytes: 1e11, percent_used: 50 } as unknown as typeof memoryStore.disk;
    diskGrowthStore.growth = { days: 7, free_before: 0, free_after: 0, grown: [{ name: 'Xcode DerivedData', grown_by: 6e9 }] } as unknown as typeof diskGrowthStore.growth;
    systemMetricsStore.cpu = cpu(50, heat('normal', 60));
    const calm = render(OverviewView).body;
    expect(calm).toMatch(/Xcode DerivedData \+[\d.]+ GB, Open disk details/);
    expect(calm).not.toContain('This Mac is hot');
    systemMetricsStore.cpu = cpu(91, heat('hot', 98));
    expect(render(OverviewView).body).toContain('This Mac is hot. Xcode uses 62% of the processor.');
  });
});
