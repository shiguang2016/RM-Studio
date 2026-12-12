import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

/** 正式 React UI；POC 由 vite.tauri.poc.config.ts 单独保留。 */
const tauriConfig = JSON.parse(readFileSync(resolve(__dirname, 'src-tauri/tauri.conf.json'), 'utf8'));
const tauriCsp = tauriConfig.app.security.csp as string;
const cspMetaPattern = /(<meta\s+http-equiv="Content-Security-Policy"\s+content=")[^"]*("\s*\/>)/s;

export default defineConfig({
  root: resolve(__dirname, 'src/renderer'),
  base: './',
  plugins: [
    react(),
    {
      name: 'tauri-production-csp',
      transformIndexHtml(html) {
        if (!cspMetaPattern.test(html)) throw new Error('Tauri CSP meta tag is missing');
        return html.replace(cspMetaPattern, `$1${tauriCsp}$2`);
      }
    }
  ],
  clearScreen: false,
  server: { port: 5174, strictPort: true },
  build: { outDir: resolve(__dirname, 'dist/tauri'), emptyOutDir: true }
});
