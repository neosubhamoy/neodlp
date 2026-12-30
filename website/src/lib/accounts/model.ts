/** What the dashboard's own accounts consist of, for the server and the dashboard. */

import { InvalidInput, text } from "../input";

/** Also in `scripts/admin.mjs`. */
export const MIN_PASSWORD = 12;

/** A login, or why it failed. */
export type Outcome = "success" | "password" | "code";

export interface Login {
	id: number;
	/** Milliseconds since 1970. */
	time: number;
	outcome: Outcome;
	ipAddress: string | null;
	userAgent: string | null;
}

export interface Session {
	id: string;
	/** Milliseconds since 1970. */
	since: number;
	ipAddress: string | null;
	userAgent: string | null;
	/** Whether it is the one that asks. */
	current: boolean;
}

export interface Account {
	id: string;
	name: string;
	email: string;
	twoFactorEnabled: boolean;
}

export interface AccountInList extends Account {
	createdAt: number;
	lastLogin: number | null;
}

export interface Profile {
	name: string;
	email: string;
}

export function parseProfile(value: any): Profile {
	const name = text(value?.name, "The name", 60);
	const email = text(value?.email, "The email", 200).toLowerCase();
	if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email))
		throw new InvalidInput("The email is not valid");
	return { name, email };
}

export function parsePassword(value: unknown): string {
	if (typeof value !== "string" || value.length < MIN_PASSWORD)
		throw new InvalidInput(
			`The password needs at least ${MIN_PASSWORD} characters`,
		);
	if (value.length > 128)
		throw new InvalidInput("The password can have 128 characters at most");
	return value;
}

const BROWSERS: [RegExp, string][] = [
	[/Edg\w*\//, "Edge"],
	[/OPR\//, "Opera"],
	[/Firefox\/|FxiOS\//, "Firefox"],
	[/Chrome\/|CriOS\//, "Chrome"],
	[/Safari\//, "Safari"],
];
const SYSTEMS: [RegExp, string][] = [
	[/Windows/, "Windows"],
	[/Android/, "Android"],
	[/iPhone|iPad/, "iOS"],
	[/Mac OS X/, "macOS"],
	[/Linux|X11/, "Linux"],
];

/** "Firefox on Linux" */
export function deviceOf(userAgent: string | null): string {
	const find = (names: [RegExp, string][]) =>
		names.find(([pattern]) => pattern.test(userAgent ?? ""))?.[1];
	const [browser, system] = [find(BROWSERS), find(SYSTEMS)];
	if (browser && system) return `${browser} on ${system}`;
	return browser ?? system ?? "Unknown device";
}
