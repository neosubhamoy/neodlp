import { config } from "@/config";
import { useState } from "react";
import type { Update } from "@tauri-apps/plugin-updater";
import { CircleArrowUp } from "lucide-react";
import {
	AlertDialog,
	AlertDialogCancel,
	AlertDialogContent,
	AlertDialogDescription,
	AlertDialogFooter,
	AlertDialogHeader,
	AlertDialogTitle,
	AlertDialogTrigger,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { Spinner } from "@/components/ui/spinner";
import { Changelog } from "@/components/custom/changelog";
import useAppUpdater from "@/hooks/use-app-updater";
import { useSettingsPageStatesStore } from "@/services/store";

/**
 * The button of the update card. It shows what is new first, then the update can be installed, or
 * downloaded from the release's page where the app can't do it (`byHand`).
 */
export function AppUpdateDialog({
	update,
	byHand,
	disabled,
}: {
	update: Update;
	byHand: boolean;
	disabled: boolean;
}) {
	const [open, setOpen] = useState(false);
	const [isInstalling, setIsInstalling] = useState(false);
	const progress = useSettingsPageStatesStore(
		(state) => state.appUpdateDownloadProgress,
	);
	const { downloadAndInstallAppUpdate } = useAppUpdater();

	const install = async () => {
		setIsInstalling(true);
		try {
			await downloadAndInstallAppUpdate(update);
		} finally {
			// Only gets here if it failed or the app is about to restart.
			setIsInstalling(false);
			setOpen(false);
		}
	};

	return (
		<AlertDialog
			open={open}
			// It can't be closed while installing: the app is about to end.
			onOpenChange={(open) => !isInstalling && setOpen(open)}
		>
			<AlertDialogTrigger
				render={
					<Button className="w-full" size="sm" disabled={disabled}>
						{byHand ? "Download Now" : "Update Now"}
					</Button>
				}
			></AlertDialogTrigger>
			{isInstalling ? (
				<AlertDialogContent>
					<AlertDialogHeader>
						<div className="flex flex-col items-center text-center gap-2">
							<CircleArrowUp className="size-7 stroke-muted-foreground" />
							<AlertDialogTitle>Updating {config.appName}</AlertDialogTitle>
							<AlertDialogDescription className="text-center text-xs mb-2">
								Updating {config.appName} to v{update.version}, Please be
								patience! Do not quit the app untill the update finishes. The
								app will auto re-launch to complete the update, Please allow all
								system prompts from {config.appName} if asked.
							</AlertDialogDescription>
							<Progress value={progress} className="w-full" />
							<div className="flex items-center gap-2 text-sm text-muted-foreground">
								<Spinner className="stroke-primary" /> <p>Downloading...</p>{" "}
								<p className="min-w-12">{progress}%</p>
							</div>
						</div>
					</AlertDialogHeader>
				</AlertDialogContent>
			) : (
				<AlertDialogContent>
					<AlertDialogHeader>
						<AlertDialogTitle>
							What's New in {config.appName} v{update.version}
						</AlertDialogTitle>
						<AlertDialogDescription>
							Read what changes before you decide to update.
						</AlertDialogDescription>
					</AlertDialogHeader>
					<div
						className="max-h-[50vh] overflow-y-auto pr-2 outline-none"
						// Lets the keyboard scroll it.
						tabIndex={0}
					>
						<Changelog text={update.body} />
					</div>
					<AlertDialogFooter>
						<AlertDialogCancel>Not Now</AlertDialogCancel>
						{byHand ? (
							<Button
								onClick={() => setOpen(false)}
								render={
									<a
										href={`https://github.com/${config.appRepo}/releases/tag/v${update.version}`}
										target="_blank"
									>
										Download
									</a>
								}
							></Button>
						) : (
							<Button onClick={install}>Update</Button>
						)}
					</AlertDialogFooter>
				</AlertDialogContent>
			)}
		</AlertDialog>
	);
}
