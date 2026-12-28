export type OS = "windows" | "macos" | "linux" | "android" | "ios" | "unknown";

export interface Settings {
	theme: "system" | "dark" | "light";
	/** Whether pages are searched for players. Also needs the permission to see all sites. */
	detect: boolean;
}

/** What the app understands. `launch` starts it in the background if it isn't running. */
export type AppRequest = { launch?: boolean } & (
	| { command: "download"; url: string; argument: "" }
	| { command: "ping" }
	| { command: "detect"; url: string }
	| { command: "choose"; id: string; format: string }
);

export interface VideoFormat {
	id: string;
	title: string;
	size: string;
	codecs: string;
}

/** A video the app can download, with the same choices as its Selective tab. */
export interface Video {
	id: string;
	title: string | null;
	duration: string | null;
	groups: { title: string; formats: VideoFormat[] }[];
}

export type AppState =
	"ready" | "not_installed" | "not_running" | "server_off" | "outdated";

/** What the popup and the pages ask of the background script. */
export type Message =
	| { action: "search"; url: string }
	| { action: "status"; launch: boolean }
	| { action: "detect"; url: string; src: string | null }
	| { action: "choose"; id: string; format: string; url: string };

export interface Detection {
	video: Video;
	/** What was looked up: the page, or the file the player plays. */
	url: string;
}
