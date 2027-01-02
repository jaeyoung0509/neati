import type { BatteryChargeState, BatteryPresence, CpuMetrics, CpuSampleState, HeatLevel, HeatReading, MemoryMetrics, MemoryPressure } from '../models/types';
import { formatBytes } from './format';
import type { LogoNames } from './toolLogos';

/**
 * Presentation copy for the read-only system readings. Every state the backend
 * can report has one label here, so Overview, Performance, and the Quick Panel
 * cannot drift into three different names for the same fact.
 */

export function cpuStateLabel(state: CpuSampleState): string {
  switch (state) {
    case 'fresh':
      return 'Live';
    case 'warmup':
      return 'Warming up';
    case 'stale':
      return 'Paused';
    case 'unavailable':
      return 'Unavailable';
    case 'failed':
      return 'Read failed';
  }
}

/** A short, factual line for a CPU reading that is not a percentage yet. */
export function cpuStateDescription(state: CpuSampleState, reason: string | null): string {
  const detail = reason ? ` ${reason}` : '';
  switch (state) {
    case 'fresh':
      return 'How busy all cores were just now.';
    case 'warmup':
      return 'Waiting for a second reading.';
    case 'stale':
      return 'This is the last reading. No new one has come in.';
    case 'unavailable':
      return `neati can’t read the CPU on this system.${detail}`;
    case 'failed':
      return `The CPU reading did not come back.${detail}`;
  }
}

export function batteryPresenceLabel(presence: BatteryPresence): string {
  switch (presence) {
    case 'present':
      return 'Battery';
    case 'absent':
      return 'No battery';
    case 'unavailable':
      return 'Battery unavailable';
  }
}

export function batteryChargeStateLabel(state: BatteryChargeState): string {
  switch (state) {
    case 'charging':
      return 'Charging';
    case 'discharging':
      return 'On battery';
    case 'full':
      return 'Fully charged';
    case 'plugged_in_not_charging':
      return 'Plugged in, not charging';
    case 'unknown':
      return 'Charge state unknown';
  }
}

export function memoryPressureLabel(pressure: MemoryPressure): string {
  switch (pressure) {
    case 'normal':
      return 'Low';
    case 'warning':
      return 'Elevated';
    case 'critical':
      return 'Critical';
  }
}

/** The system's own verdict on heat. A temperature never decides this word. */
export function heatLabel(level: HeatLevel): string {
  switch (level) {
    case 'normal':
      return 'Normal heat';
    case 'warm':
      return 'Warm';
    case 'hot':
      return 'Hot';
    case 'critical':
      return 'Very hot';
  }
}

export function heatDescription(level: HeatLevel): string {
  switch (level) {
    case 'normal':
      return 'macOS isn’t slowing anything down.';
    case 'warm':
      return 'macOS may hold back work in the background.';
    case 'hot':
      return 'macOS is slowing work down to cool this Mac.';
    case 'critical':
      return 'macOS is slowing this Mac a lot. Close something or let it rest.';
  }
}

export function isTooHot(heat: HeatReading | null | undefined): boolean {
  return heat?.level === 'hot' || heat?.level === 'critical';
}

export function heatTone(heat: HeatReading | null | undefined): 'default' | 'warning' | 'critical' {
  return heat?.level === 'critical' ? 'critical' : heat?.level === 'hot' ? 'warning' : 'default';
}

function chipTemperature(heat: HeatReading | null | undefined): string | null {
  return heat?.chip_celsius == null ? null : `${Math.round(heat.chip_celsius)}°C`;
}

/** `Hot · 98°C on the chip`, or the part that is known. */
export function heatReading(heat: HeatReading | null | undefined): string | null {
  const temperature = chipTemperature(heat);
  const parts = [heat?.level ? heatLabel(heat.level) : null, temperature ? `${temperature} on the chip` : null];
  return parts.filter(Boolean).join(' · ') || null;
}

/** `12% · 48°C`. Once macOS reports heat, its word takes the number's place. */
export function cpuReading(cpu: Pick<CpuMetrics, 'usage_percent' | 'heat'>): string {
  const { level } = cpu.heat ?? {};
  const heat = level && level !== 'normal' ? heatLabel(level) : chipTemperature(cpu.heat);
  return [`${Math.round(cpu.usage_percent ?? 0)}%`, heat].filter(Boolean).join(' · ');
}

/** What is behind a reading: an app, or a place on the disk. */
export interface Behind {
  name: string;
  amount: string;
  /** What the picture of a place is looked up by. An app's comes from its name. */
  logo?: LogoNames;
}

const APPS_NAMED = 5;

/** The apps that hold the most memory, largest first. */
export function largestApps(memory: MemoryMetrics): Behind[] {
  return memory.top_processes.slice(0, APPS_NAMED).map((app) => ({ name: app.name, amount: formatBytes(app.memory_bytes) }));
}

/** The apps that do the most work, or `null` while that is not measured yet. */
export function busiestApps(memory: MemoryMetrics | null): Behind[] | null {
  return memory?.busiest_apps?.map((app) => ({ name: app.name, amount: `${Math.max(1, Math.round(app.percent ?? 0))}%` })) ?? null;
}

/** An app below this share does not explain a hot Mac. */
const EXPLAINS_HEAT_PERCENT = 10;

/** One line for the top of Home, and only while the system says it is too hot. */
export function heatHeadline(heat: HeatReading | null | undefined, memory: MemoryMetrics | null): string | null {
  if (!isTooHot(heat)) return null;
  const app = memory?.busiest_apps?.[0];
  return app && (app.percent ?? 0) >= EXPLAINS_HEAT_PERCENT
    ? `This Mac is hot. ${app.name} uses ${Math.round(app.percent ?? 0)}% of the processor.`
    : 'This Mac is hot, so macOS is slowing it down.';
}

/**
 * Time remaining is only shown when the platform returned an estimate; the
 * unlimited marker some platforms report is filtered out by the backend, so a
 * missing value here means "not supported", not "zero".
 */
export function formatRemainingTime(seconds: number | null | undefined): string | null {
  if (seconds == null || seconds <= 0) return null;
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.round((seconds % 3600) / 60);
  if (hours <= 0) return `${Math.max(minutes, 1)} min remaining`;
  return `${hours} h ${minutes.toString().padStart(2, '0')} min remaining`;
}
