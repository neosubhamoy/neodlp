import { bindings, defineConfig } from "cf/config";

/** The local database, which needs an id for `npm run db:local`. */
const LOCAL_DATABASE = "00000000-0000-4000-8000-000000000001";
/**
 * The database `neodlp-website` and the cache `neodlp-website-cache`.
 * By id, as previews of a branch get neither of them by name.
 */
const DATABASE = "4d659e25-26a4-4624-9d63-227f5ebfe2b9";
const CACHE = "a4786c5a39894462a7cbe3fd0a00c04f";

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
			// The database, the cache and the bucket must exist before the first deployment.
			DB: bindings.d1({
				id: mode === "development" ? LOCAL_DATABASE : DATABASE,
			}),
			CACHE: bindings.kv(mode === "development" ? {} : { id: CACHE }),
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
