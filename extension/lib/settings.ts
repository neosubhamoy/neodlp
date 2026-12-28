import type { Settings } from "@/types/index";

export const ALL_SITES = { origins: ["<all_urls>"] };

export const defaultSettings: Settings = { theme: "system", detect: false };

export async function loadSettings(): Promise<Settings> {
	const { settings } = await browser.storage.local.get("settings");
	return { ...defaultSettings, ...(settings as Partial<Settings>) };
}

export async function saveSettings(change: Partial<Settings>) {
	const settings = { ...(await loadSettings()), ...change };
	await browser.storage.local.set({ settings });
	return settings;
}

/** Both the user's choice and the browser's permission, which can be withdrawn elsewhere. */
export async function isDetecting() {
	const [settings, allowed] = await Promise.all([
		loadSettings(),
		browser.permissions.contains(ALL_SITES),
	]);
	return settings.detect && allowed;
}
