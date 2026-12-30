/** The placements and their numbers in D1, with what the app needs of them in KV. */

import { statusOf } from "../input";
import {
	type DayStat,
	type EventName,
	type Placement,
	type PlacementInput,
	type PlacementWithTotals,
	type PublicPlacement,
	type Slot,
} from "./model";

/** The parts of the Worker's environment that are used here. */
export interface Storage {
	DB: D1Database;
	CACHE: KVNamespace;
	PICTURES: R2Bucket;
}

const CACHED = "sponsored:enabled";
const DAY = 24 * 60 * 60 * 1000;

const dayOf = (time: number) => new Date(time).toISOString().slice(0, 10);

type Row = Omit<Placement, "slots" | "enabled"> & {
	slots: string;
	enabled: number;
};

function fromRow<T extends Row>(row: T) {
	return {
		...row,
		slots: JSON.parse(row.slots) as Slot[],
		enabled: row.enabled === 1,
	};
}

/** Newest first. */
export async function list(env: Storage): Promise<PlacementWithTotals[]> {
	const { results } = await env.DB.prepare(
		`select p.*, coalesce(sum(s.impressions), 0) as impressions, coalesce(sum(s.clicks), 0) as clicks
		from placement p left join placementStat s on s.placementId = p.id
		group by p.id order by p.createdAt desc, p.id`,
	).all<Row & { impressions: number; clicks: number }>();
	return results.map(fromRow);
}

/** One row per placement and day with numbers, for the last `days` days. */
export async function daily(
	env: Storage,
	days: number,
	now: number,
): Promise<DayStat[]> {
	const { results } = await env.DB.prepare(
		`select placementId, day, sum(impressions) as impressions, sum(clicks) as clicks
		from placementStat where day > ?1 group by placementId, day order by day`,
	)
		.bind(dayOf(now - days * DAY))
		.all<DayStat>();
	return results;
}

async function find(env: Storage, id: string): Promise<Placement | null> {
	const row = await env.DB.prepare("select * from placement where id = ?1")
		.bind(id)
		.first<Row>();
	return row && fromRow(row);
}

export interface Picture {
	bytes: Uint8Array;
	type: string;
}

async function savePicture(env: Storage, picture: Picture): Promise<string> {
	// Never the name of an earlier one: pictures are cached for good.
	const name = `${crypto.randomUUID()}.${picture.type}`;
	await env.PICTURES.put(name, picture.bytes, {
		httpMetadata: { contentType: `image/${picture.type}` },
	});
	return name;
}

export async function create(
	env: Storage,
	input: PlacementInput,
	picture: Picture,
	now: number,
): Promise<string> {
	const id = crypto.randomUUID();
	const image = await savePicture(env, picture);
	try {
		await env.DB.prepare(
			`insert into placement (id, kind, slots, title, description, url, image, enabled, startsAt, endsAt, createdAt, updatedAt)
			values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)`,
		)
			.bind(
				id,
				input.kind,
				JSON.stringify(input.slots),
				input.title,
				input.description,
				input.url,
				image,
				input.enabled ? 1 : 0,
				input.startsAt,
				input.endsAt,
				now,
			)
			.run();
	} catch (error) {
		await env.PICTURES.delete(image);
		throw error;
	}
	await refresh(env);
	return id;
}

/** Without a `picture` the present one stays. Returns whether there is such a placement. */
export async function update(
	env: Storage,
	id: string,
	input: PlacementInput,
	picture: Picture | null,
	now: number,
): Promise<boolean> {
	const before = await find(env, id);
	if (!before) return false;
	const image = picture ? await savePicture(env, picture) : before.image;
	await env.DB.prepare(
		`update placement set kind = ?2, slots = ?3, title = ?4, description = ?5, url = ?6, image = ?7,
		enabled = ?8, startsAt = ?9, endsAt = ?10, updatedAt = ?11 where id = ?1`,
	)
		.bind(
			id,
			input.kind,
			JSON.stringify(input.slots),
			input.title,
			input.description,
			input.url,
			image,
			input.enabled ? 1 : 0,
			input.startsAt,
			input.endsAt,
			now,
		)
		.run();
	await refresh(env);
	if (image !== before.image) await env.PICTURES.delete(before.image);
	return true;
}

/** Also deletes its numbers. */
export async function remove(env: Storage, id: string): Promise<boolean> {
	const before = await find(env, id);
	if (!before) return false;
	await env.DB.batch([
		env.DB.prepare("delete from placementStat where placementId = ?1").bind(id),
		env.DB.prepare("delete from placement where id = ?1").bind(id),
	]);
	await refresh(env);
	await env.PICTURES.delete(before.image);
	return true;
}

/** Puts what is turned on into the cache. Its dates are checked when it is read. */
async function refresh(env: Storage): Promise<Placement[]> {
	const { results } = await env.DB.prepare(
		"select * from placement where enabled = 1 order by createdAt desc, id",
	).all<Row>();
	const placements = results.map(fromRow);
	await env.CACHE.put(CACHED, JSON.stringify(placements), {
		// Repairs itself if two changes at once left the older one here.
		expirationTtl: 60 * 60,
	});
	return placements;
}

/** What the app may show now. `images` is the address of the pictures. */
export async function active(
	env: Storage,
	images: string,
	now: number,
): Promise<PublicPlacement[]> {
	const placements =
		(await env.CACHE.get<Placement[]>(CACHED, "json")) ?? (await refresh(env));
	return placements
		.filter((placement) => statusOf(placement, now) === "active")
		.map(({ id, kind, slots, title, description, url, image, endsAt }) => ({
			id,
			kind,
			slots,
			title,
			description,
			url,
			image: `${images}/${image}`,
			ends_at: endsAt,
		}));
}

/** Counts only what can really have been shown. */
export async function count(
	env: Storage,
	{ id, slot, event }: { id: string; slot: Slot; event: EventName },
	now: number,
): Promise<void> {
	const clicked = event === "click" ? 1 : 0;
	await env.DB.prepare(
		`insert into placementStat (placementId, day, slot, impressions, clicks)
		select id, ?2, ?3, ?4, ?5 from placement
		where id = ?1 and enabled = 1 and exists (select 1 from json_each(slots) where value = ?3)
			and coalesce(startsAt, 0) <= ?6 and coalesce(endsAt, ?6 + 1) > ?6
		on conflict do update set impressions = impressions + excluded.impressions, clicks = clicks + excluded.clicks`,
	)
		.bind(id, dayOf(now), slot, 1 - clicked, clicked, now)
		.run();
}
