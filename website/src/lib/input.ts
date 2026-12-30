/** Checks what the dashboard sends, for placements and announcements alike. */

export class InvalidInput extends Error {}

export interface Validity {
	enabled: boolean;
	/** Milliseconds since 1970, or null for no limit. */
	startsAt: number | null;
	endsAt: number | null;
}

export type Status = "active" | "scheduled" | "ended" | "off";

export function statusOf(
	{ enabled, startsAt, endsAt }: Validity,
	now: number,
): Status {
	if (!enabled) return "off";
	if (endsAt !== null && endsAt <= now) return "ended";
	if (startsAt !== null && startsAt > now) return "scheduled";
	return "active";
}

export function text(value: unknown, name: string, max: number): string {
	const trimmed =
		typeof value === "string" ? value.replace(/\s+/g, " ").trim() : "";
	if (!trimmed) throw new InvalidInput(`${name} is missing`);
	if (trimmed.length > max)
		throw new InvalidInput(`${name} can have ${max} characters at most`);
	return trimmed;
}

export function link(value: unknown): string {
	const url = URL.parse(text(value, "The link", 2000));
	if (url?.protocol !== "https:")
		throw new InvalidInput("The link must start with https://");
	return url.href;
}

const isTime = (value: unknown): value is number | null =>
	value === null || (Number.isSafeInteger(value) && (value as number) >= 0);

export function validity(value: Record<string, unknown>): Validity {
	const { enabled, startsAt, endsAt } = value;
	if (!isTime(startsAt) || !isTime(endsAt))
		throw new InvalidInput("The dates can't be read");
	if (startsAt !== null && endsAt !== null && endsAt <= startsAt)
		throw new InvalidInput("The end must be after the start");
	return { enabled: enabled === true, startsAt, endsAt };
}
