import { bindings, defineConfig } from "cf/config";

/** The local database needs an id for `npm run db:local`. The real one is found by its name. */
const LOCAL_DATABASE = "00000000-0000-4000-8000-000000000001";

export default defineConfig(({ mode }) => ({
	worker: {
		name: "neodlp-website",
		compatibilityDate: "2026-10-30",
		compatibilityFlags: [
			"global_fetch_strictly_public",
			"nodejs_compat",
		],
		entrypoint: "@astrojs/cloudflare/entrypoints/server",
		observability: {
			enabled: true,
		},
		env: {
			ASSETS: bindings.assets(),
			// Without ids, `cf deploy` creates what is missing.
			DB: bindings.d1(
				mode === "development"
					? { id: LOCAL_DATABASE }
					: { name: "neodlp-website" },
			),
			CACHE: bindings.kv(),
			PICTURES: bindings.r2({ name: "neodlp-website-images" }),
			// Per address: opening the app takes a handful of requests.
			EVENTS_LIMIT: bindings.rateLimit({
				namespace: "1001",
				simple: { limit: 60, period: 60 },
			}),
			BETTER_AUTH_SECRET: bindings.secret(),
		},
	},
}));
