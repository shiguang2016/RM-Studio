import type { AssetType, EncryptionFilter } from '../../../shared/types';
import { useI18n } from '../i18n';

interface Props {
  text: string;
  type: AssetType | 'all';
  encryption: EncryptionFilter;
  onTextChange(v: string): void;
  onTypeChange(v: AssetType | 'all'): void;
  onEncryptionChange(v: EncryptionFilter): void;
}

/** 对应 AssetStudio 的 "Filter Name / Type" 行 */
export default function FilterBar({ text, type, encryption, onTextChange, onTypeChange, onEncryptionChange }: Props) {
  const { t } = useI18n();

  const TYPE_OPTIONS: Array<{ value: AssetType | 'all'; label: string }> = [
    { value: 'all', label: t('filter.all') },
    { value: 'texture', label: t('filter.texture') },
    { value: 'audio', label: t('filter.audio') },
    { value: 'video', label: t('filter.video') },
    { value: 'data', label: t('filter.data') },
    { value: 'font', label: t('filter.font') },
    { value: 'archive', label: t('filter.archive') },
    { value: 'other', label: t('filter.other') }
  ];

  return (
    <div className="filter-bar">
      <label>
        {t('filter.type')}
        <select value={type} onChange={(e) => onTypeChange(e.target.value as AssetType | 'all')}>
          {TYPE_OPTIONS.map((o) => (
            <option key={o.value} value={o.value}>{o.label}</option>
          ))}
        </select>
      </label>
      <label>
        {t('filter.encryption')}
        <select
          value={encryption}
          onChange={(e) => onEncryptionChange(e.target.value as EncryptionFilter)}
        >
          <option value="all">{t('filter.encryptionAll')}</option>
          <option value="encrypted">{t('filter.encryptedOnly')}</option>
          <option value="plain">{t('filter.plainOnly')}</option>
        </select>
      </label>
      <label className="filter-name">
        {t('filter.name')}
        <input
          type="text"
          placeholder={t('filter.placeholder')}
          value={text}
          onChange={(e) => onTextChange(e.target.value)}
        />
      </label>
    </div>
  );
}
