import { useEffect, useMemo, useRef, useState } from 'react';
import type { AssetEntry, AssetPayload, GameEngine, MvmzHeaderConfig } from '../../../shared/types';
import { assertRm } from '../api';
import { formatError } from '../backend-message';
import { useI18n } from '../i18n';

interface Props {
  asset: AssetEntry | null;
  engine: GameEngine;
  encryptionKey: string | null;
  headerConfig?: Partial<MvmzHeaderConfig>;
}

type Tab = 'preview' | 'dump';

/** 数据文件只限制预览，导出仍走完整文件；文本在行级虚拟化后可流畅滚动 */
const MAX_DATA_PREVIEW_BYTES = 16 * 1024 * 1024;
const MAX_HEX_PREVIEW_BYTES = 512 * 16;
const JSON_FORMAT_LIMIT = 1024 * 1024;
const TEXT_ROW_HEIGHT = 20;
const TEXT_ROW_CHUNK = 2048;
const TEXT_OVERSCAN = 12;

/**
 * 右侧预览面板（对应 AssetStudio 的 Preview / Dump 双标签）。
 * 按 MIME 路由到不同查看器；未知二进制走 Hex 视图。
 */
export default function PreviewPanel({ asset, engine, encryptionKey, headerConfig }: Props) {
  const { t } = useI18n();
  const [tab, setTab] = useState<Tab>('preview');
  const [payload, setPayload] = useState<AssetPayload | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setPayload(null);
    setError(null);
    if (!asset) return;
    let cancelled = false;
    const api = assertRm();
    api
      .getAssetData({
        asset,
        engine,
        encryptionKey,
        headerConfig,
        maxBytes:
          asset.type === 'data'
            ? MAX_DATA_PREVIEW_BYTES
            : asset.type === 'other' || asset.type === 'archive'
              ? MAX_HEX_PREVIEW_BYTES
              : undefined
      })
      .then((p) => !cancelled && setPayload(p))
      .catch((e) => !cancelled && setError(formatError(e, t)));
    return () => {
      cancelled = true;
      void api.cancelAssetData?.().catch(() => undefined);
    };
  }, [asset, engine, encryptionKey, headerConfig, t]);

  // 只有图片/音频/视频/字体需要 Blob URL；文本创建 Blob 会额外复制整份数据。
  // URL 创建是有副作用的操作，必须放在 effect 中；StrictMode 会重复执行 useMemo，
  // 若在 memo 工厂里创建 URL，第一次生成的 URL 没有对应清理，会造成真实泄漏。
  const mediaBlob = useMemo(() => {
    if (!payload || !/^(image|audio|video|font)\//.test(payload.mime)) return null;
    // Tauri 分块数据会话直接构造 Blob；其他载荷从连续字节创建。
    if (payload.previewBlob) return payload.previewBlob;
    return new Blob([payload.data as BlobPart], { type: payload.mime });
  }, [payload]);
  const [blobUrl, setBlobUrl] = useState<string | null>(null);

  useEffect(() => {
    if (!mediaBlob) {
      setBlobUrl(null);
      return;
    }
    const url = URL.createObjectURL(mediaBlob);
    setBlobUrl(url);
    return () => URL.revokeObjectURL(url);
  }, [mediaBlob]);

  return (
    <div className="preview-panel">
      <div className="preview-tabs">
        <button className={tab === 'preview' ? 'tab active' : 'tab'} onClick={() => setTab('preview')}>
          {t('preview.preview')}
        </button>
        <button className={tab === 'dump' ? 'tab active' : 'tab'} onClick={() => setTab('dump')}>
          {t('preview.dump')}
        </button>
      </div>
      <div className="preview-body">
        {!asset && <div className="empty-hint">{t('preview.selectHint')}</div>}
        {asset && error && <div className="error-hint">⚠ {error}</div>}
        {asset && !error && !payload && <div className="empty-hint">{t('preview.loading')}</div>}
        {asset && payload && tab === 'dump' && <DumpView payload={payload} asset={asset} />}
        {asset && payload && tab === 'preview' && (
          <PreviewView
            payload={payload}
            asset={asset}
            blobUrl={blobUrl}
            truncated={payload.truncated ?? false}
          />
        )}
      </div>
    </div>
  );
}

