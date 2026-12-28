import { BUTTON_HEIGHT } from "@/lib/player";
import type { Video, VideoFormat } from "@/types/index";

/** The page's own rules can't reach in here, and its scripts can't see it. */
const STYLE = `
:host { all: initial; }
* { box-sizing: border-box; }
.root { position: fixed; z-index: 2147483647; display: flex; font: 13px/1.4 system-ui, sans-serif;
	color: #fafafa; opacity: .85; transition: opacity .15s; }
.root:hover, .root:focus-within, .root.open, .root.busy { opacity: 1; }
button { font: inherit; color: inherit; background: none; border: 0; margin: 0; cursor: pointer; }
button:focus-visible { outline: 2px solid #8b8bff; outline-offset: -2px; }
.group { display: flex; height: ${BUTTON_HEIGHT}px; border-radius: 9px; overflow: hidden; background: #18181b;
	border: 1px solid #3f3f46; box-shadow: 0 2px 10px rgb(0 0 0 / .4); }
.group button { display: flex; align-items: center; gap: 7px; padding: 0 11px; font-weight: 500; }
.group button:hover { background: #27272a; }
.group .more { padding: 0 8px; border-left: 1px solid #3f3f46; }
svg { width: 16px; height: 16px; flex: none; fill: none; stroke: currentColor; stroke-width: 2;
	stroke-linecap: round; stroke-linejoin: round; }
.menu { position: absolute; right: 0; width: 290px; overflow-y: auto; overscroll-behavior: contain;
	padding: 5px; border-radius: 11px; background: #18181b; border: 1px solid #3f3f46;
	box-shadow: 0 6px 24px rgb(0 0 0 / .5); color-scheme: dark; }
.menu::-webkit-scrollbar { width: 6px; }
.menu::-webkit-scrollbar-track { background: transparent; margin: 6px 0; }
.menu::-webkit-scrollbar-thumb { background: #52525b; border-radius: 3px; }
.menu::-webkit-scrollbar-thumb:hover { background: #71717a; }
/* Firefox. Chrome would ignore the rules above if it saw these. */
@supports not selector(::-webkit-scrollbar) {
	.menu { scrollbar-width: thin; scrollbar-color: #52525b transparent; }
}
.above { bottom: 40px; } .below { top: 40px; }
.menu[hidden] { display: none; }
.heading { padding: 7px 8px 3px; font-size: 11px; color: #a1a1aa; }
.item { display: block; width: 100%; padding: 6px 8px; text-align: left; border-radius: 7px; }
.item:hover, .item:focus-visible { background: #27272a; }
.item span { display: block; font-size: 11px; color: #a1a1aa; }
.line { height: 1px; margin: 5px 0; background: #3f3f46; }
`;

const ICONS = {
	download: [
		"M12 15V3",
		"M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4",
		"m7 10 5 5 5-5",
	],
	more: ["m6 9 6 6 6-6"],
};

function icon(name: keyof typeof ICONS) {
	const ns = "http://www.w3.org/2000/svg";
	const svg = document.createElementNS(ns, "svg");
	svg.setAttribute("viewBox", "0 0 24 24");
	svg.setAttribute("aria-hidden", "true");
	for (const d of ICONS[name]) {
		const path = document.createElementNS(ns, "path");
		path.setAttribute("d", d);
		svg.append(path);
	}
	return svg;
}

function element<K extends keyof HTMLElementTagNameMap>(
	tag: K,
	className: string,
	text?: string,
) {
	const node = document.createElement(tag);
	node.className = className;
	// Never HTML: titles come from the page.
	if (text !== undefined) node.textContent = text;
	return node;
}

interface Actions {
	/** Resolves to what to say if it didn't work. */
	choose(format: string): Promise<string | null>;
	hide(): void;
}

/** The download button on a player, with its menu of qualities. */
export class DownloadButton {
	private readonly host = document.createElement("neodlp-button");
	private readonly root = element("div", "root");
	private readonly menu = element("div", "menu below");
	private readonly label = element("span", "", "Download");
	private readonly more = element("button", "more");
	private busy = false;

