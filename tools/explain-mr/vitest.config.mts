import { defineConfig } from 'vitest/config';
import { jobs } from './scripts/loadcheck.mjs';

// Worker count comes from the game and load probe: one worker while a game is running.
// Tests that need a DOM opt in per file with `// @vitest-environment jsdom`.
export default defineConfig({
  test: {
    include: ['tests/unit/**/*.test.{ts,tsx}'],
    environment: 'node',
    maxWorkers: jobs(),
  },
});
