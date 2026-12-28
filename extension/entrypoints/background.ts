import { AppError, ask } from "@/lib/host";
import {
	ALL_SITES,
	isDetecting,
	loadSettings,
	saveSettings,
} from "@/lib/settings";
import type { AppState, Detection, Message, Video } from "@/types/index";

const SCRIPT = {
	id: "players",
	js: ["player.js"],
	matches: ALL_SITES.origins,
	allFrames: true,
	runAt: "document_idle" as const,
};

const ANSWER = 5_000;
/** The messaging host waits 25 seconds for the app to start. */
const START = 35_000;
const LOOKUP = 90_000;
/** How long to believe what the app's state was. */
const RECENT = 30_000;

const PROBLEMS: Record<Exclude<AppState, "ready">, string> = {
	not_installed: "NeoDLP isn't installed",
	not_running: "NeoDLP didn't start",
	server_off: "Turned off in NeoDLP",
	outdated: "Please update NeoDLP",
};

export default defineBackground(() => {
	let checked: { state: AppState; time: number } | null = null;
	let checking: Promise<AppState> | null = null;
	const lookups = new Map<string, Promise<Video>>();

	/** Asks the app whether it is there and can detect. */
	async function check(launch: boolean): Promise<AppState> {
		let state: AppState = "ready";
		try {
			await ask({ command: "ping", launch }, launch ? START : ANSWER);
		} catch (error) {
			const code = error instanceof AppError ? error.code : "failed";
			// An unknown command is refused.
			state = code in PROBLEMS ? (code as AppState) : "outdated";
		}
		checked = { state, time: Date.now() };
		await showState(state);
		return state;
	}

	async function ready() {
		if (checked && Date.now() - checked.time < RECENT) return checked.state;
		checking ??= check(true).finally(() => {
			checking = null;
		});
		return checking;
	}

	/** Only what the user has to do something about. */
	async function showState(state: AppState) {
		const action = browser.action ?? browser.browserAction;
		const problem =
			state !== "ready" && state !== "not_running" && (await isDetecting());
		await action.setBadgeText({ text: problem ? "!" : "" });
		await action.setBadgeBackgroundColor({ color: "#dc2626" });
	}

	function lookUp(url: string) {
		let lookup = lookups.get(url);
		if (!lookup) {
			lookup = ask<{ video: Video }>(
				{ command: "detect", url, launch: true },
				LOOKUP,
			)
				.then((answer) => answer.video)
				.finally(() => lookups.delete(url));
			lookups.set(url, lookup);
		}
		return lookup;
	}

	async function detect(
		page: string,
		src: string | null,
	): Promise<Detection | null> {
		if (!(await isDetecting()) || (await ready()) !== "ready") return null;
		// The page says more about a video than its file does.
		for (const url of [page, src]) {
			if (!url) continue;
			try {
				return { video: await lookUp(url), url };
			} catch (error) {
				if (!(error instanceof AppError && error.code === "nothing")) {
					checked = null;
					return null;
				}
			}
		}
		return null;
	}

	function search(url: string) {
		return ask({ command: "download", url, argument: "", launch: true }, START);
	}

	/** Returns what went wrong, in words for the button. */
	async function choose(id: string, format: string, url: string) {
		try {
			try {
				await ask({ command: "choose", id, format }, ANSWER);
			} catch (error) {
				const gone = ["expired", "not_running"];
				if (!(error instanceof AppError && gone.includes(error.code)))
					throw error;
				// The app was restarted, or it was too long ago.
				await search(url);
			}
			return null;
		} catch (error) {
			checked = null;
			const code = error instanceof AppError ? error.code : "failed";
			return code in PROBLEMS
				? PROBLEMS[code as keyof typeof PROBLEMS]
				: "Something went wrong";
		}
	}

	browser.runtime.onMessage.addListener((message: Message, sender, respond) => {
		const answer = () => {
			switch (message.action) {
				case "search":
					return search(message.url).then(
						() => null,
						(error) => (error instanceof AppError ? error.code : "failed"),
					);
				case "status":
					return check(message.launch);
				case "detect":
					return detect(message.url || (sender.tab?.url ?? ""), message.src);
				case "choose":
					return choose(message.id, message.format, message.url);
			}
		};
		answer().then(respond, () => respond(null));
		return true; // It is answered later.
	});

	// Detection

	let applying = Promise.resolve();

	/** Puts the script into all pages, also those that are open, or takes it away. */
	function apply() {
		applying = applying
			.then(async () => {
				const wanted = await isDetecting();
				const registered = await browser.scripting.getRegisteredContentScripts({
					ids: [SCRIPT.id],
				});
				if (!wanted) {
					if (registered.length > 0)
						await browser.scripting.unregisterContentScripts({
							ids: [SCRIPT.id],
						});
					await showState("ready");
					return;
				}
				if (registered.length === 0)
					await browser.scripting.registerContentScripts([SCRIPT]);
				const tabs = await browser.tabs.query({
					url: ["http://*/*", "https://*/*"],
				});
				await Promise.allSettled(
					tabs.map((tab) =>
						browser.scripting.executeScript({
							target: { tabId: tab.id ?? -1, allFrames: true },
							files: ["/player.js"],
						}),
					),
				);
			})
			.catch((error) => console.error("Could not change detection:", error));
	}

	browser.permissions.onAdded.addListener(apply);
	browser.permissions.onRemoved.addListener(async () => {
		// The scripts in open pages only notice the setting.
		if ((await loadSettings()).detect && !(await isDetecting()))
			await saveSettings({ detect: false });
		apply();
	});
	browser.storage.onChanged.addListener((changes) => {
		const { oldValue, newValue } = changes.settings ?? {};
		if (oldValue?.detect !== newValue?.detect) apply();
	});
	apply();

	// Searching without the popup

	const quickSearch = (url: string | undefined) => {
		if (url) search(url).catch((e) => console.error("Could not search:", e));
	};

	browser.commands.onCommand.addListener(async (command) => {
		if (command !== "neodlp:quick-search") return;
		const [tab] = await browser.tabs.query({
			active: true,
			currentWindow: true,
		});
		quickSearch(tab?.url);
	});

	const menus = [
		["page", "Search with Neo Downloader Plus", ["page"]],
		["link", "Search with Neo Downloader Plus (Link)", ["link"]],
		[
			"media",
			"Search with Neo Downloader Plus (Media Source)",
			["video", "audio"],
		],
		[
			"selection",
			"Search with Neo Downloader Plus (Selected Text)",
			["selection"],
		],
	] as const;
	// Those from the last time are still there.
	browser.contextMenus.removeAll().then(() => {
		for (const [name, title, [first, ...others]] of menus) {
			browser.contextMenus.create({
				id: `quick-search:${name}`,
				title,
				contexts: [first, ...others],
			});
		}
	});

	browser.contextMenus.onClicked.addListener((info) => {
		switch (info.menuItemId) {
			case "quick-search:page":
				return quickSearch(info.pageUrl);
			case "quick-search:link":
				return quickSearch(info.linkUrl);
			case "quick-search:media":
				return quickSearch(info.srcUrl);
			case "quick-search:selection":
				return quickSearch(info.selectionText);
		}
	});
});
