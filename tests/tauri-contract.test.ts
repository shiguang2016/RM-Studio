import { describe, expect, it } from 'vitest';
import type { AssetEntry } from '../src/shared/types';
import {
  BackendError,
  JobEventQueue,
  fromRustAsset,
  fromRustIndex,
  fromRustKeyDetectResult,
  fromRustPayload,
  normalizeBackendError,
  toRustAsset,
  toRustAssetRequest,
  toRustExportRequest,
  toRustHeaderConfig,
  type RustAssetEntry
} from '../src/shared/tauri-contract';

const fsAsset: AssetEntry = {
  id: 'asset-fs',
  name: 'Title.rpgmvp',
  container: 'www/img',
  type: 'texture',
  ext: 'rpgmvp',
  size: 96,
  encrypted: true,
  source: { kind: 'fs', absPath: 'C:/game/www/img/Title.rpgmvp' }
};

const rustArchiveAsset: RustAssetEntry = {
  id: 'asset-archive',
  name: 'Actor.rvdata2',
  container: 'Game.rgss3a',
  asset_type: 'data',
  ext: 'rvdata2',
  size: 64,
  encrypted: true,
  source: {
    kind: 'rgssad',
    archive_path: 'C:/game/Game.rgss3a',
    offset: 1024,
    size: 64,
    data_key: 0xdeadbeef
  }
};

// Explicit assertions document the exact IPC contract shared with Rust.
describe('Tauri command and payload mapping', () => {
  it('round-trips FS assets and maps asset_type separately from React type', () => {
    const rust = toRustAsset(fsAsset);
    expect(rust.asset_type).toBe('texture');
    expect(rust.source).toEqual({ kind: 'fs', abs_path: 'C:/game/www/img/Title.rpgmvp' });
    expect(fromRustAsset(rust)).toEqual(fsAsset);
  });

  it('round-trips RGSSAD paths, offsets and unsigned data keys', () => {
    const asset = fromRustAsset(rustArchiveAsset);
    expect(asset.type).toBe('data');
    expect(asset.source).toEqual({
      kind: 'rgssad',
      archivePath: 'C:/game/Game.rgss3a',
      offset: 1024,
      size: 64,
      dataKey: 0xdeadbeef
    });
    expect(toRustAsset(asset)).toEqual(rustArchiveAsset);
  });

  it('maps partial header overrides to snake_case without inventing defaults', () => {
    expect(toRustHeaderConfig({ headerLen: 24, signature: 'abcd' })).toEqual({
      header_len: 24,
      signature: 'abcd'
    });
    expect(toRustHeaderConfig()).toBeNull();
  });

  it('wraps preview and export requests with camelCase outer fields', () => {
    const preview = toRustAssetRequest({
      asset: fsAsset,
      engine: 'mv',
      encryptionKey: '0011',
      headerConfig: { remain: 'ff' },
      maxBytes: 4096
    });
    expect(preview.encryptionKey).toBe('0011');
    expect(preview.forceIgnoreHeader).toBe(false);
    expect(preview.maxBytes).toBe(4096);
    expect(preview.headerConfig).toEqual({ remain: 'ff' });
    expect('engine' in preview).toBe(false);

    const exported = toRustExportRequest({
      assets: [fsAsset],
      targetDir: 'C:/exports',
      engine: 'mv',
      encryptionKey: null
    });
    expect(exported.targetDir).toBe('C:/exports');
    expect(exported.headerConfig).toBeNull();
    expect((exported.assets as RustAssetEntry[])[0].asset_type).toBe('texture');
  });

  it('keeps structured index warnings for localized presentation', () => {
    const index = fromRustIndex({
      engine: 'vx',
      root: 'C:/game/Game.rgss2a',
      assets: [rustArchiveAsset],
      encryption_key: null,
      warnings: [{ code: 'archive_v2_unverified', details: { version: '2' } }]
    });
    expect(index.encryptionKey).toBeNull();
    expect(index.warnings).toEqual([
      { code: 'archive_v2_unverified', details: { version: '2' } }
    ]);
    expect(index.assets[0].type).toBe('data');
  });

  it('uses the Rust descriptor instead of comparing encrypted size with plaintext bytes', () => {
    const payload = fromRustPayload(
      {
        mime: 'image/png',
        real_ext: 'png',
        meta: { 格式: 'PNG', flags: true },
        original_size: 2048,
        loaded_size: 4,
        truncated: false
      },
      new Uint8Array([1, 2, 3, 4])
    );
    expect(payload.truncated).toBe(false);
    expect(payload.originalSize).toBe(2048);
    expect(payload.loadedSize).toBe(4);
    expect(payload.realExt).toBe('png');
    expect(payload.meta).toEqual({ 格式: 'PNG', flags: 'true' });
    expect(payload.data).toEqual(new Uint8Array([1, 2, 3, 4]));
  });

  it('keeps chunked media in a Blob without retaining a contiguous byte copy', async () => {
    const descriptor = {
      mime: 'audio/wav',
      real_ext: 'wav',
      meta: {},
      original_size: 4,
      loaded_size: 4,
      truncated: false
    };
    const previewBlob = new Blob([new Uint8Array([1, 2]), new Uint8Array([3, 4])], {
      type: 'audio/wav'
    });
    const payload = fromRustPayload(descriptor, null, previewBlob);
    expect(payload.data.byteLength).toBe(0);
    expect(payload.previewBlob).toBe(previewBlob);
    expect(new Uint8Array(await previewBlob.arrayBuffer())).toEqual(new Uint8Array([1, 2, 3, 4]));
    expect(() => fromRustPayload(descriptor, new Uint8Array(4), previewBlob)).toThrowError(
      /cannot retain both/
    );
    expect(() => fromRustPayload(descriptor, null, new Blob([new Uint8Array(3)]))).toThrowError(
      /length mismatch/
    );
  });

  it('preserves genuine truncation and rejects mismatched chunk totals', () => {
    const descriptor = {
      mime: 'text/plain',
      real_ext: 'txt',
      meta: {},
      original_size: 100,
      loaded_size: 2,
      truncated: true
    };
    expect(fromRustPayload(descriptor, new Uint8Array([7, 8])).truncated).toBe(true);
    expect(() => fromRustPayload(descriptor, new Uint8Array([7]))).toThrowError(/length mismatch/);
  });

  it('retains structured key detection errors instead of coercing them to objects text', () => {
    const result = fromRustKeyDetectResult({
      key: null,
      source: null,
      error: { code: 'unsupported_file', message: 'audio has no fixed header' }
    });
    expect(result.error).toEqual({
      code: 'unsupported_file',
      message: 'audio has no fixed header'
    });
  });
});

