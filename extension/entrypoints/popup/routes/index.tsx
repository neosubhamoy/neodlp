import { useCallback, useEffect, useState } from "react";
import {
	AlertCircle,
	Loader2,
	Monitor,
	Moon,
	Power,
	Search,
	Sun,
	type LucideIcon,
} from "lucide-react";
import type { Browser } from "wxt/browser";
import { createFileRoute } from "@tanstack/react-router";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Kbd, KbdGroup } from "@/components/ui/kbd";
import {
	ALL_SITES,
	defaultSettings,
	isDetecting,
	loadSettings,
	saveSettings,
} from "@/lib/settings";
import { useTheme } from "@/lib/theme-provider";
import { cn, formatKeySymbol } from "@/lib/utils";
import type { AppState, Message, Settings } from "@/types/index";

const DOWNLOAD_PAGE = "https://neodlp.neosubhamoy.com/download";

const themes: { value: Settings["theme"]; icon: LucideIcon; label: string }[] =
	[
		{ value: "light", icon: Sun, label: "Light" },
		{ value: "dark", icon: Moon, label: "Dark" },
		{ value: "system", icon: Monitor, label: "System" },
	];

const problems: Record<
	Exclude<AppState, "ready">,
	{ title: string; text: string; link?: string }
> = {
	not_installed: {
		title: "NeoDLP isn't installed",
		text: "This extension needs the NeoDLP app on your computer to download anything.",
		link: "Install NeoDLP",
	},
	outdated: {
		title: "NeoDLP is too old",
		text: "Please update the NeoDLP app to detect videos in the browser.",
		link: "Update NeoDLP",
	},
	server_off: {
		title: "Turned off in NeoDLP",
		text: "Turn on the extension server in NeoDLP under Settings > Integrations.",
	},
	not_running: {
		title: "NeoDLP didn't start",
		text: "Please open the NeoDLP app yourself and try again.",
	},
};

const send = (message: Message) => browser.runtime.sendMessage(message);

export const Route = createFileRoute("/")({
	component: HomeComponent,
});