export function PreviewView({
  payload,
  asset,
  blobUrl,
  truncated
}: {
  payload: AssetPayload;
  asset: AssetEntry;
  blobUrl: string | null;
  truncated: boolean;
}) {
  const mime = payload.mime;
  if (mime.startsWith('image/') && blobUrl) {
    return <ImageViewer blobUrl={blobUrl} name={asset.name} />;
  }
  if (mime.startsWith('audio/') && blobUrl) {
    return (
      <div className="viewer-media">
        <audio controls src={blobUrl} />
      </div>
    );
  }
  if (mime.startsWith('video/') && blobUrl) {
    return (
      <div className="viewer-media">
        <video controls src={blobUrl} />
      </div>
    );
  }
  if (mime === 'application/json' || mime.startsWith('text/')) {
    return (
      <TextViewer
        data={payload.data}
        isJson={mime === 'application/json'}
        truncated={truncated}
      />
    );
  }
  if (mime.startsWith('font/') && blobUrl) {
    return (
      <div className="viewer-media">
        <style>{`@font-face { font-family: 'preview-font'; src: url('${blobUrl}'); }`}</style>
        <div style={{ fontFamily: 'preview-font', fontSize: 32 }}>
          The quick brown fox jumps over the lazy dog 0123456789
          <br />
          敏捷的棕色狐狸跳过懒狗 永
        </div>
      </div>
    );
  }
  // 未知/二进制（.rvdata2 等 Ruby Marshal、.rpgsave 等）→ Hex 视图
  return <HexView data={payload.data} truncated={truncated} originalSize={payload.originalSize} />;
}

// ---------------------------------------------------------------- 图片（含通道切换）

type Channel = 'rgba' | 'r' | 'g' | 'b' | 'a';

const CHANNELS: Array<{ value: Channel; label: string }> = [
  { value: 'rgba', label: 'RGBA' },
  { value: 'r', label: 'R' },
  { value: 'g', label: 'G' },
  { value: 'b', label: 'B' },
  { value: 'a', label: 'A' }
];

