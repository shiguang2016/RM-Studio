/**
 * UI 文案表（zh 为基准类型，en 必须同构；新增文案先加 zh 再加 en）。
 * 支持 {var} 插值，由 i18n/index.tsx 的 t() 替换。
 */

const zh = {
  toolbar: {
    openDirectory: '打开目录',
    openArchive: '打开归档',
    exportAll: '导出全部（筛选结果）',
    keySettings: '密钥设置',
    customHeaderSuffix: ' · 自定义头',
    engine: '引擎',
    key: '密钥',
    keyManual: '手动',
    keyAuto: '自动',
    keyMissing: '未获取（加密音频需手动输入）',
    language: '界面语言',
    about: '关于'
  },
  about: {
    title: '关于 RM Studio',
    version: '版本 V{version}（x64）',
    copyright: '版权所有 © 2026 RM Studio contributors',
    license: '许可证',
    credits: '致谢',
    ok: '确定',
    back: '返回',
    licenseTitle: 'MIT 许可证',
    creditsTitle: '参考项目与致谢',
    creditsIntro: '本项目在格式研究、算法交叉核对和界面设计过程中参考了以下项目：',
    creditMvMz: 'MV/MZ 解密与密钥检测行为参考 · MIT',
    creditRgssad: 'RGSSAD 归档结构与解密行为参考 · MIT',
    creditMkxp: 'RGSSAD 算法与格式行为交叉核对 · GPL-2.0',
    creditAssetStudio: '资源浏览界面布局与交互设计参考 · MIT',
    creditToolchain: '应用、界面与构建工具生态'
  },
  tabs: {
    assetList: '资产列表',
    assetClasses: '资产类别'
  },
  filter: {
    type: '类型',
    name: '名称过滤',
    placeholder: '按名称或容器模糊过滤…',
    all: '全部类型',
    texture: '图片',
    audio: '音频',
    video: '视频',
    data: '数据',
    font: '字体',
    archive: '归档',
    other: '其他'
  },
  list: {
    name: '名称',
    container: '容器',
    type: '类型',
    size: '大小',
    empty: '无资产（先打开目录/归档，或调整筛选）'
  },
  menu: {
    exportSelected: '导出选中（{n} 项）…',
    exportFiltered: '导出全部筛选结果（{n} 项）…',
    showInFolder: '在文件夹中显示',
    copyName: '复制名称'
  },
  preview: {
    preview: '预览',
    dump: '属性',
    checker: '棋盘格',
    loading: '加载中…',
    selectHint: '在左侧选择一项资产',
    truncated: '文件过大，仅预览已加载的前一部分；完整内容请导出后查看。',
    largeJson: 'JSON 较大，已跳过格式化和语法高亮以避免卡顿。'
  },
  keyPanel: {
    title: '密钥设置',
    dropHint: '拖入 System.json 或加密图片 .rpgmvp / .png_',
    dropSubHint: '音频无法反推密钥；也支持 rpg_core.js',
    chooseFile: '选择文件',
    detecting: '检测中…',
    detected: '✓ 检测到密钥（{source}）',
    useKey: '使用此密钥',
    autoDetect: '自动检测',
    notAcquired: '未获取',
    manualKey: '手动密钥',
    manualPlaceholder: '留空 = 跟随自动检测；输入 32 位十六进制',
    keyInvalidChars: '密钥只能包含十六进制字符 (0-9, a-f)',
    keyInvalidLen: '密钥长度应为 32 个字符（当前 {n}）',
    keyValid: '✓ 密钥格式正确，将覆盖自动检测值',
    customHeader: '自定义伪头参数（仅伪头不匹配时使用）',
    headerLen: 'Header 长度（字节）',
    signature: 'Signature',
    version: 'Version',
    remain: 'Remain',
    headerHint: '这些值在游戏目录的 js/rpg_core.js 里搜 Decrypter.SIGNATURE 可以找到。',
    resetHeader: '重置为默认值',
    cancel: '取消',
    save: '保存'
  },
  status: {
    exporting: '导出中 {done}/{total}',
    cancelExport: '取消导出',
    cancelling: '正在取消…',
    exportDone: '导出完成：{n} 项 → {dir}',
    exportPartial: '导出完成：成功 {ok} 项，失败 {fail} 项（{errors}）',
    exportCancelled: '导出已取消：已导出 {n} 项 → {dir}',
    exportCancelledPartial: '导出已取消：成功 {ok} 项，失败 {fail} 项（{errors}）',
    multiSelected: '已多选 {n} 项',
    keyAcquired: '密钥已获取（{source}）',
    keyAuto: '自动',
    keyManual: '手动',
    noKey: '无密钥',
    customHeader: '自定义伪头',
    total: '共 {n} 项',
    filtered: '筛选后 {n} 项',
    notLoaded: '未加载 · 通过「打开目录」或「打开归档」开始',
    loadingPath: '正在加载：{path}'
  },
  backend: {
    warning: {
      missing_key: '检测到加密资产，但未找到密钥；加密音频需要手动输入。',
      archive_v2_unverified: 'RGSSAD v2 目前按 v1 结构解析，尚未使用真实游戏样本验证。'
    },
    error: {
      cancelled: '操作已取消。',
      missing_key: '未找到可用密钥，请检查来源文件或在密钥设置中手动输入。',
      invalid_key: '密钥无效，请输入 32 位十六进制字符。',
      invalid_header: '伪头参数无效，请检查密钥设置。',
      header_mismatch: '解密失败：伪头不匹配，请在密钥设置中检查自定义 Header。',
      truncated_file: '文件已截断或不完整，无法读取。',
      archive_format_error: '归档格式无效或文件已损坏。',
      unsupported_file: '不支持从此文件检测密钥；音频无法反推密钥。',
      invalid_path: '文件或目录路径无效。',
      invalid_argument: '请求参数无效，请重试。',
      unsafe_export_path: '导出路径不安全，已阻止写入。',
      io_error: '文件读写失败：{message}',
      protocol_error: '后端返回的数据不完整，请重试。',
      internal_error: '后端发生内部错误：{message}',
      backend_error: '后端请求失败：{message}'
    }
  }
};

