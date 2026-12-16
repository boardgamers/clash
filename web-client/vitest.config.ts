import { defineConfig } from 'vitest/config';

// Keep the existing node:test regressions and viewer/WASM build pipeline separate.
export default defineConfig({
  test: {
    include: ['src/**/*.vitest.ts'],
    environment: 'node',
  },
});
