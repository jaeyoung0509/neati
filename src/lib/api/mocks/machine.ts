/** Memory, processor, battery, disks and Docker as the preview shows them. */
import type {
  BatteryMetrics,
  LidWorkState,
  CpuMetrics,
  DiskGrowth,
  DiskVolume,
  DockerStatus,
  LocalModelInventory,
  MemoryMetrics,
} from '../../models/types';
import { settingsMock } from './settings';

export const machineMock = {
  async getMemoryMetrics(): Promise<MemoryMetrics> {
    return {
      total_bytes: 16 * 1024 * 1024 * 1024,
      used_bytes: 11.8 * 1024 * 1024 * 1024,
      available_bytes: 4.2 * 1024 * 1024 * 1024,
      free_bytes: 1.2 * 1024 * 1024 * 1024,
      compressed_bytes: 2.1 * 1024 * 1024 * 1024,
      swap_used_bytes: 650 * 1024 * 1024,
      swap_total_bytes: 2 * 1024 * 1024 * 1024,
      pressure: 'normal',
      top_processes: [
        { pid: 102, pids: [102, 106, 107, 108], name: 'Google Chrome', memory_bytes: 6.9 * 1024 * 1024 * 1024, process_count: 109, can_terminate: true, termination_lease_id: 'mock-lease-chrome' },
        { pid: 101, pids: [101, 109], name: 'Cursor', memory_bytes: 2.8 * 1024 * 1024 * 1024, process_count: 14, can_terminate: true, termination_lease_id: 'mock-lease-cursor' },
        { pid: 103, pids: [103, 110, 111, 112], name: 'Docker Desktop', memory_bytes: 1.6 * 1024 * 1024 * 1024, process_count: 4, can_terminate: true, termination_lease_id: 'mock-lease-docker' },
        { pid: 105, pids: [105, 114, 115], name: 'Xcode', memory_bytes: 1.4 * 1024 * 1024 * 1024, process_count: 6, can_terminate: true, termination_lease_id: 'mock-lease-xcode' },
        { pid: 104, pids: [104, 113], name: 'Claude', memory_bytes: 840 * 1024 * 1024, process_count: 2, can_terminate: true, termination_lease_id: 'mock-lease-claude' },
      ],
      busiest_apps: [
        { name: 'Xcode', percent: 9.4, process_count: 6 },
        { name: 'Google Chrome', percent: 5.2, process_count: 109 },
        { name: 'Claude', percent: 2.6, process_count: 2 },
      ],
      timestamp: Math.floor(Date.now() / 1000),
    };
  },

  async getCpuMetrics(): Promise<CpuMetrics> {
    // Preview data, labelled as such by the preview-data indicator. The shape
    // is the real one, so the interface exercises every field it renders.
    const sampledAt = Date.now();
    const wave = Math.sin(sampledAt / 9000);
    return {
      state: 'fresh',
      usage_percent: Math.round((22 + wave * 14) * 10) / 10,
      sample_interval_ms: 2500,
      sampled_at: sampledAt,
      stale_after_ms: 3000,
      cores: 8,
      reason: null,
      heat: { level: 'normal', chip_celsius: Math.round(52 + wave * 6) },
    };
  },

  async getLidWork(): Promise<LidWorkState> {
    const now = Math.floor(Date.now() / 1000);
    const { lid_work: limits } = await settingsMock.getSettings();
    const works = !limits.apps?.length || limits.apps.includes('Claude');
    return {
      has_lid: true,
      ready: (limits.enabled ?? false) && works,
      source: works ? { kind: 'app', name: 'Claude' } : null,
      stop: works ? null : 'nothing_works',
      plugged_in: false,
      battery_percent: 76,
      online: true,
      heat: 'normal',
      chip_celsius: 52,
      last_trip: {
        closed_at: now - 3 * 3600,
        ended_at: now - 3 * 3600 + 47 * 60,
        battery_at_start: 91,
        battery_at_end: 84,
        stop: 'nothing_works',
        slept_anyway: false,
      },
      ai_apps: ['Claude', 'ChatGPT', 'Codex'],
      error: null,
    };
  },

  async getBatteryMetrics(): Promise<BatteryMetrics> {
    return {
      presence: 'present',
      charge_state: 'discharging',
      percent: 76,
      time_remaining_seconds: 3 * 3600 + 25 * 60,
      power_source: 'battery',
      sampled_at: Date.now(),
      reason: null,
    };
  },

  async terminateMemoryGroup(
    leaseId: string,
    mode: 'graceful' | 'force'
  ): Promise<{ terminated_count: number; outcome: 'released' | 'still_listening' | 'ownership_changed'; fresh_lease_id: string | null }> {
    if (!leaseId.startsWith('mock-lease-')) {
      throw new Error('Termination snapshot expired; refresh and try again.');
    }
    // Simulate a graceful attempt on Cursor that needs force escalation.
    if (leaseId === 'mock-lease-cursor' && mode === 'graceful') {
      return {
        terminated_count: 1,
        outcome: 'still_listening',
        fresh_lease_id: `mock-lease-cursor-force-${Date.now()}`,
      };
    }
    return {
      terminated_count: leaseId.includes('chrome') ? 109 : 1,
      outcome: 'released',
      fresh_lease_id: null,
    };
  },

  async getDiskGrowth(): Promise<DiskGrowth | null> {
    const now = Math.floor(Date.now() / 1000);
    return {
      since: now - 7 * 86_400,
      until: now,
      days: 7,
      free_before: 214_000_000_000,
      free_after: 187_000_000_000,
      grown: [
        {
          signature_id: 'ai.claude_desktop.vm',
          name: 'Claude Desktop virtual machine',
          description: 'The disk image Claude Desktop runs Cowork in. It grows with use and does not shrink by itself. It can hold work in progress, so neati never removes it.',
          bytes: 19_400_000_000,
          grown_by: 11_800_000_000,
        },
        {
          signature_id: 'dev.xcode.derived_data',
          name: 'Xcode DerivedData',
          description: 'Build output and indexes Xcode makes again for each project.',
          bytes: 14_200_000_000,
          grown_by: 6_100_000_000,
        },
      ],
    };
  },

  async getDiskVolumes(): Promise<DiskVolume[]> {
    return [
      {
        name: 'Primary Volume',
        mount_point: '/',
        file_system: 'APFS',
        disk_type: 'SSD',
        total_bytes: 228.3 * 1024 * 1024 * 1024,
        used_bytes: 190.5 * 1024 * 1024 * 1024,
        available_bytes: 37.8 * 1024 * 1024 * 1024,
        percent_used: 83.5,
        is_removable: false,
        is_primary: true,
      },
      {
        name: 'Developer SSD',
        mount_point: '/Volumes/Developer SSD',
        file_system: 'APFS',
        disk_type: 'SSD',
        total_bytes: 1_000 * 1024 * 1024 * 1024,
        used_bytes: 642 * 1024 * 1024 * 1024,
        available_bytes: 358 * 1024 * 1024 * 1024,
        percent_used: 64.2,
        is_removable: true,
        is_primary: false,
      },
    ];
  },

  async openStorageSettings(): Promise<void> {
    // No-op in browser mock
  },

  async openFullDiskAccessSettings(): Promise<void> {
    // No-op in browser mock
  },

  async getDockerStatus(): Promise<DockerStatus> {
    return {
      is_available: true,
      is_running: true,
      version: 'Docker version 27.0.3',
      error_message: null,
      overview: {
        images: { total_bytes: 7.2 * 1024 * 1024 * 1024, reclaimable_bytes: 2.1 * 1024 * 1024 * 1024 },
        build_cache: { total_bytes: 8.1 * 1024 * 1024 * 1024, reclaimable_bytes: 8.1 * 1024 * 1024 * 1024 },
        containers: { total_bytes: 1.4 * 1024 * 1024 * 1024, reclaimable_bytes: 1.4 * 1024 * 1024 * 1024 },
        volumes: { total_bytes: 1.6 * 1024 * 1024 * 1024, reclaimable_bytes: 600 * 1024 * 1024 },
        total_bytes: 18.3 * 1024 * 1024 * 1024,
        total_reclaimable_bytes: 12.2 * 1024 * 1024 * 1024,
        safe_cleanable_bytes: 10.2 * 1024 * 1024 * 1024,
      },
      images: [],
      containers: [],
      volumes: [],
    };
  },

  async pruneDocker(_signatureId: string): Promise<number> {
    return 1024 * 1024 * 1024;
  },

  async getLocalModels(): Promise<LocalModelInventory> {
    return {
      items: [
        {
          id: 'ollama.llama3:70b',
          name: 'llama3:70b',
          source: 'ollama',
          path: '~/.ollama/models/manifests/registry.ollama.ai/library/llama3/70b',
          size_bytes: 18.2 * 1024 * 1024 * 1024,
          format: 'GGUF',
          parameter_size: null,
          quantization: null,
          last_modified: Math.floor(Date.now() / 1000) - 86400 * 3,
          quality: 'fresh',
          incomplete_reason: null,
          skipped_entries: 0,
        },
        {
          id: 'ollama.qwen2.5-coder:32b',
          name: 'qwen2.5-coder:32b',
          source: 'ollama',
          path: '~/.ollama/models/manifests/registry.ollama.ai/library/qwen2.5-coder/32b',
          size_bytes: 9.8 * 1024 * 1024 * 1024,
          format: 'GGUF',
          parameter_size: null,
          quantization: null,
          last_modified: Math.floor(Date.now() / 1000) - 86400 * 1,
          quality: 'fresh',
          incomplete_reason: null,
          skipped_entries: 0,
        },
        {
          id: 'hf.meta-llama/Llama-3.2-3B',
          name: 'meta-llama/Llama-3.2-3B',
          source: 'huggingface',
          path: '~/.cache/huggingface/hub/models--meta-llama--Llama-3.2-3B',
          size_bytes: 4.2 * 1024 * 1024 * 1024,
          format: 'safetensors',
          parameter_size: null,
          quantization: null,
          last_modified: Math.floor(Date.now() / 1000) - 86400 * 5,
          quality: 'fresh',
          incomplete_reason: null,
          skipped_entries: 0,
        },
      ],
      quality: 'fresh',
      skipped_entry_count: 0,
      incomplete_reasons: [],
    };
  },

  async deleteLocalModel(_modelId: string): Promise<number | null> {
    return 4.2 * 1024 * 1024 * 1024;
  },
};
