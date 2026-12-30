import { beforeEach, describe, expect, it } from "vitest";
import { fakes } from "../testing";
import type { PlacementInput } from "./model";
import {
	active,
	count,
	create,
	daily,
	list,
	remove,
	type Storage,
	update,
} from "./store";

const NOW = Date.UTC(2027, 0, 10, 12);
const DAY = 24 * 60 * 60 * 1000;

const banner: PlacementInput = {
	kind: "banner",
	slots: ["downloader"],
	title: "Acme",
	description: "Fast",
	url: "https://example.com/",
	enabled: true,
	startsAt: null,
	endsAt: null,
};
const picture = { bytes: new Uint8Array([1]), type: "webp" };

let fake: ReturnType<typeof fakes>;
let env: Storage;
beforeEach(() => {
	fake = fakes();
	env = fake.env;
});

const shown = async (now = NOW) =>
	(await active(env, "https://site/images", now)).map((it) => it.title);

describe("what the app gets", () => {
	it("has only what it needs", async () => {
		const id = await create(env, { ...banner, endsAt: NOW + 5 }, picture, NOW);
		const [placement, ...others] = await active(env, "https://site/i", NOW);
		expect(others).toEqual([]);
		const { enabled, startsAt, endsAt, ...rest } = banner;
		expect(placement).toEqual({
			...rest,
			id,
			ends_at: NOW + 5,
			image: expect.stringMatching(/^https:\/\/site\/i\/[0-9a-f-]{36}\.webp$/),
		});
	});

	it("follows the dates without a change", async () => {
		await create(
			env,
			{ ...banner, startsAt: NOW + 10, endsAt: NOW + 20 },
			picture,
			NOW,
		);
		expect(await shown(NOW)).toEqual([]);
		expect(await shown(NOW + 10)).toEqual(["Acme"]);
		expect(await shown(NOW + 20)).toEqual([]);
	});

	it("changes at once, and is read again when the cache is empty", async () => {
		const id = await create(env, banner, picture, NOW);
		await update(env, id, { ...banner, title: "New" }, null, NOW);
		expect(await shown()).toEqual(["New"]);
		fake.cache.clear();
		expect(await shown()).toEqual(["New"]);
		await update(env, id, { ...banner, enabled: false }, null, NOW);
		expect(await shown()).toEqual([]);
	});
});

describe("pictures", () => {
	it("are replaced under a new name and deleted with the placement", async () => {
		const id = await create(env, banner, picture, NOW);
		const [before] = fake.images.keys();
		await update(env, id, banner, null, NOW);
		expect([...fake.images.keys()]).toEqual([before]);
		await update(env, id, banner, { ...picture, type: "png" }, NOW);
		const [after, ...others] = fake.images.keys();
		expect(after).toMatch(/\.png$/);
		expect(others).toEqual([]);
		expect(await remove(env, id)).toBe(true);
		expect(fake.images.size).toBe(0);
	});

	it("don't stay if the placement can't be saved", async () => {
		const broken = { ...banner, kind: "popup" } as unknown as PlacementInput;
		await expect(create(env, broken, picture, NOW)).rejects.toThrow();
		expect(fake.images.size).toBe(0);
	});
});

describe("numbers", () => {
	const see = (id: string, event: "impression" | "click", now = NOW) =>
		count(env, { id, slot: "downloader", event }, now);

	it("are added up per day", async () => {
		const id = await create(env, banner, picture, NOW);
		await see(id, "impression", NOW - DAY);
		await see(id, "impression");
		await see(id, "impression");
		await see(id, "click");
		expect(await list(env)).toMatchObject([{ id, impressions: 3, clicks: 1 }]);
		expect(await daily(env, 30, NOW)).toEqual([
			{ placementId: id, day: "2027-01-09", impressions: 1, clicks: 0 },
			{ placementId: id, day: "2027-01-10", impressions: 2, clicks: 1 },
		]);
		expect(await daily(env, 1, NOW)).toHaveLength(1);
	});

	it("only count what can have been shown", async () => {
		const id = await create(env, banner, picture, NOW);
		await count(env, { id, slot: "mcp", event: "click" }, NOW);
		await see("123e4567-e89b-42d3-a456-426614174000", "click");
		await update(env, id, { ...banner, startsAt: NOW + 1 }, null, NOW);
		await see(id, "click");
		await update(env, id, { ...banner, endsAt: NOW }, null, NOW);
		await see(id, "click");
		await update(env, id, { ...banner, enabled: false }, null, NOW);
		await see(id, "click");
		expect(await daily(env, 30, NOW)).toEqual([]);
	});

	it("are deleted with the placement", async () => {
		const id = await create(env, banner, picture, NOW);
		await see(id, "click");
		await remove(env, id);
		expect([await list(env), await daily(env, 30, NOW)]).toEqual([[], []]);
		expect(await remove(env, id)).toBe(false);
		expect(await update(env, id, banner, null, NOW)).toBe(false);
	});
});
