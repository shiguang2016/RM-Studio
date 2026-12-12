import type { IndexResult } from '../../../shared/types';
import { useI18n } from '../i18n';

interface Props {
  index: IndexResult | null;
  canExport: boolean;
  /** 当前生效的密钥（手动优先于自动） */
  effectiveKey: string | null;
  /** 密钥来源：手动 / 自动 / 无 */
  keySource: 'manual' | 'auto' | 'none';
  /** 是否有自定义伪头参数 */
  customHeader: boolean;
  onOpenDirectory(): void;
  onOpenArchive(): void;
  onExportAll(): void;
  onOpenKeyPanel(): void;
  onOpenAbout(): void;
}

/** 顶部工具栏：打开 + 导出 + 密钥设置 + 引擎/密钥状态 + 语言切换 */
export default function Toolbar({
  index,
  canExport,
  effectiveKey,
  keySource,
  customHeader,
  onOpenDirectory,
  onOpenArchive,
  onExportAll,
  onOpenKeyPanel,
  onOpenAbout
}: Props) {
  const { t, lang, setLang } = useI18n();

  return (
    <div className="toolbar">
      <button onClick={onOpenDirectory}>{t('toolbar.openDirectory')}</button>
      <button onClick={onOpenArchive}>{t('toolbar.openArchive')}</button>
      <span className="toolbar-sep" />
      <button onClick={onExportAll} disabled={!canExport}>{t('toolbar.exportAll')}</button>
      <span className="toolbar-sep" />
      <button
        onClick={onOpenKeyPanel}
        className={keySource === 'manual' || customHeader ? 'btn-attention' : ''}
      >
        {t('toolbar.keySettings')}{customHeader ? t('toolbar.customHeaderSuffix') : ''}
      </button>
      {index && (
        <span className="toolbar-info">
          {t('toolbar.engine')}: <b>{index.engine.toUpperCase()}</b>
          {' · '}{t('toolbar.key')}:{' '}
          {effectiveKey ? (
            <>
              <code>{effectiveKey.slice(0, 8)}…</code>
              <span className={keySource === 'manual' ? 'key-tag manual' : 'key-tag'}>
                {keySource === 'manual' ? t('toolbar.keyManual') : t('toolbar.keyAuto')}
              </span>
            </>
          ) : (
            <i>{t('toolbar.keyMissing')}</i>
          )}
        </span>
      )}
      <button type="button" className="toolbar-about" onClick={onOpenAbout}>
        {t('toolbar.about')}
      </button>
      <span className="toolbar-lang">
        <select
          value={lang}
          onChange={(e) => setLang(e.target.value as 'zh' | 'en')}
          title={t('toolbar.language')}
        >
          <option value="zh">简体中文</option>
          <option value="en">English</option>
        </select>
      </span>
    </div>
  );
}
