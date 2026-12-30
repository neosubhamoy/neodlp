import { describe, expect, it } from "vitest";
import { InvalidInput, statusOf } from "../input";
import { imageType, parseEvent, parsePlacement } from "./model";

const card = {
	kind: "card",
	slots: ["proxy", "mcp"],
	title: "  Acme \n Proxy ",
	description: "Fast",
	url: "https://example.com",
	enabled: true,
	startsAt: null,
	endsAt: null,
};

describe("parsePlacement", () => {
	it("cleans up what was typed", () => {
		const parsed = parsePlacement({ ...card, slots: ["mcp", "mcp"], more: 1 });
		expect(parsed).toEqual({
			...card,
			slots: ["mcp"],
			title: "Acme Proxy",
			url: "https://example.com/",
		});
	});

	it.each([
		[{ kind: "popup" }, "card or a banner"],
		[{ slots: [] }, "where it is shown"],
		[{ slots: ["downloader"] }, "can't be shown there"],
		[{ kind: "banner" }, "can't be shown there"],
		[{ title: " " }, "title is missing"],
		[{ title: "x".repeat(61) }, "60 characters"],
		[{ description: 5 }, "description is missing"],
		[{ url: "http://example.com" }, "https://"],
		[{ url: "javascript:alert(1)" }, "https://"],
		[{ url: "example.com" }, "https://"],
		[{ startsAt: "soon" }, "dates"],
		[{ endsAt: undefined }, "dates"],
		[{ startsAt: 5, endsAt: 5 }, "after the start"],
	])("refuses %o", (change, message) => {
		const parse = () => parsePlacement({ ...card, ...change });
		expect(parse).toThrow(InvalidInput);
		expect(parse).toThrow(message);
	});
});

it("knows whether a placement is shown now", () => {
	const at = (startsAt: number | null, endsAt: number | null, enabled = true) =>
		statusOf({ enabled, startsAt, endsAt }, 100);
	expect(at(null, null)).toBe("active");
	expect(at(100, 101)).toBe("active");
	expect(at(101, null)).toBe("scheduled");
	expect(at(null, 100)).toBe("ended");
	expect(at(null, null, false)).toBe("off");
});

it("goes by the content of pictures", () => {
	const bytes = (text: string) => Uint8Array.from(text, (c) => c.charCodeAt(0));
	expect(imageType(bytes("\x89PNG\r\n\x1a\n..."))).toBe("png");
	expect(imageType(bytes("\xff\xd8\xff\xe0"))).toBe("jpeg");
	expect(imageType(bytes("RIFF1234WEBPVP8 "))).toBe("webp");
	expect(imageType(bytes("<svg onload=alert(1)>"))).toBeNull();
	expect(imageType(bytes(""))).toBeNull();
});

it("takes only events it knows", () => {
	const id = "123e4567-e89b-42d3-a456-426614174000";
	const event = { id, slot: "mcp", event: "click" };
	expect(parseEvent(event)).toEqual(event);
	expect(parseEvent({ ...event, id: "1' or 1=1" })).toBeNull();
	expect(parseEvent({ ...event, slot: "toString" })).toBeNull();
	expect(parseEvent({ ...event, event: "hover" })).toBeNull();
	expect(parseEvent(null)).toBeNull();
});
