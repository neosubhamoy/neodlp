import { describe, expect, it } from "vitest";
import { tempDownloadPath } from "./download-paths";

describe("tempDownloadPath", () => {
	const dirs = { download: "/home/me/Downloads", temp: "/tmp" };

	it("keeps unfinished downloads on the disk on Linux, also under Flatpak", () => {
		expect(tempDownloadPath("linux", dirs)).toEqual([
			"/home/me/Downloads",
			"NeoDLP",
			".tempdownloads",
		]);
	});

	it("uses the system's temporary folder elsewhere", () => {
		for (const platform of ["windows", "macos"]) {
			expect(tempDownloadPath(platform, dirs)).toEqual([
				"/tmp",
				"com.neosubhamoy.neodlp",
				"downloads",
			]);
		}
	});
});
