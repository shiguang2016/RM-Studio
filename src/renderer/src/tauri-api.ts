import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open } from '@tauri-apps/plugin-dialog';
import { revealItemInDir } from '@tauri-apps/plugin-opener';
import type {
  ExportProgressEvent,
  ExportRequest,
  ExportResult,
  GetAssetDataRequest,
  IndexRequest,
  KeyDetectRequest,
  OpenDialogResult,
  RmApi
} from '../../shared/ipc-channels';
import type { AssetPayload, IndexResult, KeyDetectResult } from '../../shared/types';
import {
  BackendError,
  JobEventQueue,
  cancelledError,
  fromRustIndex,
  fromRustKeyDetectResult,
  fromRustPayload,
  normalizeBackendError,
  toRustAssetRequest,
  toRustExportRequest,
  type RustAssetDataEvent,
  type RustAssetDescriptor,
  type RustExportEvent,
  type RustIndexEvent,
  type RustKeyDetectResult
} from '../../shared/tauri-contract';

const INDEX_EVENT = 'index://event';
const EXPORT_EVENT = 'export://event';
const ASSET_DATA_EVENT = 'asset-data://event';
const DATA_CHUNK_BYTES = 1024 * 1024;

export function createTauriApi(): RmApi {
  const indexEvents = new JobEventQueue<RustIndexEvent['data']>();
  const exportEvents = new JobEventQueue<RustExportEvent['data']>();
  const assetDataEvents = new JobEventQueue<RustAssetDataEvent['data']>();
  const exportListeners = new Set<(event: ExportProgressEvent) => void>();
  let eventsReady: Promise<void> | undefined;
  let indexGeneration = 0;
  let assetDataGeneration = 0;
  let activeIndexJob: string | null = null;
  let activeAssetDataJob: string | null = null;
  let activeExportJob: string | null = null;
  let exportCancelRequested = false;

  async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    try {
      return await invoke<T>(command, args);
    } catch (reason) {
      throw normalizeBackendError(reason);
    }
  }

  function ensureEventListeners(): Promise<void> {
    if (eventsReady) return eventsReady;
    const unlisteners: UnlistenFn[] = [];
    const registrations = [
      listen<RustIndexEvent>(INDEX_EVENT, ({ payload }) => indexEvents.push(payload.data)).then(
        (unlisten) => unlisteners.push(unlisten)
      ),
      listen<RustExportEvent>(EXPORT_EVENT, ({ payload }) => exportEvents.push(payload.data)).then(
        (unlisten) => unlisteners.push(unlisten)
      ),
      listen<RustAssetDataEvent>(ASSET_DATA_EVENT, ({ payload }) =>
        assetDataEvents.push(payload.data)
      ).then((unlisten) => unlisteners.push(unlisten))
    ];
    eventsReady = Promise.all(registrations)
      .then(() => undefined)
      .catch(async (reason) => {
        // Promise.all 可能提前失败；等其余注册结束后统一清理，再允许重试。
        await Promise.allSettled(registrations);
        for (const unlisten of unlisteners) unlisten();
        eventsReady = undefined;
        throw normalizeBackendError(reason);
      });
    return eventsReady;
  }

  async function cancelJob(command: string, jobId: string): Promise<void> {
    await call<boolean>(command, { jobId });
  }

  function dialogResult(path: string | string[] | null): OpenDialogResult {
    const selected = Array.isArray(path) ? path[0] : path;
    return selected ? { canceled: false, path: selected } : { canceled: true };
  }

  async function chooseDirectory(title?: string): Promise<OpenDialogResult> {
    try {
      return dialogResult(await open({ directory: true, multiple: false, title }));
    } catch (reason) {
      throw normalizeBackendError(reason);
    }
  }

  async function chooseKeyFile(): Promise<OpenDialogResult> {
    try {
      return dialogResult(
        await open({
          title: '选择密钥来源文件',
          multiple: false,
          filters: [
            { name: 'RPG Maker 密钥来源', extensions: ['json', 'rpgmvp', 'png_', 'js'] },
            { name: '所有文件', extensions: ['*'] }
          ]
        })
      );
    } catch (reason) {
      throw normalizeBackendError(reason);
    }
  }

  async function indexPath(request: IndexRequest): Promise<IndexResult> {
    const generation = ++indexGeneration;
    const previous = activeIndexJob;
    activeIndexJob = null;
    if (previous) await cancelJob('cancel_index', previous);
    await ensureEventListeners();
    if (generation !== indexGeneration) throw cancelledError('Indexing');
    const jobId = await call<string>('index_game', { request: { path: request.path } });
    if (generation !== indexGeneration) {
      await cancelJob('cancel_index', jobId);
      throw cancelledError('Indexing');
    }
    activeIndexJob = jobId;
    try {
      for (;;) {
        const event = await indexEvents.next(jobId);
        if (!('status' in event)) continue;
        if (event.status === 'completed') {
          if (!event.result) throw new BackendError('protocol_error', 'Index result is missing');
          return fromRustIndex(event.result);
        }
        if (event.status === 'failed') {
          throw normalizeBackendError(event.error ?? 'Indexing failed');
        }
        if (event.status === 'cancelled') throw cancelledError('Indexing');
      }
    } finally {
      indexEvents.discard(jobId);
      if (activeIndexJob === jobId) activeIndexJob = null;
    }
  }

  async function cancelIndex(): Promise<void> {
    ++indexGeneration;
    const jobId = activeIndexJob;
    activeIndexJob = null;
    if (jobId) await cancelJob('cancel_index', jobId);
  }

  function notifyExportProgress(jobId: string, done: number, total: number): void {
    if (activeExportJob !== jobId) return;
    for (const listener of exportListeners) listener({ done, total });
  }

  async function exportAssets(request: ExportRequest): Promise<ExportResult> {
    exportCancelRequested = false;
    await ensureEventListeners();
    const jobId = await call<string>('export_assets', { request: toRustExportRequest(request) });
    activeExportJob = jobId;
    if (exportCancelRequested) await cancelJob('cancel_export', jobId);
    try {
      for (;;) {
        const event = await exportEvents.next(jobId);
        notifyExportProgress(jobId, event.done, event.total);
        if (!('status' in event)) continue;
        if (event.status === 'failed') {
          throw normalizeBackendError(event.error ?? 'Export failed');
        }
        if (event.status === 'completed' || event.status === 'cancelled') {
          if (!event.result) throw new BackendError('protocol_error', 'Export result is missing');
          return {
            ok: event.result.ok,
            failed: event.result.failed,
            cancelled: event.status === 'cancelled' || event.result.cancelled
          };
        }
      }
    } finally {
      exportEvents.discard(jobId);
      exportCancelRequested = false;
      if (activeExportJob === jobId) activeExportJob = null;
    }
  }

  async function cancelExport(): Promise<void> {
    if (activeExportJob) await cancelJob('cancel_export', activeExportJob);
    else exportCancelRequested = true;
  }

  async function getAssetData(request: GetAssetDataRequest): Promise<AssetPayload> {
    await cancelAssetData();
    const generation = assetDataGeneration;
    await ensureEventListeners();
    if (generation !== assetDataGeneration) throw cancelledError('Asset data loading');
    const jobId = await call<string>('start_asset_data', {
      request: toRustAssetRequest(request)
    });
    if (generation !== assetDataGeneration) {
      await cancelJob('cancel_asset_data', jobId);
      throw cancelledError('Asset data loading');
    }
    activeAssetDataJob = jobId;
    let sessionReleased = false;
    try {
      let descriptor: RustAssetDescriptor | null = null;
      while (!descriptor) {
        const event = await assetDataEvents.next(jobId);
        if (generation !== assetDataGeneration) throw cancelledError('Asset data loading');
        if (event.status === 'ready') {
          if (!event.descriptor) {
            throw new BackendError('protocol_error', 'Asset data descriptor is missing');
          }
          descriptor = event.descriptor;
        } else if (event.status === 'failed') {
          throw normalizeBackendError(event.error ?? 'Asset data loading failed');
        } else if (event.status === 'cancelled') {
          throw cancelledError('Asset data loading');
        }
      }

      const loadedSize = descriptor.loaded_size;
      if (!Number.isSafeInteger(loadedSize) || loadedSize < 0) {
        throw new BackendError('protocol_error', 'Rust returned an invalid asset data length');
      }
      const chunks: Uint8Array[] = [];
      let offset = 0;
      // 空文件也必须读取一次，后端据此释放 Ready 会话。
      do {
        if (generation !== assetDataGeneration) throw cancelledError('Asset data loading');
        const length = Math.max(1, Math.min(DATA_CHUNK_BYTES, loadedSize - offset));
        const buffer = await call<ArrayBuffer>('read_asset_data', {
          request: { jobId, offset, length }
        });
        const chunk = new Uint8Array(buffer);
        if (chunk.byteLength > length || offset + chunk.byteLength > loadedSize) {
          throw new BackendError('protocol_error', 'Rust returned an invalid asset data chunk');
        }
        chunks.push(chunk);
        offset += chunk.byteLength;
        if (chunk.byteLength === 0 && offset < loadedSize) {
          throw new BackendError('protocol_error', 'Asset data ended before its declared size');
        }
      } while (offset < loadedSize);
      sessionReleased = true;
      if (/^(image|audio|video|font)\//.test(descriptor.mime)) {
        // 媒体直接使用分块 Blob，避免再分配 loadedSize 的连续 Uint8Array。
        // 这不是网络/文件流式播放，但前端不会再同时保留分块和连续副本。
        const previewBlob = new Blob(chunks as BlobPart[], { type: descriptor.mime });
        return fromRustPayload(descriptor, null, previewBlob);
      }
      const data = new Uint8Array(loadedSize);
      let cursor = 0;
      for (const chunk of chunks) {
        data.set(chunk, cursor);
        cursor += chunk.byteLength;
      }
      return fromRustPayload(descriptor, data);
    } finally {
      assetDataEvents.discard(jobId);
      if (activeAssetDataJob === jobId) activeAssetDataJob = null;
      if (!sessionReleased) {
        try {
          await cancelJob('cancel_asset_data', jobId);
        } catch {
          // 会话可能已被读取失败或取消释放；保留最初的业务错误。
        }
      }
    }
  }

  async function cancelAssetData(): Promise<void> {
    ++assetDataGeneration;
    const jobId = activeAssetDataJob;
    activeAssetDataJob = null;
    if (jobId) await cancelJob('cancel_asset_data', jobId);
  }

  async function detectKeyFromPath(path: string): Promise<KeyDetectResult> {
    return fromRustKeyDetectResult(
      await call<RustKeyDetectResult>('detect_key_from_file', { path })
    );
  }

  return {
    openDirectoryDialog: (options) => chooseDirectory(options?.title),
    openFileDialog: async () => {
      try {
        return dialogResult(
          await open({
            title: '选择 RGSSAD 归档文件',
            multiple: false,
            filters: [
              { name: 'RGSS 加密归档', extensions: ['rgssad', 'rgss2a', 'rgss3a'] },
              { name: '所有文件', extensions: ['*'] }
            ]
          })
        );
      } catch (reason) {
        throw normalizeBackendError(reason);
      }
    },
    indexPath,
    cancelIndex,
    getAssetData,
    cancelAssetData,
    exportAssets,
    cancelExport,
    showInFolder: async (path) => {
      try {
        await revealItemInDir(path);
      } catch (reason) {
        throw normalizeBackendError(reason);
      }
    },
    chooseKeyFile,
    detectKeyFromPath,
    detectKeyFromFile: async (_request: KeyDetectRequest) => {
      throw new BackendError(
        'unsupported_operation',
        'Tauri key detection requires a native file path; use chooseKeyFile or native drag and drop'
      );
    },
    onExportProgress: (listener) => {
      exportListeners.add(listener);
      return () => exportListeners.delete(listener);
    },
    onNativeFileDrop: (listener) => {
      let active = true;
      let unlisten: UnlistenFn | undefined;
      void getCurrentWebview()
        .onDragDropEvent(({ payload }) => {
          if (!active) return;
          if (payload.type === 'enter') listener(null, true);
          if (payload.type === 'drop') listener(payload.paths[0] ?? null, false);
          if (payload.type === 'leave') listener(null, false);
        })
        .then((dispose) => {
          if (active) unlisten = dispose;
          else dispose();
        })
        .catch((reason) => console.warn('Native drag and drop unavailable', reason));
      return () => {
        active = false;
        unlisten?.();
      };
    }
  };
}
