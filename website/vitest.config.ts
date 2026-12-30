import { defineConfig } from "vitest/config";

/** Without Astro's plugins: only `src/lib/sponsored` is tested, which needs no server. */
export default defineConfig({
	test: { include: ["src/**/*.test.ts"] },
});
