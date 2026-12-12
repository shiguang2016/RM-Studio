import type { IndexWarning } from '../../shared/types';
import { normalizeBackendError } from '../../shared/tauri-contract';

export type Translate = (
  path: string,
  vars?: Record<string, string | number>
) => string;

/** 字符串 warning 原样保留；Rust 的结构化 warning 按 code 本地化。 */
export function formatWarning(warning: IndexWarning, t: Translate): string {
  if (typeof warning === 'string') return warning;
  const path = `backend.warning.${warning.code}`;
  const translated = t(path, warning.details);
  return translated === path ? warning.code : translated;
}

/** 保留原始 message 作为未知错误的回退，绝不把对象直接转成 [object Object]。 */
export function formatError(reason: unknown, t: Translate): string {
  if (typeof reason === 'string') return reason;
  const error = normalizeBackendError(reason);
  const path = `backend.error.${error.code}`;
  const translated = t(path, { ...error.details, message: error.message });
  return translated === path ? error.message : translated;
}
