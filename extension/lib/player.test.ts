import { describe, expect, it } from "vitest";
import {
	buttonPlace,
	fileUrl,
	mainPlayer,
	playerBox,
	type PlayerFacts,
} from "@/lib/player";

const view = { width: 1000, height: 800 };

const player = (facts: Partial<PlayerFacts> = {}): PlayerFacts => ({
	kind: "video",
	left: 100,
	top: 100,
	right: 740,
	bottom: 460,
	shown: true,
	controls: false,
	muted: false,
	loop: false,
	...facts,
});

describe("mainPlayer", () => {
	it("takes the biggest one", () => {
		const small = player({ right: 400, bottom: 270 });
		expect(mainPlayer([small, player()], view)).toBe(1);
		expect(mainPlayer([], view)).toBe(-1);
	});

	it.each([
		["hidden", { shown: false }],
		["tiny", { right: 180, bottom: 160 }],
		["a moving background", { loop: true, muted: true }],
		["mostly scrolled away", { top: -300, bottom: 60 }],
		["without a size", { right: 100, bottom: 100 }],
		["an audio player without controls", { kind: "audio" as const }],
	])("leaves out what is %s", (_, facts) => {
		expect(mainPlayer([player(facts)], view)).toBe(-1);
	});

	it("takes audio players and looped videos that the user controls", () => {
		const audio = player({ kind: "audio", bottom: 154, controls: true });
		expect(mainPlayer([audio], view)).toBe(0);
		const loop = player({ loop: true, muted: true, controls: true });
		expect(mainPlayer([loop], view)).toBe(0);
	});
});

describe("buttonPlace", () => {
	it("is at the bottom right, above the controls", () => {
		expect(buttonPlace(player(), view)).toEqual({ right: 272, bottom: 404 });
	});

	it("stays on the screen", () => {
		const large = player({ right: 1200, bottom: 900 });
		expect(buttonPlace(large, view)).toEqual({ right: 12, bottom: 64 });
	});

	it("is above an audio player", () => {
		const audio = player({ kind: "audio", bottom: 154, controls: true });
		expect(buttonPlace(audio, view)).toEqual({ right: 260, bottom: 706 });
	});
});

it("finds the player whose video waits outside of it", () => {
	const frame = { left: 16, top: 68, right: 895, bottom: 727 };
	const above = { left: 16, top: -591, right: 895, bottom: 68 };
	expect(playerBox(above, [frame])).toBe(frame);
	// It has started, or it is only a part of something bigger.
	expect(playerBox(frame, [frame])).toBe(frame);
	const list = { left: 0, top: 68, right: 895, bottom: 900 };
	expect(playerBox(above, [list])).toBe(above);
	expect(playerBox(above, [])).toBe(above);
});

it("only uses the address of a file", () => {
	expect(fileUrl("https://x/a.mp4")).toBe("https://x/a.mp4");
	expect(fileUrl("blob:https://x/1")).toBeNull();
	expect(fileUrl("")).toBeNull();
});
