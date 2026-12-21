/** 无 vitest 环境的测试入口：esbuild 打包后 node 直跑 */
import './tauri-contract.test';
// PreviewPanel 的后端入口在模块初始化时读取 window；SSR 测试只需要明确的空桌面环境。
Object.defineProperty(globalThis, 'window', { value: {}, configurable: true });
await import('./preview-panel.test');
await import('./about-dialog.test');
await import('./app-layout.test');
await import('./main-menu.test');
await import('./second-phase.test');
import { report } from './vitest-shim.mts';

await report();
