import { describe, expect, it } from "vitest";
import { suitsSystem } from "./app-update";

const manifest = (requirements?: unknown) => ({
	version: "1.0.0",
	platforms: {},
	requirements,
});

const windows = (version: string) => ({
	platform: "windows",
	arch: "x86_64",
	version,
});

const mac = (version: string, arch = "x86_64") => ({
	platform: "macos",
	arch,
	version,
});

describe("suitsSystem", () => {
	const usual = manifest({
		windows: "10.0.17763",
		darwin: "11.0",
		"darwin-aarch64": "12.0",
	});

	it("leaves older systems alone", () => {
		expect(suitsSystem(usual, windows("10.0.17763"))).toBe(true);
		expect(suitsSystem(usual, windows("10.0.26100"))).toBe(true);
		expect(suitsSystem(usual, windows("10.0.9200"))).toBe(false);
		expect(suitsSystem(usual, windows("6.3.9600"))).toBe(false);
		expect(suitsSystem(usual, mac("11"))).toBe(true);
		expect(suitsSystem(usual, mac("15.1.2"))).toBe(true);
		expect(suitsSystem(usual, mac("10.15.7"))).toBe(false);
	});

	it("lets a processor need a newer system", () => {
		expect(suitsSystem(usual, mac("12.0", "aarch64"))).toBe(true);
		expect(suitsSystem(usual, mac("11.7.10", "aarch64"))).toBe(false);
	});

	it("allows systems nothing is said about", () => {
		const linux = { platform: "linux", arch: "x86_64", version: "rolling" };
		expect(suitsSystem(usual, linux)).toBe(true);
		expect(suitsSystem(manifest(), windows("6.1"))).toBe(true);
	});

	it("refuses if in doubt", () => {
		expect(suitsSystem(usual, windows("Unknown"))).toBe(false);
		expect(suitsSystem(usual, windows(""))).toBe(false);
		for (const wrong of ["Windows 10", "", 10, null]) {
			const typo = manifest({ windows: wrong });
			expect(suitsSystem(typo, windows("10.0.26100"))).toBe(false);
		}
	});
});

describe("the updater's configuration", () => {
	it("only asks for the manifest with requirements", async () => {
		const { default: config } = await import("../../src-tauri/tauri.conf.json");
		expect(config.plugins.updater.endpoints).toEqual([
			"https://github.com/neosubhamoy/neodlp/releases/latest/download/latest-v2.json",
		]);
	});
});
