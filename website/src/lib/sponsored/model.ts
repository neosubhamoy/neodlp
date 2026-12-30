/** What sponsored content is made of. Shared by the API and the dashboard. */

import { InvalidInput, link, text, type Validity, validity } from "../input";

/** The places in the app, by the kind of placement that fits there. */
export const SLOTS = {
	banner: { downloader: "Downloader" },
	card: { proxy: "Settings > Network", mcp: "Settings > MCP" },
} as const;

export type Kind = keyof typeof SLOTS;
export type Slot = "downloader" | "proxy" | "mcp";
export type EventName = "impression" | "click";

export const MAX_TITLE = 60;
export const MAX_DESCRIPTION = 140;
export const MAX_IMAGE_BYTES = 1024 * 1024;

/** What the dashboard sends. */
export interface PlacementInput extends Validity {
	kind: Kind;
	slots: Slot[];
	title: string;
	description: string;
	url: string;
}

export interface Placement extends PlacementInput {
	id: string;
	/** The name of the picture in the bucket. */
	image: string;
	createdAt: number;
	updatedAt: number;
}

export interface PlacementWithTotals extends Placement {
	impressions: number;
	clicks: number;
}

export interface DayStat {
	placementId: string;
	day: string;
	impressions: number;
	clicks: number;
}

/** What the app gets. */
export interface PublicPlacement {
	id: string;
	kind: Kind;
	slots: Slot[];
	title: string;
	description: string;
	url: string;
	image: string;
	ends_at: number | null;
}

/** Throws `InvalidInput` with a message for the user. */
export function parsePlacement(input: unknown): PlacementInput {
	if (typeof input !== "object" || input === null)
		throw new InvalidInput("The placement can't be read");
	const value = input as Record<string, unknown>;
	const kind = value.kind;
	if (kind !== "card" && kind !== "banner")
		throw new InvalidInput("Choose a card or a banner");
	const known = Object.keys(SLOTS[kind]);
	const slots = Array.isArray(value.slots) ? [...new Set(value.slots)] : [];
	if (!slots.length) throw new InvalidInput("Choose where it is shown");
	if (!slots.every((slot) => known.includes(slot)))
		throw new InvalidInput(`A ${kind} can't be shown there`);
	const title = text(value.title, "The title", MAX_TITLE);
	const description = text(
		value.description,
		"The description",
		MAX_DESCRIPTION,
	);
	return {
		kind,
		slots: slots as Slot[],
		title,
		description,
		url: link(value.url),
		...validity(value),
	};
}

/** What the app understands, by its first bytes. */
export function imageType(bytes: Uint8Array): "png" | "jpeg" | "webp" | null {
	const at = (offset: number, ...expected: number[]) =>
		expected.every((byte, index) => bytes[offset + index] === byte);
	if (at(0, 0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a)) return "png";
	if (at(0, 0xff, 0xd8, 0xff)) return "jpeg";
	if (at(0, 0x52, 0x49, 0x46, 0x46) && at(8, 0x57, 0x45, 0x42, 0x50))
		return "webp";
	return null;
}

const IDS = /^[0-9a-f-]{36}$/;

export function parseEvent(
	input: unknown,
): { id: string; slot: Slot; event: EventName } | null {
	const { id, slot, event } = (input ?? {}) as Record<string, unknown>;
	const slots = Object.values(SLOTS).flatMap((slots) => Object.keys(slots));
	if (typeof id !== "string" || !IDS.test(id)) return null;
	if (typeof slot !== "string" || !slots.includes(slot)) return null;
	if (event !== "impression" && event !== "click") return null;
	return { id, slot: slot as Slot, event };
}
