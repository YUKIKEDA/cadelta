declare module 'node:assert/strict' {
  function equal<T>(actual: unknown, expected: T, message?: string | Error): asserts actual is T;
  function deepEqual<T>(
    actual: unknown,
    expected: T,
    message?: string | Error,
  ): asserts actual is T;
  function ok(value: unknown, message?: string | Error): asserts value;

  const assert: {
    equal: typeof equal;
    deepEqual: typeof deepEqual;
    ok: typeof ok;
  };
  export default assert;
}

declare module 'node:test' {
  function test(name: string, fn: () => void | Promise<void>): void;
  export default test;
}
