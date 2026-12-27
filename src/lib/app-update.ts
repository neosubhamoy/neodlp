export interface System {
	/** As named by the OS plugin. */
	platform: string;
	arch: string;
	version: string;
}

/** `12.0.1` as numbers that can be compared, or nothing if it isn't a version. */
function numbers(version: unknown): number[] | null {
	if (typeof version !== "string" || !/^\d+(\.\d+)*$/.test(version))
		return null;
	return version.split(".").map(Number);
}

/**
 * Whether the system is new enough for an update. `manifest` is `latest-v2.json`: Tauri's format plus
 * `requirements`, the lowest version of each system, such as
 * `{"darwin": "11.0", "darwin-aarch64": "12.0"}`. The one for a processor counts first.
 * If in doubt it isn't: an app that no longer starts can't update itself out of it.
 */
export function suitsSystem(
	manifest: Record<string, unknown>,
	system: System,
): boolean {
	const requirements = (manifest.requirements ?? {}) as Record<string, unknown>;
	const os = system.platform === "macos" ? "darwin" : system.platform;
	const name = [`${os}-${system.arch}`, os].find(
		(name) => name in requirements,
	);
	if (!name) return true;
	const lowest = numbers(requirements[name]);
	const actual = numbers(system.version);
	if (!lowest || !actual) return false;
	for (let i = 0; i < Math.max(lowest.length, actual.length); i++) {
		const difference = (actual[i] ?? 0) - (lowest[i] ?? 0);
		if (difference !== 0) return difference > 0;
	}
	return true;
}
