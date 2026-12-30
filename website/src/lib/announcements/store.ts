/** The announcements in D1, with what the app needs of them in KV. */

import { statusOf } from "../input";
import type {
	Announcement,
	AnnouncementInput,
	PublicAnnouncement,
} from "./model";

/** The parts of the Worker's environment that are used here. */
export interface Storage {
	DB: D1Database;
	CACHE: KVNamespace;
}

const CACHED = "announcements:enabled";

type Row = Omit<Announcement, "enabled"> & { enabled: number };

const fromRow = (row: Row): Announcement => ({
	...row,
	enabled: row.enabled === 1,
});

/** Newest first. */
export async function list(env: Storage): Promise<Announcement[]> {
	const { results } = await env.DB.prepare(
		"select * from announcement order by createdAt desc, id",
	).all<Row>();
	return results.map(fromRow);
}

/** In the order of `?2` and after in the queries below. */
const values = (input: AnnouncementInput) => [
	input.level,
	input.title,
	input.message,
	input.url,
	input.enabled ? 1 : 0,
	input.startsAt,
	input.endsAt,
];

export async function create(
	env: Storage,
	input: AnnouncementInput,
	now: number,
): Promise<string> {
	const id = crypto.randomUUID();
	await env.DB.prepare(
		`insert into announcement (id, level, title, message, url, enabled, startsAt, endsAt, createdAt, updatedAt)
		values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)`,
	)
		.bind(id, ...values(input), now)
		.run();
	await refresh(env);
	return id;
}

/** Returns whether there is such an announcement. */
export async function update(
	env: Storage,
	id: string,
	input: AnnouncementInput,
	now: number,
): Promise<boolean> {
	const changed = await env.DB.prepare(
		`update announcement set level = ?2, title = ?3, message = ?4, url = ?5, enabled = ?6,
		startsAt = ?7, endsAt = ?8, updatedAt = ?9 where id = ?1 returning id`,
	)
		.bind(id, ...values(input), now)
		.first();
	if (changed) await refresh(env);
	return changed !== null;
}

export async function remove(env: Storage, id: string): Promise<boolean> {
	const removed = await env.DB.prepare(
		"delete from announcement where id = ?1 returning id",
	)
		.bind(id)
		.first();
	if (removed) await refresh(env);
	return removed !== null;
}

/** Puts what is turned on into the cache. Its dates are checked when it is read. */
async function refresh(env: Storage): Promise<Announcement[]> {
	const { results } = await env.DB.prepare(
		"select * from announcement where enabled = 1 order by createdAt desc, id",
	).all<Row>();
	const announcements = results.map(fromRow);
	await env.CACHE.put(CACHED, JSON.stringify(announcements), {
		// Repairs itself if two changes at once left the older one here.
		expirationTtl: 60 * 60,
	});
	return announcements;
}

/** What the app shows now, newest first. */
export async function active(
	env: Storage,
	now: number,
): Promise<PublicAnnouncement[]> {
	const announcements =
		(await env.CACHE.get<Announcement[]>(CACHED, "json")) ??
		(await refresh(env));
	return announcements
		.filter((announcement) => statusOf(announcement, now) === "active")
		.map(({ id, level, title, message, url, endsAt }) => ({
			id,
			level,
			title,
			message,
			url,
			ends_at: endsAt,
		}));
}