function HomeComponent() {
	const { setTheme } = useTheme();
	const [theme, chooseTheme] = useState(defaultSettings.theme);
	const [detecting, setDetecting] = useState<boolean | null>(null);
	const [problem, setProblem] = useState<Exclude<AppState, "ready"> | null>(
		null,
	);
	const [starting, setStarting] = useState(false);
	const [searching, setSearching] = useState(false);
	const [page, setPage] = useState<string>();
	const [shortcut, setShortcut] = useState<string>();

	const check = useCallback(async (launch: boolean) => {
		const state: AppState = await send({ action: "status", launch });
		// It is started when it is needed.
		const fine = state === "ready" || (state === "not_running" && !launch);
		setProblem(fine ? null : state);
	}, []);

	useEffect(() => {
		loadSettings().then((settings) => chooseTheme(settings.theme));
		check(false).catch(console.error);
		browser.commands.getAll().then((commands) => {
			const search = commands.find(
				({ name }) => name === "neodlp:quick-search",
			);
			setShortcut(search?.shortcut);
		});

		const readPage = async () => {
			const [tab] = await browser.tabs.query({
				active: true,
				currentWindow: true,
			});
			setPage(tab?.url);
		};
		const readDetecting = () => isDetecting().then(setDetecting);
		readPage();
		readDetecting();
		const changed = (_: number, change: Browser.tabs.OnUpdatedInfo) => {
			if (change.url || change.status === "complete") readPage();
		};
		browser.tabs.onUpdated.addListener(changed);
		browser.storage.onChanged.addListener(readDetecting);
		browser.permissions.onAdded.addListener(readDetecting);
		browser.permissions.onRemoved.addListener(readDetecting);
		return () => {
			browser.tabs.onUpdated.removeListener(changed);
			browser.storage.onChanged.removeListener(readDetecting);
			browser.permissions.onAdded.removeListener(readDetecting);
			browser.permissions.onRemoved.removeListener(readDetecting);
		};
	}, [check]);

	useEffect(() => setTheme(theme), [theme, setTheme]);

	const togglePower = async () => {
		if (detecting) {
			await saveSettings({ detect: false });
			return;
		}
		// Has to be asked first, or the browser doesn't count it as the user's wish. The question may
		// close this popup; the background script then goes on once it is answered.
		const asking = browser.permissions.request(ALL_SITES);
		const saving = saveSettings({ detect: true });
		const allowed = await asking;
		await saving;
		if (!allowed) {
			await saveSettings({ detect: false });
			return;
		}
		setDetecting(true);
		setStarting(true);
		await check(true).catch(console.error);
		setStarting(false);
	};

	const search = async () => {
		if (!page) return;
		setSearching(true);
		setProblem(null);
		const failure: string | null = await send({ action: "search", url: page });
		if (failure)
			setProblem(failure in problems ? (failure as "outdated") : "not_running");
		setSearching(false);
	};

	const canSearch = /^https?:/.test(page ?? "");
	const shown = problem && problems[problem];

	return (
		<div className="content flex flex-col space-y-4 w-full">
			<div className="theme-selection flex items-center justify-center">
				<div className="inline-flex gap-1 rounded-lg p-1 bg-muted">
					{themes.map(({ value, icon: Icon, label }) => (
						<button
							type="button"
							key={value}
							aria-pressed={theme === value}
							onClick={() => {
								chooseTheme(value);
								saveSettings({ theme: value });
							}}
							className={cn(
								"flex items-center rounded-md px-[0.80rem] py-1.5 transition-colors",
								theme === value
									? "bg-white shadow-xs dark:bg-neutral-700 dark:text-neutral-100"
									: "text-neutral-500 hover:bg-neutral-200/60 hover:text-black dark:text-neutral-400 dark:hover:bg-neutral-700/60",
							)}
						>
							<Icon className="-ml-1 h-4 w-4" />
							<span className="ml-1.5 text-xs">{label}</span>
						</button>
					))}
				</div>
			</div>

			<div className="flex flex-col items-center gap-3 py-2 text-center">
				<button
					type="button"
					role="switch"
					aria-checked={detecting === true}
					aria-label="Detect video and audio on web pages"
					disabled={detecting === null}
					onClick={togglePower}
					className={cn(
						"flex size-24 cursor-pointer items-center justify-center rounded-full border-4 outline-none transition-all focus-visible:ring-4 focus-visible:ring-ring/50 active:scale-95",
						detecting
							? "border-transparent bg-origin-border bg-linear-to-br from-[#4444FF] to-[#FF43D0] text-white shadow-lg shadow-[#4444FF]/30"
							: "border-border bg-muted text-muted-foreground hover:text-foreground",
					)}
				>
					<Power className="size-10" />
				</button>
				<div>
					<p className="text-sm font-semibold">
						Detection is {detecting ? "on" : "off"}
					</p>
					<p className="text-xs text-muted-foreground" aria-live="polite">
						{starting
							? "Connecting to NeoDLP..."
							: detecting
								? "Videos and audio on web pages get a download button."
								: "Turn it on to get a download button on videos and audio."}
					</p>
				</div>
			</div>

			{shown && (
				<Alert variant="destructive">
					<AlertCircle className="h-4 w-4" />
					<AlertTitle>{shown.title}</AlertTitle>
					<AlertDescription className="text-xs">
						<p>{shown.text}</p>
						{shown.link && (
							<Button
								size="sm"
								className="mt-2 cursor-pointer"
								onClick={() => browser.tabs.create({ url: DOWNLOAD_PAGE })}
							>
								{shown.link}
							</Button>
						)}
					</AlertDescription>
				</Alert>
			)}

			<Button
				variant="outline"
				className="w-full cursor-pointer"
				disabled={searching || !canSearch}
				onClick={search}
			>
				{searching ? (
					<Loader2 className="w-4 h-4 animate-spin" />
				) : (
					<Search className="w-4 h-4" />
				)}
				{searching ? "Opening NeoDLP..." : "Search This Page"}
			</Button>
			<p className="flex items-center justify-center gap-2 text-xs text-muted-foreground">
				<span>Shortcut</span>
				{shortcut ? (
					<KbdGroup>
						{shortcut.split("+").map((key, index) => (
							<Kbd key={key}>
								{index > 0 && "+ "}
								{formatKeySymbol(key.trim())}
							</Kbd>
						))}
					</KbdGroup>
				) : (
					<Kbd>Not Set</Kbd>
				)}
			</p>
		</div>
	);
}
