import { describe, expect, it } from "vitest";
import { ownsFolder } from "./download-files";

const playlist = {
	download_id: "01ID",
	playlist_id: "p",
	playlist_indices: "1,2",
	custom_command: null,
};

describe("ownsFolder", () => {
	it("is true for the folder made for several playlist items", () => {
		expect(ownsFolder(playlist, "/downloads/List[01ID]")).toBe(true);
		expect(ownsFolder(playlist, "/downloads/List")).toBe(true);
		expect(ownsFolder({ ...playlist, custom_command: "" }, "/a/List")).toBe(
			true,
		);
	});

	it("is false for a single video or a single playlist item", () => {
		const folder = "/downloads/List[01ID]";
		expect(ownsFolder({ ...playlist, playlist_id: null }, folder)).toBe(false);
		expect(ownsFolder({ ...playlist, playlist_indices: null }, folder)).toBe(
			false,
		);
		expect(ownsFolder({ ...playlist, playlist_indices: "7" }, folder)).toBe(
			false,
		);
	});

	it("is false when a custom command may have put the files elsewhere", () => {
		const custom = { ...playlist, custom_command: "-o %(title)s.%(ext)s" };
		expect(ownsFolder(custom, "/home/me/Downloads")).toBe(false);
		expect(ownsFolder(custom, "C:\\Users\\me\\Downloads")).toBe(false);
		expect(ownsFolder(custom, "/downloads/List[01ID]/Season 1")).toBe(false);
		// The default output was kept, so the folder is this download's.
		expect(ownsFolder(custom, "/downloads/List[01ID]")).toBe(true);
		expect(ownsFolder(custom, "C:\\downloads\\List[01ID]")).toBe(true);
	});

	it("is false for the root of a drive", () => {
		expect(ownsFolder(playlist, "/")).toBe(false);
		expect(ownsFolder(playlist, "C:\\")).toBe(false);
		expect(ownsFolder(playlist, "C:")).toBe(false);
	});
});
