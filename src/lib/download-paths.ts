import { config } from "@/config";

/**
 * The folder for unfinished downloads, as parts to join. On Linux `/tmp` is often in memory and too
 * small for a video, and Flatpak's doesn't last. The backend moves files there that are still in the
 * old folder (`set_download_paths`).
 */
export function tempDownloadPath(
	platform: string,
	dirs: { download: string; temp: string },
): string[] {
	return platform === "linux"
		? [dirs.download, config.appName, ".tempdownloads"]
		: [dirs.temp, config.appPkgName, "downloads"];
}
