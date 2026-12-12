import type {
  AssetEntry,
  AssetPayload,
  AssetSource,
  AssetType,
  GameEngine,
  IndexResult,
  KeyDetectResult,
  MvmzHeaderConfig
} from './types';
import type {
  ExportRequest,
  GetAssetDataRequest
} from './ipc-channels';
import type { BackendErrorInfo } from './types';

/** Rust Core 的 Serde DTO。字段保持 snake_case，不泄漏给现有 React 组件。 */
export type RustAssetSource =
  | { kind: 'fs'; abs_path: string }
  | { kind: 'rgssad'; archive_path: string; offset: number; size: number; data_key: number };

export interface RustAssetEntry {
  id: string;
  name: string;
  container: string;
  asset_type: AssetType;
  ext: string;
  size: number;
  encrypted: boolean;
  source: RustAssetSource;
}

export interface RustIndexResult {
  engine: GameEngine;
  root: string;
  assets: RustAssetEntry[];
  encryption_key: string | null;
  warnings: RustWarning[];
}

export interface RustWarning {
  code: string;
  details?: Record<string, string>;
}

export interface RustMvmzHeaderOverrides {
  header_len?: number;
  signature?: string;
  version?: string;
  remain?: string;
}

export interface RustAssetDescriptor {
  mime: string;
  real_ext: string;
  meta: Record<string, unknown>;
  original_size: number;
  loaded_size: number;
  truncated: boolean;
}

export interface RustKeyDetectResult {
  key: string | null;
  source: string | null;
  error: BackendErrorInfo | null;
}

export interface RustExportResult {
  ok: number;
  failed: Array<{ id: string; error: BackendErrorInfo }>;
  cancelled: boolean;
}

export interface RustIndexProgress {
  job_id: string;
  discovered: number;
}

export interface RustIndexSnapshot {
  job_id: string;
  status: 'running' | 'completed' | 'failed' | 'cancelled';
  result: RustIndexResult | null;
  error: BackendErrorInfo | null;
}

export type RustIndexEvent =
  | { event: 'progress'; data: RustIndexProgress }
  | { event: 'state'; data: RustIndexSnapshot };

export interface RustExportProgress {
  job_id: string;
  done: number;
  total: number;
}

export interface RustExportSnapshot extends RustExportProgress {
  status: 'queued' | 'running' | 'completed' | 'failed' | 'cancelled';
  cancel_requested: boolean;
  result: RustExportResult | null;
  error: BackendErrorInfo | null;
}

export type RustExportEvent =
  | { event: 'progress'; data: RustExportProgress }
  | { event: 'state'; data: RustExportSnapshot };

export interface RustAssetDataSnapshot {
  job_id: string;
  status: 'loading' | 'ready' | 'failed' | 'cancelled';
  descriptor: RustAssetDescriptor | null;
  error: BackendErrorInfo | null;
}

export type RustAssetDataEvent = { event: 'state'; data: RustAssetDataSnapshot };

export function toRustAssetSource(source: AssetSource): RustAssetSource {
  return source.kind === 'fs'
    ? { kind: 'fs', abs_path: source.absPath }
    : {
        kind: 'rgssad',
        archive_path: source.archivePath,
        offset: source.offset,
        size: source.size,
        data_key: source.dataKey
      };
}

export function toRustAsset(asset: AssetEntry): RustAssetEntry {
  return {
    id: asset.id,
    name: asset.name,
    container: asset.container,
    asset_type: asset.type,
    ext: asset.ext,
    size: asset.size,
    encrypted: asset.encrypted,
    source: toRustAssetSource(asset.source)
  };
}

export function fromRustAssetSource(source: RustAssetSource): AssetSource {
  return source.kind === 'fs'
    ? { kind: 'fs', absPath: source.abs_path }
    : {
        kind: 'rgssad',
        archivePath: source.archive_path,
        offset: source.offset,
        size: source.size,
        dataKey: source.data_key
      };
}

export function fromRustAsset(asset: RustAssetEntry): AssetEntry {
  return {
    id: asset.id,
    name: asset.name,
    container: asset.container,
    type: asset.asset_type,
    ext: asset.ext,
    size: asset.size,
    encrypted: asset.encrypted,
    source: fromRustAssetSource(asset.source)
  };
}

export function fromRustIndex(result: RustIndexResult): IndexResult {
  return {
    engine: result.engine,
    root: result.root,
    assets: result.assets.map(fromRustAsset),
    encryptionKey: result.encryption_key,
    // 保留结构化 warning，由 i18n 层翻译；字符串 warning 原样显示。
    warnings: result.warnings
  };
}

export function toRustHeaderConfig(
  config?: Partial<MvmzHeaderConfig>
): RustMvmzHeaderOverrides | null {
  if (!config) return null;
  const result: RustMvmzHeaderOverrides = {};
  if (config.headerLen !== undefined) result.header_len = config.headerLen;
  if (config.signature !== undefined) result.signature = config.signature;
  if (config.version !== undefined) result.version = config.version;
  if (config.remain !== undefined) result.remain = config.remain;
  return result;
}

export function toRustAssetRequest(request: GetAssetDataRequest): Record<string, unknown> {
  return {
    asset: toRustAsset(request.asset),
    encryptionKey: request.encryptionKey,
    headerConfig: toRustHeaderConfig(request.headerConfig),
    forceIgnoreHeader: false,
    maxBytes: request.maxBytes ?? null
  };
}

