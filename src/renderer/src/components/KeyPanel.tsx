import { useEffect, useRef, useState } from 'react';
import {
  DEFAULT_MVMZ_HEADER,
  type KeyDetectResult,
  type MvmzHeaderConfig
} from '../../../shared/types';
import { assertRm, rm } from '../api';
import { formatError } from '../backend-message';
import { useI18n } from '../i18n';

interface Props {
  /** 自动检测到的密钥（只读展示） */
  autoKey: string | null;
  /** 当前手动密钥（null = 跟随自动） */
  sessionKey: string | null;
  headerConfig: Partial<MvmzHeaderConfig>;
  onSave(sessionKey: string | null, headerConfig: Partial<MvmzHeaderConfig>): void;
  onClose(): void;
}

/**
 * 密钥设置面板：
 * - 拖入 / 选择任意密钥来源文件（System.json、加密图片 .rpgmvp/.png_、rpg_core.js）自动检测密钥
 * - 密钥未自动获取 / 需要覆盖时手动输入
 * - 自定义伪头参数（应对约 1% 改过 rpg_core.js Header 的游戏）
 */
export default function KeyPanel({ autoKey, sessionKey, headerConfig, onSave, onClose }: Props) {
  const { t } = useI18n();
  const [keyText, setKeyText] = useState(sessionKey ?? '');
  const [headerLen, setHeaderLen] = useState(String(headerConfig.headerLen ?? DEFAULT_MVMZ_HEADER.headerLen));
  const [signature, setSignature] = useState(headerConfig.signature ?? DEFAULT_MVMZ_HEADER.signature);
  const [version, setVersion] = useState(headerConfig.version ?? DEFAULT_MVMZ_HEADER.version);
  const [remain, setRemain] = useState(headerConfig.remain ?? DEFAULT_MVMZ_HEADER.remain);

  /** 密钥合法性检查（规则与 core 里 validateKey 保持一致） */
  const checkKey = (key: string): string | null => {
    if (!/^[0-9a-fA-F]+$/.test(key)) return t('keyPanel.keyInvalidChars');
    if (key.length !== 32) return t('keyPanel.keyInvalidLen', { n: key.length });
    return null;
  };
  const keyError = keyText.trim() ? checkKey(keyText.trim()) : null;

  // ---- 文件检测密钥 ----
  const [dragging, setDragging] = useState(false);
  const [detecting, setDetecting] = useState(false);
  const [detectResult, setDetectResult] = useState<{ key: string; source: string } | null>(null);
  const [detectError, setDetectError] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const detectRequestRef = useRef(0);
  const nativeKeyDetection = Boolean(rm?.chooseKeyFile && rm.detectKeyFromPath);

  const runDetection = async (detect: () => Promise<KeyDetectResult | null>) => {
    const requestId = ++detectRequestRef.current;
    setDetecting(true);
    setDetectError(null);
    setDetectResult(null);
    try {
      const result = await detect();
      if (requestId !== detectRequestRef.current || !result) return;
      if (result.key) {
        setDetectResult({ key: result.key, source: result.source ?? '' });
      } else {
        setDetectError(
          formatError(result.error ?? { code: 'missing_key', message: 'No key detected' }, t)
        );
      }
    } catch (e) {
      if (requestId === detectRequestRef.current) setDetectError(formatError(e, t));
    } finally {
      if (requestId === detectRequestRef.current) setDetecting(false);
    }
  };

  const detectFromFile = (file: File) =>
    runDetection(async () => {
      const data = new Uint8Array(await file.arrayBuffer());
      return assertRm().detectKeyFromFile({ name: file.name, data });
    });

  const chooseFile = () => {
    const api = assertRm();
    if (!api.chooseKeyFile || !api.detectKeyFromPath) {
      fileInputRef.current?.click();
      return;
    }
    void runDetection(async () => {
      const selected = await api.chooseKeyFile!();
      if (selected.canceled || !selected.path) return null;
      return api.detectKeyFromPath!(selected.path);
    });
  };

  useEffect(() => {
    const api = rm;
    if (!api?.onNativeFileDrop || !api.detectKeyFromPath) return;
    const unsubscribe = api.onNativeFileDrop((path, dragging) => {
      setDragging(dragging);
      if (path) void runDetection(() => api.detectKeyFromPath!(path));
    });
    return () => {
      ++detectRequestRef.current;
      unsubscribe();
    };
  }, [t]);

  useEffect(() => () => {
    ++detectRequestRef.current;
  }, []);

  const handleSave = () => {
    if (keyError) return;
    const len = parseInt(headerLen, 10);
    const cfg: Partial<MvmzHeaderConfig> = {};
    if (!isNaN(len) && len !== DEFAULT_MVMZ_HEADER.headerLen) cfg.headerLen = len;
    if (signature !== DEFAULT_MVMZ_HEADER.signature) cfg.signature = signature;
    if (version !== DEFAULT_MVMZ_HEADER.version) cfg.version = version;
    if (remain !== DEFAULT_MVMZ_HEADER.remain) cfg.remain = remain;
    onSave(keyText.trim() || null, cfg);
    onClose();
  };

  const resetHeader = () => {
    setHeaderLen(String(DEFAULT_MVMZ_HEADER.headerLen));
    setSignature(DEFAULT_MVMZ_HEADER.signature);
    setVersion(DEFAULT_MVMZ_HEADER.version);
    setRemain(DEFAULT_MVMZ_HEADER.remain);
  };

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <h3>{t('keyPanel.title')}</h3>

        {/* ---- 从文件检测密钥（对齐原 Petschko 工具的「检测」按钮） ---- */}
        <div
          className={dragging ? 'key-dropzone dragging' : 'key-dropzone'}
          onDragOver={(e) => {
            e.preventDefault();
            setDragging(true);
          }}
          onDragLeave={() => setDragging(false)}
          onDrop={(e) => {
            e.preventDefault();
            setDragging(false);
            if (nativeKeyDetection) return;
            const file = e.dataTransfer.files?.[0];
            if (file) void detectFromFile(file);
          }}
        >
          <div className="key-dropzone-text">
            {t('keyPanel.dropHint')}
            <br />
            <span className="form-hint">{t('keyPanel.dropSubHint')}</span>
          </div>
          <button onClick={chooseFile} disabled={detecting}>
            {detecting ? t('keyPanel.detecting') : t('keyPanel.chooseFile')}
          </button>
          {!nativeKeyDetection && (
            <input
              ref={fileInputRef}
              type="file"
              hidden
              accept=".json,.rpgmvp,.png_,.js"
              onChange={(e) => {
                const file = e.target.files?.[0];
                if (file) void detectFromFile(file);
                e.target.value = '';
              }}
            />
          )}
        </div>
        {detectResult && (
          <div className="detect-result">
            <span className="form-ok-inline">{t('keyPanel.detected', { source: detectResult.source })}</span>
            <code className="detect-key">{detectResult.key}</code>
            <button className="btn-secondary" onClick={() => setKeyText(detectResult.key)}>
              {t('keyPanel.useKey')}
            </button>
          </div>
        )}
        {detectError && <div className="form-error">⚠ {detectError}</div>}

        <div className="form-row">
          <label>{t('keyPanel.autoDetect')}</label>
          <span className="auto-key">
            {autoKey ? <code>{autoKey}</code> : <i>{t('keyPanel.notAcquired')}</i>}
          </span>
        </div>

        <div className="form-row">
          <label>{t('keyPanel.manualKey')}</label>
          <input
            type="text"
            placeholder={t('keyPanel.manualPlaceholder')}
            value={keyText}
            onChange={(e) => setKeyText(e.target.value)}
            spellCheck={false}
          />
        </div>
        {keyError && <div className="form-error">⚠ {keyError}</div>}
        {keyText.trim() && !keyError && <div className="form-ok">{t('keyPanel.keyValid')}</div>}

        <details className="header-section">
          <summary>{t('keyPanel.customHeader')}</summary>
          <div className="form-row">
            <label>{t('keyPanel.headerLen')}</label>
            <input type="number" value={headerLen} onChange={(e) => setHeaderLen(e.target.value)} min={1} />
          </div>
          <div className="form-row">
            <label>{t('keyPanel.signature')}</label>
            <input type="text" value={signature} onChange={(e) => setSignature(e.target.value)} spellCheck={false} />
          </div>
          <div className="form-row">
            <label>{t('keyPanel.version')}</label>
            <input type="text" value={version} onChange={(e) => setVersion(e.target.value)} spellCheck={false} />
          </div>
          <div className="form-row">
            <label>{t('keyPanel.remain')}</label>
            <input type="text" value={remain} onChange={(e) => setRemain(e.target.value)} spellCheck={false} />
          </div>
          <div className="form-hint">{t('keyPanel.headerHint')}</div>
          <button className="btn-secondary" onClick={resetHeader}>{t('keyPanel.resetHeader')}</button>
        </details>

        <div className="modal-actions">
          <button onClick={onClose}>{t('keyPanel.cancel')}</button>
          <button className="btn-primary" onClick={handleSave} disabled={!!keyError}>{t('keyPanel.save')}</button>
        </div>
      </div>
    </div>
  );
}
