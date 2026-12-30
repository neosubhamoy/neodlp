/** The numbers of active users in D1. Only sums, nothing about anyone. */

import { type Activity, type Count, DAYS, MONTHS } from "./model";

const DAY = 24 * 60 * 60 * 1000;

const iso = (time: number, length: number) =>
	new Date(time).toISOString().slice(0, length);

/** Counts an app, which was counted `last` on that day, and returns the present day. */
export async function count(
	db: D1Database,
	last: string | null,
	now: number,
): Promise<string> {
	const [day, month] = [iso(now, 10), iso(now, 7)];
	// The app doesn't ask twice a day, unless its clock is wrong.
	if (last === day) return day;
	const work = [
		db
			.prepare(
				"insert into activeDay (day, count) values (?1, 1) on conflict do update set count = count + 1",
			)
			.bind(day),
	];
	if (last?.slice(0, 7) !== month)
		work.push(
			db
				.prepare(
					"insert into activeMonth (month, count) values (?1, 1) on conflict do update set count = count + 1",
				)
				.bind(month),
		);
	await db.batch(work);
	return day;
}

export async function activity(db: D1Database, now: number): Promise<Activity> {
	const [days, months] = await Promise.all([
		db
			.prepare("select day, count from activeDay where day > ?1 order by day")
			.bind(iso(now - DAYS * DAY, 10))
			.all<Count>(),
		db
			.prepare(
				`select month as day, count from activeMonth order by month desc limit ${MONTHS}`,
			)
			.all<Count>(),
	]);
	return { days: days.results, months: months.results.reverse() };
}
