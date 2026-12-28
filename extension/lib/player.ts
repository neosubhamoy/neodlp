export interface Box {
	left: number;
	top: number;
	right: number;
	bottom: number;
}

/** What matters about a player on the page. */
export interface PlayerFacts extends Box {
	kind: "video" | "audio";
	/** Whether the page or browser shows it at all. */
	shown: boolean;
	controls: boolean;
	muted: boolean;
	loop: boolean;
}

export interface Viewport {
	width: number;
	height: number;
}

const MIN_VIDEO = { width: 200, height: 110 };
const MIN_AUDIO_WIDTH = 150;

function visibleArea(player: PlayerFacts, view: Viewport) {
	const width = Math.min(player.right, view.width) - Math.max(player.left, 0);
	const height = Math.min(player.bottom, view.height) - Math.max(player.top, 0);
	return Math.max(width, 0) * Math.max(height, 0);
}

function isPlayer(player: PlayerFacts, view: Viewport) {
	const width = player.right - player.left;
	const height = player.bottom - player.top;
	if (!player.shown || width <= 0 || height <= 0) return false;
	if (player.kind === "audio") {
		if (!player.controls || width < MIN_AUDIO_WIDTH) return false;
	} else {
		if (width < MIN_VIDEO.width || height < MIN_VIDEO.height) return false;
		// Moving backgrounds and GIFs.
		if (player.loop && player.muted && !player.controls) return false;
	}
	return visibleArea(player, view) >= (width * height) / 2;
}

/**
 * Where the player is. YouTube keeps a video next to its player, cut off by it, until it starts:
 * `frames` are the elements around the video that cut off what is outside of them.
 */
export function playerBox(media: Box, frames: Box[]): Box {
	const size = (box: Box) =>
		[box.right - box.left, box.bottom - box.top] as const;
	const [width, height] = size(media);
	const frame = frames.find((frame) => {
		const [frameWidth, frameHeight] = size(frame);
		const sameSize =
			Math.abs(frameWidth - width) < 2 && Math.abs(frameHeight - height) < 2;
		const apart =
			media.right <= frame.left + 1 ||
			media.left >= frame.right - 1 ||
			media.bottom <= frame.top + 1 ||
			media.top >= frame.bottom - 1;
		return sameSize && apart;
	});
	return frame ?? media;
}

/** The index of the player to put the button on: the one that fills most of the screen. */
export function mainPlayer(players: PlayerFacts[], view: Viewport) {
	let best = -1;
	let area = 0;
	players.forEach((player, index) => {
		const size = isPlayer(player, view) ? visibleArea(player, view) : 0;
		if (size > area) {
			best = index;
			area = size;
		}
	});
	return best;
}

/** Distances from the right and bottom edges of the window: at the player's bottom right. */
export function buttonPlace(player: PlayerFacts, view: Viewport) {
	const right = view.width - Math.min(player.right, view.width);
	const bottom = view.height - Math.min(player.bottom, view.height);
	if (player.kind === "audio") {
		return { right, bottom: view.height - player.top + 6 };
	}
	// Above the player's own controls, if there is room.
	const controls = player.bottom - player.top > 240 ? 64 : 8;
	return { right: right + 12, bottom: bottom + controls };
}

/** Only files the player loads itself have an address of their own. */
export function fileUrl(src: string) {
	return /^https?:\/\//.test(src) ? src : null;
}
