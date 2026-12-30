import { expect, test } from "vitest";
import { fakes } from "../testing";
import { fill, parseLast } from "./model";
import { activity, count } from "./store";

const NOON = Date.UTC(2026, 11, 30, 12);
const MINUTE = 60 * 1000;
const DAY = 24 * 60 * MINUTE;

test("an app counts once per day and month, however often it asks", async () => {
	const { env } = fakes();
	let last: string | null = null;
	for (const time of [NOON, NOON + 10 * MINUTE, NOON + DAY, NOON + 2 * DAY])
		last = await count(env.DB, last, time);
	expect(last).toBe("2027-01-01");
	await count(env.DB, null, NOON + DAY);
	const { days, months } = await activity(env.DB, NOON + 2 * DAY);
	expect(days).toEqual([
		{ day: "2026-12-30", count: 1 },
		{ day: "2026-12-31", count: 2 },
		{ day: "2027-01-01", count: 1 },
	]);
	expect(months).toEqual([
		{ day: "2026-12", count: 2 },
		{ day: "2027-01", count: 1 },
	]);
});

test("only what the app sends is accepted", () => {
	expect(parseLast({ last: null })).toBeNull();
	expect(parseLast({ last: "2026-12-30" })).toBe("2026-12-30");
	for (const bad of [null, {}, [], { last: 5 }, { last: "2026-12-30x" }, "a"])
		expect(parseLast(bad)).toBeUndefined();
});

test("days and months without anyone are filled in", () => {
	const now = Date.UTC(2027, 0, 31, 23);
	const days = fill([{ day: "2027-01-30", count: 4 }], "day", 3, now);
	expect(days).toEqual([
		{ day: "2027-01-29", count: 0 },
		{ day: "2027-01-30", count: 4 },
		{ day: "2027-01-31", count: 0 },
	]);
	const months = fill([], "month", 3, now).map(({ day }) => day);
	expect(months).toEqual(["2026-11", "2026-12", "2027-01"]);
});