/** 图片查看器：canvas 分离 R/G/B/A 通道（对齐 AssetStudio），棋盘格底纹看透明 */
function ImageViewer({ blobUrl, name }: { blobUrl: string; name: string }) {
  const { t } = useI18n();
  const [channel, setChannel] = useState<Channel>('rgba');
  const [checker, setChecker] = useState(true);
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const img = new Image();
    img.onload = () => {
      const canvas = canvasRef.current;
      if (!canvas) return;
      canvas.width = img.naturalWidth;
      canvas.height = img.naturalHeight;
      setSize({ w: img.naturalWidth, h: img.naturalHeight });
      const ctx = canvas.getContext('2d')!;
      ctx.drawImage(img, 0, 0);

      if (channel !== 'rgba') {
        const imageData = ctx.getImageData(0, 0, canvas.width, canvas.height);
        const d = imageData.data;
        const offset = channel === 'r' ? 0 : channel === 'g' ? 1 : channel === 'b' ? 2 : 3;
        for (let i = 0; i < d.length; i += 4) {
          const v = d[i + offset];
          d[i] = v;
          d[i + 1] = v;
          d[i + 2] = v;
          d[i + 3] = 255; // 单通道以灰度显示，强制不透明
        }
        ctx.putImageData(imageData, 0, 0);
      }
    };
    img.src = blobUrl;
  }, [blobUrl, channel]);

  return (
    <div className="viewer-image-wrap">
      <div className="channel-bar">
        {CHANNELS.map((c) => (
          <button
            key={c.value}
            className={channel === c.value ? 'channel-btn active' : 'channel-btn'}
            onClick={() => setChannel(c.value)}
          >
            {c.label}
          </button>
        ))}
        <label className="checker-toggle">
          <input type="checkbox" checked={checker} onChange={(e) => setChecker(e.target.checked)} />
          {t('preview.checker')}
        </label>
        {size && <span className="image-size">{size.w} × {size.h}</span>}
      </div>
      <div className={checker ? 'viewer-image checker' : 'viewer-image'}>
        <canvas ref={canvasRef} title={name} />
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- JSON

/** 文本查看器：只渲染可视行；超长逻辑行分段，避免单行大 JSON 卡死渲染进程 */
function TextViewer({
  data,
  isJson,
  truncated
}: {
  data: Uint8Array;
  isJson: boolean;
  truncated: boolean;
}) {
  const { t } = useI18n();
  const scrollRef = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewportH, setViewportH] = useState(0);

  const view = useMemo(() => {
    const decoded = new TextDecoder().decode(data);
    let text = decoded;
    let highlight = false;
    // 大 JSON 不再 JSON.parse + stringify + 全量高亮，避免数倍内存放大
    if (isJson && data.length <= JSON_FORMAT_LIMIT) {
      try {
        text = JSON.stringify(JSON.parse(decoded), null, 2);
        highlight = true;
      } catch {
        // 非法 JSON 按普通文本显示
      }
    }
    return {
      rows: splitTextRows(text),
      highlight,
      largeJson: isJson && data.length > JSON_FORMAT_LIMIT
    };
  }, [data, isJson]);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    setViewportH(el.clientHeight);
    const ro = new ResizeObserver(() => setViewportH(el.clientHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0, left: 0 });
    setScrollTop(0);
  }, [data]);

  const start = Math.max(0, Math.floor(scrollTop / TEXT_ROW_HEIGHT) - TEXT_OVERSCAN);
  const visibleCount = Math.ceil((viewportH || 600) / TEXT_ROW_HEIGHT);
  const end = Math.min(view.rows.length, start + visibleCount + TEXT_OVERSCAN * 2);
  const visibleRows = view.rows.slice(start, end);

  return (
    <div className="text-viewer-wrap">
      {truncated && <div className="viewer-notice">{t('preview.truncated')}</div>}
      {view.largeJson && <div className="viewer-notice">{t('preview.largeJson')}</div>}
      <div
        className="viewer-text-stream"
        ref={scrollRef}
        onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
      >
        <div
          className="viewer-text-spacer"
          style={{ height: view.rows.length * TEXT_ROW_HEIGHT }}
        >
          <div
            className="viewer-text-rows"
            style={{ transform: `translateY(${start * TEXT_ROW_HEIGHT}px)` }}
          >
            {visibleRows.map((row, i) =>
              view.highlight ? (
                <div
                  key={start + i}
                  className="viewer-text-line"
                  dangerouslySetInnerHTML={{ __html: highlightJson(row) }}
                />
              ) : (
                <div key={start + i} className="viewer-text-line">{row}</div>
              )
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

function splitTextRows(text: string): string[] {
  const rows: string[] = [];
  for (const line of text.split(/\r?\n/)) {
    if (line.length <= TEXT_ROW_CHUNK) {
      rows.push(line);
      continue;
    }
    for (let i = 0; i < line.length; i += TEXT_ROW_CHUNK) {
      rows.push(line.slice(i, i + TEXT_ROW_CHUNK));
    }
  }
  return rows;
}

/** 极简 JSON 高亮：字符串/数字/布尔/键名着色（先转义 HTML） */
function highlightJson(json: string): string {
  const escaped = json
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
  return escaped.replace(
    /("(?:\\.|[^"\\])*")(\s*:)?|\b(true|false|null)\b|(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)/g,
    (match, str, colon, bool, num) => {
      if (str) {
        return colon
          ? `<span class="json-key">${str}</span>${colon}`
          : `<span class="json-string">${str}</span>`;
      }
      if (bool) return `<span class="json-bool">${bool}</span>`;
      if (num) return `<span class="json-num">${num}</span>`;
      return match;
    }
  );
}

// ---------------------------------------------------------------- Dump / Hex

export function DumpView({ payload, asset }: { payload: AssetPayload; asset: AssetEntry }) {
  return (
    <div className="dump-view">
      <h4>{asset.name}</h4>
      <table>
        <tbody>
          {Object.entries(payload.meta).map(([k, v]) => (
            <tr key={k}>
              <td className="dump-key">{k}</td>
              <td>{String(v)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** 简单 Hex 视图：每行 16 字节，偏移 + hex + ASCII */
function HexView({
  data,
  truncated,
  originalSize
}: {
  data: Uint8Array;
  truncated: boolean;
  originalSize?: number;
}) {
  const lines: string[] = [];
  const limit = Math.min(data.length, MAX_HEX_PREVIEW_BYTES);
  for (let off = 0; off < limit; off += 16) {
    const slice = data.slice(off, off + 16);
    const hex = Array.from(slice, (b) => b.toString(16).padStart(2, '0')).join(' ');
    const ascii = Array.from(slice, (b) => (b >= 0x20 && b < 0x7f ? String.fromCharCode(b) : '.')).join('');
    lines.push(`${off.toString(16).padStart(8, '0')}  ${hex.padEnd(47)}  ${ascii}`);
  }
  if (truncated || data.length > limit) {
    lines.push(`… 已截断，共 ${originalSize ?? data.length} 字节`);
  }
  return <pre className="viewer-hex">{lines.join('\n')}</pre>;
}
