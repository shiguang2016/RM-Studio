import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server.browser';
import { describe, expect, it } from 'vitest';
import PreviewPanel, { DumpView, PreviewView } from '../src/renderer/src/components/PreviewPanel';
import { I18nProvider } from '../src/renderer/src/i18n';
import type { AssetEntry, AssetPayload } from '../src/shared/types';

const asset: AssetEntry = {
  id: 'asset-component',
  name: 'Asset.dat',
  container: 'www/assets',
  type: 'other',
  ext: 'dat',
  size: 4,
  encrypted: false,
  source: { kind: 'fs', absPath: 'C:/game/www/assets/Asset.dat' }
};

function payload(mime: string, data: Uint8Array = new Uint8Array()): AssetPayload {
  return {
    data,
    mime,
    meta: {},
    originalSize: data.byteLength,
    loadedSize: data.byteLength,
    truncated: false
  };
}

function render(node: React.ReactNode): string {
  return renderToStaticMarkup(<I18nProvider>{node}</I18nProvider>);
}

function preview(mime: string, data?: Uint8Array): string {
  return render(
    <PreviewView
      payload={payload(mime, data)}
      asset={asset}
      blobUrl="blob:https://localhost/component-test"
      truncated={false}
    />
  );
}

function occurrences(text: string, pattern: RegExp): number {
  return text.match(pattern)?.length ?? 0;
}

describe('React preview components', () => {
  it('renders the empty PreviewPanel without creating a media element', () => {
    const html = render(
      <PreviewPanel asset={null} engine="mv" encryptionKey={null} />
    );
    expect(html.includes('preview.selectHint')).toBe(false);
    expect(html.includes('<audio')).toBe(false);
    expect(html.includes('<video')).toBe(false);
    expect(html.includes('<canvas')).toBe(false);
    expect(occurrences(html, /class="preview-tabs"/g)).toBe(1);
  });

  it('routes image, audio, video and font payloads to their existing viewers', () => {
    const image = preview('image/png');
    expect(image.includes('<canvas')).toBe(true);
    expect(image.includes('title="Asset.dat"')).toBe(true);
    expect(image.includes('channel-btn active')).toBe(true);

    const audio = preview('audio/wav');
    expect(audio.includes('<audio')).toBe(true);
    expect(audio.includes('src="blob:https://localhost/component-test"')).toBe(true);

    const video = preview('video/webm');
    expect(video.includes('<video')).toBe(true);
    expect(video.includes('src="blob:https://localhost/component-test"')).toBe(true);

    const font = preview('font/ttf');
    expect(font.includes('<style')).toBe(true);
    expect(font.includes('@font-face')).toBe(true);
    expect(font.includes('preview-font')).toBe(true);
    expect(font.includes('The quick brown fox')).toBe(true);
  });

  it('renders only the initial virtual window for a 5000-line text asset', () => {
    const text = Array.from({ length: 5000 }, (_, index) => `LINE_${index}`).join('\n');
    const html = preview('text/plain', new TextEncoder().encode(text));
    expect(occurrences(html, /class="viewer-text-line"/g)).toBe(54);
    expect(html.includes('LINE_0</div>')).toBe(true);
    expect(html.includes('LINE_53</div>')).toBe(true);
    expect(html.includes('LINE_54</div>')).toBe(false);
    expect(html.includes('LINE_4999')).toBe(false);
    expect(html.includes('height:100000px')).toBe(true);
    expect(html.includes('translateY(0px)')).toBe(true);
  });

  it('splits a long logical line into bounded virtual rows', () => {
    const html = preview('text/plain', new TextEncoder().encode('x'.repeat(5000)));
    expect(occurrences(html, /class="viewer-text-line"/g)).toBe(3);
    expect(html.includes('height:60px')).toBe(true);
  });

  it('formats JSON with highlighting while escaping embedded HTML', () => {
    const json = JSON.stringify({ message: '<script>window.bad = true</script>', value: 7 });
    const html = preview('application/json', new TextEncoder().encode(json));
    expect(html.includes('<script>window.bad')).toBe(false);
    expect(html.includes('&lt;script&gt;')).toBe(true);
    expect(html.includes('class="json-key"')).toBe(true);
    expect(html.includes('class="json-num"')).toBe(true);
  });

  it('renders truncated Hex with the original byte size', () => {
    const data = new Uint8Array([0x41, 0x00, 0x42, 0xff]);
    const original = payload('', data);
    original.truncated = true;
    original.originalSize = 8192;
    const html = render(
      <PreviewView
        payload={original}
        asset={asset}
        blobUrl={null}
        truncated={true}
      />
    );
    expect(html.includes('00000000')).toBe(true);
    expect(html.includes('41 00 42 ff')).toBe(true);
    expect(html.includes('A.B.')).toBe(true);
    expect(html.includes('共 8192 字节')).toBe(true);
  });

  it('renders Dump metadata without relying on media bytes', () => {
    const media = payload('audio/wav');
    media.previewBlob = new Blob([new Uint8Array([1, 2, 3, 4])], { type: 'audio/wav' });
    media.loadedSize = 4;
    media.originalSize = 4;
    media.meta = { Format: 'WAV', Channels: 1 };
    const html = render(<DumpView payload={media} asset={asset} />);
    expect(media.data.byteLength).toBe(0);
    expect(html.includes('<h4>Asset.dat</h4>')).toBe(true);
    expect(html.includes('Format')).toBe(true);
    expect(html.includes('WAV')).toBe(true);
    expect(html.includes('Channels')).toBe(true);
    expect(html.includes('<td>1</td>')).toBe(true);
  });
});