export type Messages = typeof zh;

const en: Messages = {
  toolbar: {
    openDirectory: 'Open Directory',
    openArchive: 'Open Archive',
    exportAll: 'Export All (Filtered)',
    keySettings: 'Key Settings',
    customHeaderSuffix: ' · Custom Header',
    engine: 'Engine',
    key: 'Key',
    keyManual: 'manual',
    keyAuto: 'auto',
    keyMissing: 'not found (encrypted audio needs a manual key)',
    language: 'Language',
    about: 'About'
  },
  about: {
    title: 'About RM Studio',
    version: 'Version V{version} (x64)',
    copyright: 'Copyright © 2026 RM Studio contributors',
    license: 'License',
    credits: 'Credits',
    ok: 'OK',
    back: 'Back',
    licenseTitle: 'MIT License',
    creditsTitle: 'References and Credits',
    creditsIntro: 'The following projects informed format research, algorithm cross-checking, and interface design:',
    creditMvMz: 'MV/MZ decryption and key-detection behavior reference · MIT',
    creditRgssad: 'RGSSAD archive structure and decryption behavior reference · MIT',
    creditMkxp: 'RGSSAD algorithm and format behavior cross-check · GPL-2.0',
    creditAssetStudio: 'Asset-browser layout and interaction design reference · MIT',
    creditToolchain: 'Application, interface, and build-tool ecosystem'
  },
  tabs: {
    assetList: 'Asset List',
    assetClasses: 'Asset Classes'
  },
  filter: {
    type: 'Type',
    name: 'Filter Name',
    placeholder: 'Filter by name or container…',
    all: 'All Types',
    texture: 'Texture',
    audio: 'Audio',
    video: 'Video',
    data: 'Data',
    font: 'Font',
    archive: 'Archive',
    other: 'Other'
  },
  list: {
    name: 'Name',
    container: 'Container',
    type: 'Type',
    size: 'Size',
    empty: 'No assets (open a directory/archive or adjust the filter)'
  },
  menu: {
    exportSelected: 'Export Selected ({n})…',
    exportFiltered: 'Export All Filtered ({n})…',
    showInFolder: 'Show in Folder',
    copyName: 'Copy Name'
  },
  preview: {
    preview: 'Preview',
    dump: 'Dump',
    checker: 'Checker',
    loading: 'Loading…',
    selectHint: 'Select an asset on the left',
    truncated: 'This large file is only partially previewed. Export it to view the full content.',
    largeJson: 'Formatting and syntax highlighting are skipped for this large JSON file.'
  },
  keyPanel: {
    title: 'Key Settings',
    dropHint: 'Drop System.json or an encrypted image (.rpgmvp / .png_)',
    dropSubHint: 'Audio cannot reveal the key; rpg_core.js also works',
    chooseFile: 'Choose File',
    detecting: 'Detecting…',
    detected: '✓ Key detected ({source})',
    useKey: 'Use This Key',
    autoDetect: 'Auto-detected',
    notAcquired: 'not found',
    manualKey: 'Manual Key',
    manualPlaceholder: 'Empty = follow auto-detection; enter 32 hex chars',
    keyInvalidChars: 'Key must be hexadecimal characters only (0-9, a-f)',
    keyInvalidLen: 'Key must be 32 characters (currently {n})',
    keyValid: '✓ Valid key, will override the auto-detected one',
    customHeader: 'Custom fake-header parameters (only when header mismatch)',
    headerLen: 'Header length (bytes)',
    signature: 'Signature',
    version: 'Version',
    remain: 'Remain',
    headerHint: 'Find these values in js/rpg_core.js by searching for Decrypter.SIGNATURE.',
    resetHeader: 'Reset to defaults',
    cancel: 'Cancel',
    save: 'Save'
  },
  status: {
    exporting: 'Exporting {done}/{total}',
    cancelExport: 'Cancel Export',
    cancelling: 'Cancelling…',
    exportDone: 'Export finished: {n} items → {dir}',
    exportPartial: 'Export finished: {ok} ok, {fail} failed ({errors})',
    exportCancelled: 'Export cancelled: {n} items exported → {dir}',
    exportCancelledPartial: 'Export cancelled: {ok} ok, {fail} failed ({errors})',
    multiSelected: '{n} selected',
    keyAcquired: 'Key acquired ({source})',
    keyAuto: 'auto',
    keyManual: 'manual',
    noKey: 'no key',
    customHeader: 'custom header',
    total: '{n} items',
    filtered: '{n} filtered',
    notLoaded: 'Not loaded · use "Open Directory" or "Open Archive" to begin',
    loadingPath: 'Loading: {path}'
  },
  backend: {
    warning: {
      missing_key: 'Encrypted assets were found, but no key is available; encrypted audio needs a manual key.',
      archive_v2_unverified: 'RGSSAD v2 is parsed using the v1 structure and has not been verified with a real game archive.'
    },
    error: {
      cancelled: 'Operation cancelled.',
      missing_key: 'No usable key was found. Check the source file or enter a key in Key Settings.',
      invalid_key: 'Invalid key. Enter exactly 32 hexadecimal characters.',
      invalid_header: 'Invalid fake-header parameters. Check Key Settings.',
      header_mismatch: 'Decryption failed: the fake header does not match. Check the custom Header in Key Settings.',
      truncated_file: 'The file is truncated or incomplete and cannot be read.',
      archive_format_error: 'The archive format is invalid or the file is damaged.',
      unsupported_file: 'This file cannot be used to detect a key; audio cannot reveal a key.',
      invalid_path: 'The file or directory path is invalid.',
      invalid_argument: 'The request parameters are invalid. Please try again.',
      unsafe_export_path: 'The export path is unsafe; writing was blocked.',
      io_error: 'File I/O failed: {message}',
      protocol_error: 'The backend returned incomplete data. Please try again.',
      internal_error: 'The backend encountered an internal error: {message}',
      backend_error: 'Backend request failed: {message}'
    }
  }
};

export const messages: Record<'zh' | 'en', Messages> = { zh, en };
