// @ts-check
import { defineConfig } from "astro/config";
import fumadocs from "@fumadocs/astro";
import cloudflare from "@astrojs/cloudflare";
import react from "@astrojs/react";
import sitemap from "@astrojs/sitemap";
import tailwindcss from "@tailwindcss/vite";

/**
 * In development, the Cloudflare adapter bundles the packages that the server uses. Fumadocs would
 * then be there twice, and one copy wouldn't know the pages of the other. It excludes itself only
 * for the browser. A package that is only found with the first page would load everything again,
 * with the same result, so it is named here.
 * @type {import("vite").Plugin}
 */
const fumadocsOnce = {
	name: "fumadocs-once",
	configEnvironment: (name) =>
		name === "client"
			? undefined
			: {
					optimizeDeps: {
						exclude: ["@fumadocs/astro"],
						include: ["fumadocs-core/server"],
					},
				},
};

// https://astro.build/config
export default defineConfig({
	adapter: cloudflare(),
	integrations: [
		react(),
		sitemap({ filter: (page) => !page.includes("/admin") }),
		fumadocs({ components: "./src/components/docs/mdx.tsx" }),
	],
	vite: {
		plugins: [tailwindcss(), fumadocsOnce],
	},
	site: "https://neodlp.neosubhamoy.com",
	output: "server",
});
