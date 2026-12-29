import { afterEach, describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import CpuPanel from '../lib/components/performance/CpuPanel.svelte';
import BatteryPanel from '../lib/components/performance/BatteryPanel.svelte';
import PerformanceView from '../routes/dashboard/PerformanceView.svelte';
import OverviewView from '../routes/dashboard/OverviewView.svelte';
import { platformCapabilitiesStore } from '../lib/stores/platformCapabilities.svelte';
import { goldenCapabilitiesByPlatform } from '../lib/models/platformCapabilities';
import { systemMetricsStore } from '../lib/stores/systemMetrics.svelte';
import { memoryStore } from '../lib/stores/memory.svelte';

/** The visible text of server-rendered HTML: a reading's unit sits in its own span (#541). */
const visibleText = (html: string) => html.replace(/<!--.*?-->|<[^>]+>/g, '');


afterEach(() => {
  systemMetricsStore.reset();
  memoryStore.memory = null;
  memoryStore.error = null;
  platformCapabilitiesStore.reset();
});

const cpuBase = {
  sample_interval_ms: 2500,
  sampled_at: Date.now(),
  stale_after_ms: 3000,
  cores: 8,
  reason: null,
};

describe('performance readings', () => {
  it.each([
    ['normal', 'Low'],
    ['warning', 'Elevated'],
    ['critical', 'Critical'],
  ] as const)('Overview keeps measured memory distinct from %s pressure', (pressure, label) => {
    memoryStore.memory = {
      total_bytes: 16 * 1024 ** 3, used_bytes: 10 * 1024 ** 3,
      available_bytes: 6 * 1024 ** 3, free_bytes: 1024 ** 3,
      compressed_bytes: 0, swap_used_bytes: 0, swap_total_bytes: 0,
      pressure, timestamp: 1_800_000_000, top_processes: [],
    };
    platformCapabilitiesStore.capabilities = goldenCapabilitiesByPlatform.macos;
    const body = render(OverviewView).body;
    expect(visibleText(body)).toContain('10 GB');
    expect(body).toContain(`aria-label="Memory, 10 GB of 16 GB, ${label} pressure, Open memory details"`);
  });

  it('Overview distinguishes unread and unavailable memory without inventing usage', () => {
    platformCapabilitiesStore.capabilities = goldenCapabilitiesByPlatform.macos;
    const unread = render(OverviewView).body;
    expect(unread).toContain('Memory, not read yet');
    expect(unread).not.toContain('0 B');
    platformCapabilitiesStore.capabilities = {
      ...goldenCapabilitiesByPlatform.macos,
      memory_metrics: { status: 'unavailable', reason: 'No memory adapter' },
    };
    const body = render(OverviewView).body;
    expect(body).not.toContain('Open memory details');
    expect(body).not.toContain('0 B');
  });

  it('cpu fresh renders the measured value, window and real history', () => {
    systemMetricsStore.cpu = { ...cpuBase, state: 'fresh', usage_percent: 37.5 };
    systemMetricsStore.cpuHistory = [
      { at: Date.now() - 2500, percent: 20 },
      { at: Date.now(), percent: 40 },
    ];
    const { body } = render(CpuPanel);
    expect(body).toContain('37.5');
    expect(body).toContain('Logical cores');
    expect(body).toContain('2.5 s');
    expect(body).not.toContain('Paused');
    expect(body).toContain('not the sum of per-process values');
    expect(body).toContain('Gaps show periods without a recorded reading.');
    expect(body).toContain('2 samples');
  });

  it('cpu warmup states the state instead of 0%', () => {
    systemMetricsStore.cpu = { ...cpuBase, state: 'warmup', usage_percent: null, sampled_at: null, sample_interval_ms: null };
    const { body } = render(CpuPanel);
    expect(body).toContain('Warming up');
    expect(body).not.toContain('0.0%');
    expect(body).toContain('No readings in this window');
    expect(body).not.toContain('<polyline');
  });

  it('a long CPU measurement window does not connect missing foreground readings', () => {
    systemMetricsStore.cpu = { ...cpuBase, state: 'fresh', usage_percent: 40, sample_interval_ms: 45_000, sampled_at: 150_000 };
    systemMetricsStore.cpuHistoryEndAt = 150_000;
    systemMetricsStore.cpuHistory = [
      { at: 100_000, percent: 10 },
      { at: 102_500, percent: 20 },
      { at: 147_500, percent: 30 },
      { at: 150_000, percent: 40 },
    ];

    const body = render(CpuPanel).body;
    expect(body).toContain('45.0 s');
    expect(body.match(/<polyline /g)).toHaveLength(2);
    expect(body).toContain('1 recording gap; missing readings are not connected.');
  });

  it('cpu stale keeps the last real reading and labels it paused', () => {
    systemMetricsStore.cpu = { ...cpuBase, state: 'stale', usage_percent: 12.5 };
    const { body } = render(CpuPanel);
    expect(body).toContain('12.5');
    expect(body).toContain('Paused');
    expect(body).toContain('This is the last reading');
  });

  it('cpu unavailable and failed carry the backend reason', () => {
    systemMetricsStore.cpu = { ...cpuBase, state: 'unavailable', usage_percent: null, reason: 'no CPU adapter here' };
    const unavailable = render(CpuPanel).body;
    expect(unavailable).toContain('Unavailable');
    expect(unavailable).toContain('no CPU adapter here');

    systemMetricsStore.cpu = { ...cpuBase, state: 'failed', usage_percent: null, reason: 'probe died' };
    const failed = render(CpuPanel).body;
    expect(failed).toContain('Read failed');
    expect(failed).toContain('probe died');
  });

  it('cpu surfaces a store error', () => {
    systemMetricsStore.cpuError = 'IPC exploded';
    const { body } = render(CpuPanel);
    expect(body).toContain('IPC exploded');
    expect(body).toContain('Read failed');
  });

  it('battery present renders percent, state, estimate and source', () => {
    systemMetricsStore.battery = {
      presence: 'present',
      charge_state: 'charging',
      percent: 76,
      time_remaining_seconds: 3 * 3600 + 25 * 60,
      power_source: 'battery',
      sampled_at: Date.now(),
      reason: null,
    };
    const { body } = render(BatteryPanel);
    expect(body).toContain('76');
    expect(body).toContain('Charging');
    expect(body).toContain('3 h 25 min remaining');
    expect(body).toContain('Power source');
    expect(body).toContain('Battery');
  });

  it('battery without a percent says so, and absent/unavailable stay distinct', () => {
    systemMetricsStore.battery = {
      presence: 'present',
      charge_state: 'discharging',
      percent: null,
      time_remaining_seconds: null,
      power_source: 'ac',
      sampled_at: Date.now(),
      reason: null,
    };
    const noPercent = render(BatteryPanel).body;
    expect(noPercent).toContain('Charge level unavailable');
    expect(noPercent).not.toContain('>0%');
    expect(noPercent).toContain('AC power');
    expect(noPercent).not.toContain('remaining');

    systemMetricsStore.battery = {
      presence: 'absent',
      charge_state: 'unknown',
      percent: null,
      time_remaining_seconds: null,
      power_source: 'ac',
      sampled_at: null,
      reason: null,
    };
    expect(render(BatteryPanel).body).toContain('No battery');

    systemMetricsStore.battery = {
      presence: 'unavailable',
      charge_state: 'unknown',
      percent: null,
      time_remaining_seconds: null,
      power_source: 'unknown',
      sampled_at: null,
      reason: 'the platform withheld the battery reading',
    };
    const unavailable = render(BatteryPanel).body;
    expect(unavailable).toContain('Battery unavailable');
    expect(unavailable).toContain('the platform withheld the battery reading');
  });

  it('shows every reading on one line each, then one reading in full (#606)', () => {
    const empty = render(PerformanceView).body;
    expect(empty).toContain('This Mac');
    expect(empty).not.toContain('role="tab');
    // Nothing is measured yet, so nothing is drawn as a zero.
    expect(visibleText(empty)).not.toMatch(/\b0(%| B)/);
    for (const route of ['memory', 'cpu', 'disks', 'battery']) expect(empty).toContain(`data-page="${route}"`);

    memoryStore.memory = {
      total_bytes: 16 * 1024 ** 3,
      used_bytes: 10 * 1024 ** 3,
      available_bytes: 3 * 1024 ** 3,
      free_bytes: 610 * 1024 ** 2,
      compressed_bytes: 2.4 * 1024 ** 3,
      swap_used_bytes: 512 * 1024 ** 2,
      swap_total_bytes: 4 * 1024 ** 3,
      pressure: 'normal',
      timestamp: Math.floor(Date.now() / 1000),
      top_processes: [
        { pid: 1, pids: [1], name: '한국어 개발 앱', memory_bytes: 100 * 1024 ** 3, process_count: 100, can_terminate: true, termination_lease_id: 'l1' },
        { pid: 2, pids: [2], name: 'Protected', memory_bytes: 9 * 1024 ** 2, process_count: 1, can_terminate: false, termination_lease_id: null },
      ],
    };
    const measured = render(PerformanceView).body;
    expect(measured).toContain('This Mac has room to work');
    expect(measured).toContain('aria-label="Memory, 10 GB of 16 GB"');
    const closed = render(PerformanceView, { props: { closedReason: (route: string) => route === 'battery' ? 'No battery adapter' : undefined } }).body;
    expect(closed).toContain('aria-label="Battery, No battery adapter"');

    systemMetricsStore.battery = { presence: 'absent', charge_state: 'unknown', percent: null, time_remaining_seconds: null, power_source: 'ac', sampled_at: null, reason: null };
    expect(render(PerformanceView).body).not.toContain('data-page="battery"');
    systemMetricsStore.battery = null;

    const memoryTab = render(PerformanceView, { props: { reading: 'memory' } }).body;
    expect(memoryTab).toContain('Memory pressure: Low');
    expect(memoryTab).toContain('한국어 개발 앱');
    expect(memoryTab.match(/data-process-row/g)).toHaveLength(2);
    expect(memoryTab).not.toContain('backdrop-blur');
    expect(memoryTab).not.toContain('Memory looks healthy');
    expect(memoryTab.toLowerCase()).not.toContain('unknown');

    const batteryTab = render(PerformanceView, { props: { reading: 'battery' } }).body;
    expect(batteryTab).toContain('Reading the battery…');
    expect(batteryTab).not.toContain('Memory pressure');
  });
});
