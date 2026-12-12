import type { RmApi } from '../../shared/ipc-channels';
import { createTauriApi } from './tauri-api';

function hasTauriRuntime(): boolean {
  return '__TAURI_INTERNALS__' in window;
}

/** 正式后端入口：React 组件只依赖统一的 RmApi 契约。 */
export const rm: RmApi | undefined = hasTauriRuntime() ? createTauriApi() : undefined;

export function assertRm(): RmApi {
  if (!rm) throw new Error('当前没有可用的 Tauri 桌面后端，请在 RM Studio 中运行');
  return rm;
}