export function toRustExportRequest(request: ExportRequest): Record<string, unknown> {
  return {
    assets: request.assets.map(toRustAsset),
    targetDir: request.targetDir,
    encryptionKey: request.encryptionKey,
    headerConfig: toRustHeaderConfig(request.headerConfig),
    forceIgnoreHeader: false
  };
}

function metadataValue(value: unknown): string | number {
  return typeof value === 'string' || typeof value === 'number'
    ? value
    : typeof value === 'undefined'
      ? ''
      : typeof value === 'object'
        ? JSON.stringify(value)
        : String(value);
}

export function fromRustPayload(
  descriptor: RustAssetDescriptor,
  bytes: ArrayBuffer | ArrayBufferView | null,
  previewBlob?: Blob
): AssetPayload {
  if (!Number.isSafeInteger(descriptor.loaded_size) || descriptor.loaded_size < 0) {
    throw new BackendError('protocol_error', 'Rust returned an invalid asset data length');
  }
  const data = bytes === null
    ? new Uint8Array(0)
    : ArrayBuffer.isView(bytes)
      ? new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength)
      : new Uint8Array(bytes);
  const actualSize = previewBlob?.size ?? data.byteLength;
  if (actualSize !== descriptor.loaded_size) {
    throw new BackendError(
      'protocol_error',
      `Asset data length mismatch: expected ${descriptor.loaded_size}, received ${actualSize}`
    );
  }
  if (previewBlob && bytes !== null) {
    throw new BackendError('protocol_error', 'Media payload cannot retain both chunks and a contiguous copy');
  }
  const meta: Record<string, string | number> = {};
  for (const [key, value] of Object.entries(descriptor.meta)) {
    meta[key] = metadataValue(value);
  }
  return {
    data,
    previewBlob,
    mime: descriptor.mime,
    meta,
    originalSize: descriptor.original_size,
    loadedSize: descriptor.loaded_size,
    truncated: descriptor.truncated,
    realExt: descriptor.real_ext
  };
}

export function fromRustKeyDetectResult(result: RustKeyDetectResult): KeyDetectResult {
  return { key: result.key, source: result.source, error: result.error };
}

/** 保留 Rust 的 code/details，UI 可以翻译，诊断时也不会退化成 [object Object]。 */
export class BackendError extends Error implements BackendErrorInfo {
  readonly code: string;
  readonly details?: Record<string, string>;

  constructor(code: string, message: string, details?: Record<string, string>) {
    super(message);
    this.name = 'BackendError';
    this.code = code;
    this.details = details;
  }
}

function errorDetails(value: unknown): Record<string, string> | undefined {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return undefined;
  const details: Record<string, string> = {};
  for (const [key, item] of Object.entries(value)) {
    if (typeof item === 'string' || typeof item === 'number' || typeof item === 'boolean') {
      details[key] = String(item);
    }
  }
  return Object.keys(details).length > 0 ? details : undefined;
}

export function normalizeBackendError(reason: unknown): BackendError {
  if (reason instanceof BackendError) return reason;
  if (reason && typeof reason === 'object') {
    const value = reason as Record<string, unknown>;
    const code = typeof value.code === 'string' ? value.code : 'backend_error';
    const message =
      typeof value.message === 'string' && value.message
        ? value.message
        : reason instanceof Error
          ? reason.message
          : code;
    return new BackendError(code, message, errorDetails(value.details));
  }
  return new BackendError('backend_error', String(reason));
}

export function cancelledError(operation: string): BackendError {
  return new BackendError('cancelled', `${operation} was cancelled`);
}

/**
 * 每个任务独立排队。订阅先建立、命令后启动，因此 Running/Ready 等早期事件
 * 即使早于 invoke 返回，也不会被另一个任务消费或因尚无等待者而丢失。
 */
export class JobEventQueue<T extends { job_id: string }> {
  private readonly pending = new Map<string, T[]>();
  private readonly waiting = new Map<
    string,
    Array<{ resolve(event: T): void; reject(error: Error): void }>
  >();

  push(event: T): void {
    const jobId = event.job_id;
    const waiters = this.waiting.get(jobId);
    const waiter = waiters?.shift();
    if (waiter) {
      if (waiters!.length === 0) this.waiting.delete(jobId);
      waiter.resolve(event);
      return;
    }
    const events = this.pending.get(jobId) ?? [];
    events.push(event);
    this.pending.set(jobId, events);
  }

  next(jobId: string): Promise<T> {
    const events = this.pending.get(jobId);
    const event = events?.shift();
    if (event) {
      if (events!.length === 0) this.pending.delete(jobId);
      return Promise.resolve(event);
    }
    return new Promise<T>((resolve, reject) => {
      const waiters = this.waiting.get(jobId) ?? [];
      waiters.push({ resolve, reject });
      this.waiting.set(jobId, waiters);
    });
  }

  discard(jobId: string): void {
    this.pending.delete(jobId);
    const waiters = this.waiting.get(jobId) ?? [];
    this.waiting.delete(jobId);
    for (const waiter of waiters) waiter.reject(cancelledError('Event wait'));
  }
}
