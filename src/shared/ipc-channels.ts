import type { AssetEntry, AssetPayload, GameEngine, IndexResult, KeyDetectResult, MvmzHeaderConfig } from './types';

/**
 * 桌面前后端共享契约。
 */

export interface OpenDialogResult {
  canceled: boolean;
  path?: string;
}

export interface IndexRequest {
  path: string;
}

export interface GetAssetDataRequest {
  asset: AssetEntry;
  engine: GameEngine;
  /** 当前会话密钥（IndexResult.encryptionKey），允许用户手动覆盖 */
  encryptionKey: string | null;
  /** 自定义伪头参数（应对改过头部的游戏），缺省用默认值 */
  headerConfig?: Partial<MvmzHeaderConfig>;
  /** 预览时最多读取的字节数；导出不得设置，避免截断导出文件 */
  maxBytes?: number;
}

export interface ExportRequest {
  assets: AssetEntry[];
  targetDir: string;
  engine: GameEngine;
  encryptionKey: string | null;
  headerConfig?: Partial<MvmzHeaderConfig>;
}

export interface ExportResult {
  ok: number;
  failed: Array<{ id: string; error: import('./types').BackendErrorInfo | string }>;
  /** 用户主动取消时保留已成功的文件，不显示为全部导出成功 */
  cancelled?: boolean;
}

export interface ExportProgressEvent {
  done: number;
  total: number;
}

/** 从单个文件检测密钥的请求 */
export interface KeyDetectRequest {
  /** 原始文件名（用于按扩展名分派检测路径） */
  name: string;
  /** 文件内容 */
  data: Uint8Array;
}

/** 渲染进程使用的统一桌面 API 形状 */
export interface RmApi {
  openDirectoryDialog(options?: { title?: string }): Promise<OpenDialogResult>;
  openFileDialog(): Promise<OpenDialogResult>;
  indexPath(req: IndexRequest): Promise<IndexResult>;
  getAssetData(req: GetAssetDataRequest): Promise<AssetPayload>;
  exportAssets(req: ExportRequest): Promise<ExportResult>;
  showInFolder(absPath: string): Promise<void>;
  /** 从单个文件（System.json / 加密图片 / rpg_core.js）检测 MV/MZ 密钥 */
  detectKeyFromFile(req: KeyDetectRequest): Promise<KeyDetectResult>;
  /** 订阅导出进度，返回退订函数 */
  onExportProgress(cb: (e: ExportProgressEvent) => void): () => void;
  /** 以下为可选的原生能力，调用方按运行环境进行功能检测 */
  cancelIndex?(): Promise<void>;
  cancelAssetData?(): Promise<void>;
  cancelExport?(): Promise<void>;
  chooseKeyFile?(): Promise<OpenDialogResult>;
  detectKeyFromPath?(path: string): Promise<KeyDetectResult>;
  /** Tauri 原生拖放返回文件路径，不需要前端任意 FS 权限 */
  onNativeFileDrop?(cb: (path: string | null, dragging: boolean) => void): () => void;
}
