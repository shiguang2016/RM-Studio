import { useEffect, useRef, useState } from 'react';
import { openUrl } from '@tauri-apps/plugin-opener';
import { version as appVersion } from '../../../../package.json';
import { useI18n } from '../i18n';

const GITHUB_REPO_URL = 'https://github.com/shiguang2016/RM-Studio';

interface Props {
  onClose(): void;
}

type AboutView = 'about' | 'license' | 'credits';

const MIT_LICENSE_TEXT = `MIT License

Copyright (c) 2026 RM Studio contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`;

export default function AboutDialog({ onClose }: Props) {
  const { t } = useI18n();
  const [view, setView] = useState<AboutView>('about');
  const [openError, setOpenError] = useState<string | null>(null);
  const okButtonRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    const previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    okButtonRef.current?.focus();
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
      }
    };
    document.addEventListener('keydown', handleKeyDown);
    return () => {
      document.removeEventListener('keydown', handleKeyDown);
      previousFocus?.focus();
    };
  }, [onClose]);

  return (
    <div className="modal-overlay" onClick={onClose}>
      <div
        className="modal about-dialog"
        role="dialog"
        aria-modal="true"
        aria-label={t('about.title')}
        onClick={(event) => event.stopPropagation()}
      >
        <div className="about-banner">
          <h2>RM Studio</h2>
        </div>

        {view === 'about' && (
          <div className="about-body">
            <div className="about-product-name">RM Studio</div>
            <p>{t('about.version', { version: appVersion })}</p>
            <p>{t('about.copyright')}</p>
            {openError && <p className="about-open-error" role="alert">{openError}</p>}
          </div>
        )}

        {view === 'license' && (
          <div className="about-body about-detail-body">
            <h3>{t('about.licenseTitle')}</h3>
            <pre className="about-license-text" tabIndex={0}>{MIT_LICENSE_TEXT}</pre>
          </div>
        )}

        {view === 'credits' && (
          <div className="about-body about-detail-body">
            <h3>{t('about.creditsTitle')}</h3>
            <p className="about-credits-intro">{t('about.creditsIntro')}</p>
            <ul className="about-credits-list">
              <li><b>Petschko/RPG-Maker-MV-Decrypter</b><span>{t('about.creditMvMz')}</span></li>
              <li><b>uuksu/RPGMakerDecrypter</b><span>{t('about.creditRgssad')}</span></li>
              <li><b>mkxp-z/mkxp-z</b><span>{t('about.creditMkxp')}</span></li>
              <li><b>Perfare/AssetStudio</b><span>{t('about.creditAssetStudio')}</span></li>
              <li><b>Tauri · Rust · React · Vite</b><span>{t('about.creditToolchain')}</span></li>
            </ul>
          </div>
        )}

        <div className="about-actions">
          <div className="about-secondary-actions">
            {view === 'about' ? (
              <>
                <button type="button" onClick={() => setView('license')}>{t('about.license')}</button>
                <button type="button" onClick={() => setView('credits')}>{t('about.credits')}</button>
                <button
                  type="button"
                  onClick={() => {
                    setOpenError(null);
                    void openUrl(GITHUB_REPO_URL).catch((reason) => {
                      setOpenError(t('about.githubOpenFailed', { reason: String(reason) }));
                    });
                  }}
                >
                  {t('about.github')}
                </button>
              </>
            ) : (
              <button type="button" onClick={() => setView('about')}>{t('about.back')}</button>
            )}
          </div>
          <button ref={okButtonRef} type="button" className="btn-primary" onClick={onClose}>
            {t('about.ok')}
          </button>
        </div>
      </div>
    </div>
  );
}
