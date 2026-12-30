import { beforeEach, describe, expect, it } from "vitest";
import { fakes } from "../testing";
import { type AnnouncementInput, parseAnnouncement } from "./model";
import { active, create, list, remove, type Storage, update } from "./store";

const NOW = Date.UTC(2027, 0, 10, 12);
const notice: AnnouncementInput = {
	level: "info",
	title: "NeoDLP 1.1",
	message: "It is out",
	url: "https://example.com/",
	enabled: true,
	startsAt: null,
	endsAt: null,
};

describe("what the dashboard sends", () => {
	it("is cleaned up, and the link is optional", () => {
		expect(
			parseAnnouncement({ ...notice, title: "  NeoDLP \n 1.1 ", url: " " }),
		).toEqual({ ...notice, url: null });
		expect(parseAnnouncement(notice)).toEqual(notice);
	});

	it.each([
		[{ level: "toString" }, "Choose a type"],
		[{ title: " " }, "The title is missing"],
		[
			{ message: "a".repeat(301) },
			"The message can have 300 characters at most",
		],
		[{ url: "http://example.com" }, "The link must start with https://"],
		[{ url: "javascript:alert(1)" }, "The link must start with https://"],
		[{ startsAt: 2, endsAt: 1 }, "The end must be after the start"],
	])("is refused with %o", (change, message) => {
		expect(() => parseAnnouncement({ ...notice, ...change })).toThrow(message);
	});
});

describe("announcements", () => {
	let env: Storage;
	beforeEach(() => {
		env = fakes().env;
	});

	it("reach the app without what is only for the dashboard", async () => {
		const id = await create(env, { ...notice, endsAt: NOW + 5 }, NOW);
		expect(await active(env, NOW)).toEqual([
			{
				id,
				level: "info",
				title: "NeoDLP 1.1",
				message: "It is out",
				url: "https://example.com/",
				ends_at: NOW + 5,
			},
		]);
		expect(await active(env, NOW + 5)).toEqual([]);
	});

	it("are only shown while they are turned on and valid", async () => {
		await create(env, { ...notice, startsAt: NOW + 5 }, NOW);
		await create(env, { ...notice, enabled: false }, NOW);
		expect(await active(env, NOW)).toEqual([]);
		expect(await active(env, NOW + 5)).toHaveLength(1);
		expect(await list(env)).toHaveLength(2);
	});

	it("change at once, also for the app", async () => {
		const id = await create(env, notice, NOW);
		await create(env, { ...notice, title: "Newer" }, NOW + 1);
		expect((await active(env, NOW)).map((it) => it.title)).toEqual([
			"Newer",
			"NeoDLP 1.1",
		]);
		expect(await update(env, id, { ...notice, title: "New" }, NOW)).toBe(true);
		expect((await active(env, NOW))[1].title).toBe("New");
		expect(await remove(env, id)).toBe(true);
		expect(await active(env, NOW)).toHaveLength(1);
	});

	it("that are gone can't be changed", async () => {
		expect(await update(env, "gone", notice, NOW)).toBe(false);
		expect(await remove(env, "gone")).toBe(false);
	});
});