	constructor(
		video: Video,
		private readonly actions: Actions,
	) {
		const shadow = this.host.attachShadow({ mode: "closed" });
		const best = element("button", "");
		best.append(icon("download"), this.label);
		best.title = "Download the best quality with NeoDLP";
		// Clicks made by the page's scripts don't count.
		best.onclick = (event) => event.isTrusted && this.choose("best");
		this.more.append(icon("more"));
		this.more.title = "Choose a quality";
		this.more.ariaLabel = "Choose a quality";
		this.more.ariaExpanded = "false";
		this.more.onclick = (event) => event.isTrusted && this.toggle();
		const group = element("div", "group");
		group.append(best, this.more);

		this.menu.hidden = true;
		for (const { title, formats } of video.groups) {
			this.menu.append(element("div", "heading", title));
			this.menu.append(...formats.map((format) => this.item(format)));
		}
		const hide = element("button", "item", "Hide on this page");
		hide.onclick = (event) => event.isTrusted && this.actions.hide();
		this.menu.append(element("div", "line"), hide);
		this.root.append(this.menu, group);

		const style = document.createElement("style");
		style.textContent = STYLE;
		shadow.append(style, this.root);
		// The player would pause, or take keys as its shortcuts.
		for (const type of [
			"click",
			"dblclick",
			"mousedown",
			"mouseup",
			"pointerdown",
			"pointerup",
			"keydown",
			"keyup",
			"keypress",
		]) {
			this.host.addEventListener(type, (event) => {
				if (type === "keydown") this.key(event as KeyboardEvent, shadow);
				event.stopPropagation();
			});
		}
	}

	private item(format: VideoFormat) {
		const item = element("button", "item", format.title);
		item.append(
			element(
				"span",
				"",
				[format.size, format.codecs].filter(Boolean).join(" • "),
			),
		);
		item.onclick = (event) => event.isTrusted && this.choose(format.id);
		return item;
	}

	private key(event: KeyboardEvent, shadow: ShadowRoot) {
		if (this.menu.hidden) return;
		if (event.key === "Escape") {
			this.toggle(false);
			this.more.focus();
		} else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
			const items = [...this.menu.querySelectorAll("button")];
			const step = event.key === "ArrowDown" ? 1 : -1;
			const now = items.indexOf(shadow.activeElement as HTMLButtonElement);
			const next = now < 0 && step < 0 ? items.length - 1 : now + step;
			items[(next + items.length) % items.length]?.focus();
			event.preventDefault();
		}
	}

	private readonly outside = (event: Event) => {
		if (event.target !== this.host) this.toggle(false);
	};

	private toggle(open = Boolean(this.menu.hidden)) {
		this.menu.hidden = !open;
		this.more.ariaExpanded = String(open);
		this.root.classList.toggle("open", open);
		window.removeEventListener("pointerdown", this.outside, true);
		if (!open) return;
		window.addEventListener("pointerdown", this.outside, true);
		const button = this.root.getBoundingClientRect();
		const above = button.top - 12;
		const below = window.innerHeight - button.bottom - 12;
		const up = above >= Math.min(below, 340);
		this.menu.classList.toggle("above", up);
		this.menu.classList.toggle("below", !up);
		this.menu.style.maxHeight = `${Math.min(up ? above : below, 380)}px`;
	}

	private async choose(format: string) {
		if (this.busy) return;
		this.toggle(false);
		this.busy = true;
		this.root.classList.add("busy");
		this.label.textContent = "Opening NeoDLP...";
		const problem = await this.actions.choose(format);
		if (problem) {
			this.label.textContent = problem;
			await new Promise((resolve) => setTimeout(resolve, 4000));
		}
		this.label.textContent = "Download";
		this.root.classList.remove("busy");
		this.busy = false;
	}

	show(place: { right: number; top: number }) {
		this.root.style.right = `${place.right}px`;
		this.root.style.top = `${place.top}px`;
		// Some pages replace everything they contain.
		if (!this.host.isConnected) document.documentElement.append(this.host);
	}

	remove() {
		this.toggle(false);
		this.host.remove();
	}
}
