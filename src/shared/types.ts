/**
 * 全局共享类型 —— 主进程（core）与渲染进程（renderer）共用的唯一数据源定义。
 * 任何跨进程传递的数据结构都必须在这里定义，禁止各自另起炉灶。
 */

/** 引擎识别结果 */
export type GameEngine = 'mv' | 'mz' | 'xp' | 'vx' | 'vxace' | 'unknown';

/** MV/MZ 伪头参数（约 1% 的游戏在 rpg_core.js 里改过，需支持自定义） */
export interface MvmzHeaderConfig {
  headerLen: number;   // 字节数，默认 16
  signature: string;   // 十六进制字符串
  version: string;     // 十六进制字符串
  remain: string;      // 十六进制字符串
}

export const DEFAULT_MVMZ_HEADER: MvmzHeaderConfig = {
  headerLen: 16,
  signature: '5250474d56000000',
  version: '000301',
  remain: '0000000000'
};

/** 资产大类（对应 AssetStudio 左侧的类别筛选） */
export type AssetType = 'texture' | 'audio' | 'video' | 'data' | 'font' | 'archive' | 'other';

/** 与类型、名称筛选叠加使用的加密状态筛选。 */
export type EncryptionFilter = 'all' | 'encrypted' | 'plain';

/** 资产来源：磁盘文件 或 rgssad 归档内条目 */
export type AssetSource =
  | { kind: 'fs'; absPath: string }
  | { kind: 'rgssad'; archivePath: string; offset: number; size: number; dataKey: number };

/**
 * 一条资产记录（对应 Asset List 里的一行）。
 * id 必须稳定：同一资产重复索引时 id 不变（用 source 描述 + 容器内路径生成）。
 */
export interface AssetEntry {
  id: string;
  /** 显示名（含原始扩展名，如 title.png_ / Actor1.rvdata2） */
  name: string;
  /** 容器：目录场景为相对路径（如 www/img/titles1），归档场景为归档文件名（如 Game.rgss3a） */
  container: string;
  type: AssetType;
  /** 小写扩展名，不带点（如 png_ / rpgmvp / ogg / rvdata2） */
  ext: string;
  /** 原始（未解密）字节数 */
  size: number;
  /** 是否引擎加密（.rpgm* / 下划线后缀 / rgssad 内条目恒为 true） */
  encrypted: boolean;
  source: AssetSource;
}

/** 一次索引的结果 */
export interface BackendErrorInfo {
  code: string;
  message: string;
  details?: Record<string, string>;
}

export type IndexWarning = string | { code: string; details?: Record<string, string> };

export interface IndexResult {
  engine: GameEngine;
  /** 游戏根目录绝对路径，或归档文件绝对路径 */
  root: string;
  assets: AssetEntry[];
  /** 自动检测到的 MV/MZ 加密密钥（32 位十六进制），未加密或检测失败为 null */
  encryptionKey: string | null;
  /** 字符串 warning 原样兼容；Rust 保留 code/details，交由 UI 本地化 */
  warnings: IndexWarning[];
}

/** 预览/导出用的资产载荷：解密后的原始字节 + 元信息（Dump 面板显示） */
export interface AssetPayload {
  /** 解密后的原始字节。Tauri 媒体预览使用 previewBlob 时为空，避免再保留一份连续副本。 */
  data: Uint8Array;
  /** 仅存在于渲染进程内的分块媒体 Blob；不经过 IPC 序列化。 */
  previewBlob?: Blob;
  /** 解密后内容的 MIME（image/png, audio/ogg ...），未知为空串 */
  mime: string;
  /** Dump 面板键值对：格式、尺寸、采样率等 */
  meta: Record<string, string | number>;
  /** Rust descriptor 提供的解密后大小与真实截断状态 */
  originalSize?: number;
  loadedSize?: number;
  truncated?: boolean;
  realExt?: string;
}

/** 扩展名 → 资产类型 映射（核心表，新增格式先改这里） */
export const EXT_TYPE_MAP: Record<string, AssetType> = {
  // 图片
  png: 'texture', rpgmvp: 'texture', 'png_': 'texture',
  jpg: 'texture', jpeg: 'texture', webp: 'texture', gif: 'texture', bmp: 'texture',
  // 音频
  ogg: 'audio', rpgmvo: 'audio', 'ogg_': 'audio',
  m4a: 'audio', rpgmvm: 'audio', 'm4a_': 'audio',
  wav: 'audio', mp3: 'audio', mid: 'audio', midi: 'audio',
  // 视频
  webm: 'video', mp4: 'video', ogv: 'video',
  // 数据
  json: 'data', rxdata: 'data', rvdata: 'data', rvdata2: 'data',
  txt: 'data', ini: 'data', csv: 'data', rpgsave: 'data',
  // 字体
  ttf: 'font', otf: 'font', woff: 'font', woff2: 'font',
  // 归档
  rgssad: 'archive', rgss2a: 'archive', rgss3a: 'archive'
};

/** 引擎加密扩展名 → 解密后的真实扩展名 */
export const ENCRYPTED_EXT_MAP: Record<string, string> = {
  rpgmvp: 'png', 'png_': 'png',
  rpgmvm: 'm4a', 'm4a_': 'm4a',
  rpgmvo: 'ogg', 'ogg_': 'ogg'
};

/** 单文件密钥检测的结果（拖入/选择一个文件直接反推密钥，对齐原 Petschko 工具的「检测」） */
export interface KeyDetectResult {
  /** 检测到的密钥（32 位十六进制），失败为 null */
  key: string | null;
  /** 命中的检测路径描述，未命中为 null */
  source: string | null;
  /** 字符串错误原样兼容；Rust 保留结构化错误供 UI 本地化 */
  error: string | BackendErrorInfo | null;
}
