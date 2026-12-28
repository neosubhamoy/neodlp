import { DownloadButton } from "@/lib/button";
import {
	buttonPlace,
	fileUrl,
	mainPlayer,
	playerBox,
	type PlayerFacts,
} from "@/lib/player";
import type { Detection, Message, Settings } from "@/types/index";

/** How long a player has to be visible before the app is asked about it. */
const PATIENCE = 3000;
const INTERVAL = 1000;

declare global {
	// Set in the extension's own world, which the page can't see.
	var neodlpPlayers: boolean | undefined;
}

type Media = HTMLVideoElement | HTMLAudioElement;

/** Looks for players on a page and puts the button on the main one. */
class Players {
	private timer: ReturnType<typeof setInterval> | undefined;
	private page = "";
	private player: Media | null = null;
	private since = 0;
	/** What was asked about on this page. */
	private asked = new Set<string>();
	private button: DownloadButton | null = null;
	private hidden = false;
	private ticks = 0;

	start() {
		if (this.timer !== undefined) return;
		this.reset();
		this.timer = setInterval(() => this.look(), INTERVAL);
		window.addEventListener("scroll", this.move, {
			capture: true,
			passive: true,
		});
		window.addEventListener("resize", this.move);
		document.addEventListener("fullscreenchange", this.move);
	}

	stop() {
		clearInterval(this.timer);
		this.timer = undefined;
		window.removeEventListener("scroll", this.move, { capture: true });
		window.removeEventListener("resize", this.move);
		document.removeEventListener("fullscreenchange", this.move);
		this.reset();
	}

	private reset() {
		this.page = location.href;
		this.player = null;
		this.since = 0;
		this.asked.clear();
		this.hidden = false;
		this.button?.remove();
		this.button = null;
	}

	private look() {
		// The extension was updated or removed.
		if (!browser.runtime?.id) return this.stop();
		if (document.hidden) return;
		// Many sites change the page without loading a new one.
		if (location.href !== this.page) this.reset();
		if (this.hidden) return;
		this.ticks += 1;
		const player = this.find();
		if (player !== this.player) {
			this.player = player;
			this.since = Date.now();
		}
		this.move();
		if (!player || this.button || Date.now() - this.since < PATIENCE) return;
		const src = fileUrl(player.currentSrc);
		const key = src ?? "";
		if (this.asked.has(key)) return;
		this.asked.add(key);
		this.detect(src);
	}

	private find(): Media | null {
		let players = [...document.querySelectorAll<Media>("video, audio")];
		// Some players are web components, but searching for those takes longer.
		if (players.length === 0 && this.ticks % 3 === 0) {
			players = [...document.querySelectorAll("*")].flatMap((node) => [
				...(node.shadowRoot?.querySelectorAll<Media>("video, audio") ?? []),
			]);
		} else if (players.length === 0 && this.player?.isConnected) {
			players = [this.player];
		}
		return players[mainPlayer(players.map(facts), view())] ?? null;
	}

	private async detect(src: string | null) {
		const page = this.page;
		// A frame without an address of its own belongs to the page around it.
		const url = /^https?:/.test(page) ? page : "";
		const found: Detection | null = await send({ action: "detect", url, src });
		if (!found || page !== location.href || this.timer === undefined) return;
		this.button?.remove();
		this.button = new DownloadButton(found.video, {
			choose: (format) =>
				send<string>({
					action: "choose",
					id: found.video.id,
					format,
					url: found.url,
				}),
			hide: () => {
				this.hidden = true;
				this.button?.remove();
				this.button = null;
			},
		});
		this.move();
	}

	private readonly move = () => {
		if (!this.button) return;
		const player = this.player?.isConnected ? facts(this.player) : null;
		// In fullscreen only the player itself is drawn.
		if (!player || document.fullscreenElement || mainPlayer([player], view()))
			this.button.remove();
		else this.button.show(buttonPlace(player, view()));
	};
}

function view() {
	return {
		width: document.documentElement.clientWidth || window.innerWidth,
		height: window.innerHeight,
	};
}

/** The closest elements around it that hide what is outside of them. */
function frames(media: Media) {
	const frames: DOMRect[] = [];
	let node = media.parentElement;
	for (let depth = 0; node && depth < 5; depth += 1) {
		if (getComputedStyle(node).overflow !== "visible")
			frames.push(node.getBoundingClientRect());
		node = node.parentElement;
	}
	return frames;
}

function facts(media: Media): PlayerFacts {
	const { left, top, right, bottom } = playerBox(
		media.getBoundingClientRect(),
		frames(media),
	);
	return {
		kind: media instanceof HTMLVideoElement ? "video" : "audio",
		left,
		top,
		right,
		bottom,
		shown: getComputedStyle(media).visibility !== "hidden",
		controls: media.controls,
		muted: media.muted,
		loop: media.loop,
	};
}

async function send<T>(message: Message): Promise<T | null> {
	try {
		return (await browser.runtime.sendMessage(message)) ?? null;
	} catch {
		return null;
	}
}

export default defineUnlistedScript(() => {
	// It is put into open tabs each time detection is turned on.
	if (globalThis.neodlpPlayers) return;
	globalThis.neodlpPlayers = true;
	const players = new Players();
	browser.storage.onChanged.addListener((changes) => {
		const settings = changes.settings?.newValue as Settings | undefined;
		if (settings?.detect) players.start();
		else if (settings) players.stop();
	});
	players.start();
});
