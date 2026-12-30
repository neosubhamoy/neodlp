import { readdirSync, readFileSync } from "node:fs";
import { DatabaseSync, type SQLInputValue } from "node:sqlite";
import type { Storage } from "./sponsored/store";

/** As much of D1, KV and R2 as the stores use, with the real migrations. */
export function fakes() {
	const sqlite = new DatabaseSync(":memory:");
	const migrations = new URL("../../migrations/", import.meta.url);
	for (const name of readdirSync(migrations).sort())
		sqlite.exec(readFileSync(new URL(name, migrations), "utf8"));
	const prepare = (sql: string, values: SQLInputValue[] = []) => ({
		bind: (...values: SQLInputValue[]) => prepare(sql, values),
		all: async () => ({ results: sqlite.prepare(sql).all(...values) }),
		first: async () => sqlite.prepare(sql).get(...values) ?? null,
		run: async () => sqlite.prepare(sql).run(...values),
	});
	const cache = new Map<string, string>();
	const images = new Map<string, Uint8Array>();
	const env = {
		DB: {
			prepare,
			batch: async (all: ReturnType<typeof prepare>[]) => {
				for (const statement of all) await statement.run();
			},
		},
		CACHE: {
			get: async (key: string) => JSON.parse(cache.get(key) ?? "null"),
			put: async (key: string, value: string) => void cache.set(key, value),
		},
		PICTURES: {
			put: async (key: string, value: Uint8Array) =>
				void images.set(key, value),
			delete: async (key: string) => void images.delete(key),
		},
	} as unknown as Storage;
	return { env, cache, images, sqlite };
}
