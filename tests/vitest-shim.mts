/**
 * 极简 vitest API 垫片：让 *.test.ts 可以在无 vitest 的沙箱环境里
 * 通过 esbuild 打包后直接用 node 运行。
 * 只实现本项目用到的断言子集，it 支持同步和异步函数。
 */

let passed = 0;
let failed = 0;
const failures: string[] = [];
let currentSuite = '';
let pending: Promise<void> = Promise.resolve();

export function describe(name: string, fn: () => void): void {
  const prev = currentSuite;
  currentSuite = prev ? `${prev} > ${name}` : name;
  fn();
  currentSuite = prev;
}

export function it(name: string, fn: () => void | Promise<void>): void {
  const suite = currentSuite;
  pending = pending.then(async () => {
    try {
      await fn();
      passed++;
      console.log(`  ✓ ${suite} > ${name}`);
    } catch (e) {
      failed++;
      failures.push(`${suite} > ${name}: ${e instanceof Error ? e.message : String(e)}`);
      console.error(`  ✗ ${suite} > ${name}`);
    }
  });
}

function eq(a: unknown, b: unknown): boolean {
  if (a instanceof Uint8Array && b instanceof Uint8Array) {
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
    return true;
  }
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((x, i) => eq(x, b[i]));
  }
  if (a && b && typeof a === 'object' && typeof b === 'object') {
    const aRecord = a as Record<string, unknown>;
    const bRecord = b as Record<string, unknown>;
    const aKeys = Object.keys(aRecord);
    const bKeys = Object.keys(bRecord);
    return (
      aKeys.length === bKeys.length &&
      aKeys.every((key) => Object.hasOwn(bRecord, key) && eq(aRecord[key], bRecord[key]))
    );
  }
  return Object.is(a, b);
}

export function expect(actual: unknown) {
  return {
    toBe(expected: unknown) {
      if (!Object.is(actual, expected)) {
        throw new Error(`期望 ${String(expected)}，实际 ${String(actual)}`);
      }
    },
    toEqual(expected: unknown) {
      if (!eq(actual, expected)) {
        throw new Error(`toEqual 失败（长度/内容不符）`);
      }
    },
    toHaveLength(n: number) {
      const len = (actual as { length: number }).length;
      if (len !== n) throw new Error(`期望长度 ${n}，实际 ${len}`);
    },
    toBeNull() {
      if (actual !== null) throw new Error(`期望 null，实际 ${String(actual)}`);
    },
    toMatch(re: RegExp) {
      if (!re.test(String(actual))) throw new Error(`"${String(actual)}" 不匹配 ${re}`);
    },
    toThrowError(re?: RegExp) {
      const fn = actual as () => void;
      let threw: Error | null = null;
      try {
        fn();
      } catch (e) {
        threw = e instanceof Error ? e : new Error(String(e));
      }
      if (!threw) throw new Error('期望抛错，但没有抛');
      if (re && !re.test(threw.message)) {
        throw new Error(`错误消息 "${threw.message}" 不匹配 ${re}`);
      }
    },
    toThrow(re?: RegExp) {
      this.toThrowError(re);
    }
  };
}

export async function report(): Promise<void> {
  await pending;
  console.log(`\n结果: ${passed} 通过, ${failed} 失败`);
  if (failed > 0) {
    for (const f of failures) console.error(`  失败: ${f}`);
    process.exit(1);
  }
}
