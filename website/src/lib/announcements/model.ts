/** What announcements are made of. Shared by the API and the dashboard. */

import { InvalidInput, link, text, type Validity, validity } from "../input";

export const LEVELS = {
	info: "Info",
	success: "Success",
	warning: "Warning",
} as const;

export type Level = keyof typeof LEVELS;

export const MAX_TITLE = 60;
export const MAX_MESSAGE = 300;

/** What the dashboard sends. */
export interface AnnouncementInput extends Validity {
	level: Level;
	title: string;
	message: string;
	url: string | null;
}

export interface Announcement extends AnnouncementInput {
	id: string;
	createdAt: number;
	updatedAt: number;
}

/** What the app gets. */
export interface PublicAnnouncement {
	id: string;
	level: Level;
	title: string;
	message: string;
	url: string | null;
	ends_at: number | null;
}

/** Throws `InvalidInput` with a message for the user. */
export function parseAnnouncement(input: unknown): AnnouncementInput {
	if (typeof input !== "object" || input === null)
		throw new InvalidInput("The announcement can't be read");
	const value = input as Record<string, unknown>;
	const level = value.level;
	if (typeof level !== "string" || !Object.hasOwn(LEVELS, level))
		throw new InvalidInput("Choose a type");
	const url = typeof value.url === "string" ? value.url.trim() : "";
	return {
		level: level as Level,
		title: text(value.title, "The title", MAX_TITLE),
		message: text(value.message, "The message", MAX_MESSAGE),
		url: url ? link(url) : null,
		...validity(value),
	};
}
