/** How many people use the app. It reports once a day and sends no ID: it remembers itself on which day it was counted last. */

export interface Count {
	/** YYYY-MM-DD, or YYYY-MM for a month, in UTC. */
	day: string;
	count: number;
}

/** Only those with someone, oldest first. */
export interface Activity {
	days: Count[];
	months: Count[];
}

/** The day the app was counted last, null if it never was, or undefined if this isn't from the app. */
export function parseLast(value: any): string | null | undefined {
	const last = value?.last;
	if (last === null) return null;
	return typeof last === "string" && /^\d{4}-\d\d-\d\d$/.test(last)
		? last
		: undefined;
}

export const DAYS = 30;
export const MONTHS = 12;

/** The last days or months until `now`, also those without anyone. */
export function fill(
	counts: Count[],
	unit: "day" | "month",
	length: number,
	now: number,
): Count[] {
	const known = new Map(counts.map(({ day, count }) => [day, count]));
	const today = new Date(now);
	const [year, month, date] = [
		today.getUTCFullYear(),
		today.getUTCMonth(),
		today.getUTCDate(),
	];
	return Array.from({ length }, (_, index) => {
		const ago = length - 1 - index;
		const day =
			unit === "day"
				? new Date(Date.UTC(year, month, date - ago)).toISOString().slice(0, 10)
				: new Date(Date.UTC(year, month - ago, 1)).toISOString().slice(0, 7);
		return { day, count: known.get(day) ?? 0 };
	});
}