describe('Tauri structured errors', () => {
  it('preserves code and details from Rust and normalizes JavaScript errors', () => {
    const rust = normalizeBackendError({
      code: 'invalid_header',
      message: 'bad signature',
      details: { signature: 'ff', length: 1, valid: true }
    });
    expect(rust.code).toBe('invalid_header');
    expect(rust.message).toBe('bad signature');
    expect(rust.details).toEqual({ signature: 'ff', length: '1', valid: 'true' });
    const js = normalizeBackendError(new Error('socket closed'));
    expect(js.code).toBe('backend_error');
    expect(js.message).toBe('socket closed');
  });
});

describe('Tauri per-job event queues', () => {
  it('retains early events and isolates two jobs even without waiting consumers', async () => {
    const queue = new JobEventQueue<{ job_id: string; sequence: number }>();
    queue.push({ job_id: 'a', sequence: 1 });
    queue.push({ job_id: 'b', sequence: 1 });
    queue.push({ job_id: 'a', sequence: 2 });
    expect((await queue.next('a')).sequence).toBe(1);
    expect((await queue.next('b')).sequence).toBe(1);
    expect((await queue.next('a')).sequence).toBe(2);
  });

  it('delivers out-of-order events to their own waiting consumers', async () => {
    const queue = new JobEventQueue<{ job_id: string; state: string }>();
    const a = queue.next('a');
    const b = queue.next('b');
    queue.push({ job_id: 'b', state: 'completed' });
    queue.push({ job_id: 'a', state: 'cancelled' });
    expect((await b).state).toBe('completed');
    expect((await a).state).toBe('cancelled');
  });

  it('rejects a discarded waiter with a structured cancellation', async () => {
    const queue = new JobEventQueue<{ job_id: string }>();
    const waiting = queue.next('gone');
    queue.discard('gone');
    let error: BackendError | null = null;
    try {
      await waiting;
    } catch (reason) {
      error = normalizeBackendError(reason);
    }
    expect(error?.code).toBe('cancelled');
  });
});
