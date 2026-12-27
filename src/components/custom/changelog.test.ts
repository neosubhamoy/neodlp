import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Changelog } from "./changelog";

const render = (text?: string) =>
	renderToStaticMarkup(createElement(Changelog, { text }));

describe("Changelog", () => {
	it("shows the release's Markdown", () => {
		const html = render(
			"### New\n\n- **Faster** `yt-dlp`\n\n| A | B |\n| - | - |\n| 1 | 2 |",
		);
		expect(html).toMatch(/<h3[^>]*>New<\/h3>/);
		expect(html).toMatch(/<li[^>]*><strong>Faster<\/strong> <code/);
		expect(html).toMatch(/<td[^>]*>2<\/td>/);
	});

	it("opens links in the browser, not in the app", () => {
		const html = render("[Site](https://neodlp.neosubhamoy.com)");
		expect(html).toContain('href="https://neodlp.neosubhamoy.com"');
		expect(html).toContain('target="_blank"');
	});

	it("runs and loads nothing from the text", () => {
		const html = render(
			"<script>x()</script>\n\n![a](https://x.example/a.png)\n\n[b](javascript:x)",
		);
		expect(html).not.toMatch(/<script|<img|javascript:/);
	});

	it("says so if a release has no changelog", () => {
		for (const text of [undefined, "", " \n"]) {
			expect(render(text)).toContain("no changelog");
		}
	});
});
