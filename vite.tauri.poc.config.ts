import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { resolve } from 'path';

/** 阶段 1 的独立诊断页，不随正式 UI 入口切换而删除。 */
export default defineConfig({
  root: resolve(__dirname, 'tauri-poc'),
  plugins: [react()],
  clearScreen: false,
  server: { port: 5174, strictPort: true },
  build: { outDir: resolve(__dirname, 'dist/tauri-poc'), emptyOutDir: true }
});
