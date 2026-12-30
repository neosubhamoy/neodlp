import { Copy, ShieldCheck, ShieldOff } from "lucide-react";
import { type FormEvent, useMemo, useState } from "react";
import { encode } from "uqr";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import type { Account } from "@/lib/accounts/model";
import { post } from "./api";
import { ConfirmPassword } from "./confirm-password";
import { Card, Field, Problem } from "./shared";

/** Always dark on white, which is what cameras expect. */
function QrCode({ text }: { text: string }) {
	const { size, data } = useMemo(() => encode(text, { border: 2 }), [text]);
	const path = data
		.flatMap((row, y) =>
			row.map((dark, x) => (dark ? `M${x} ${y}h1v1h-1z` : "")),
		)
		.join("");
	return (
		<svg
			viewBox={`0 0 ${size} ${size}`}
			className="mx-auto size-48 rounded-lg bg-white"
			shapeRendering="crispEdges"
			role="img"
			aria-label="QR code for the authenticator app"
		>
			<path d={path} fill="black" />
		</svg>
	);
}

function BackupCodes({ codes }: { codes: string[] }) {
	const [copied, setCopied] = useState(false);
	return (
		<div className="grid gap-3">
			<ul className="grid grid-cols-2 gap-x-4 gap-y-1 rounded-lg bg-muted p-4 text-center font-mono text-sm">
				{codes.map((code) => (
					<li key={code}>{code}</li>
				))}
			</ul>
			<Button
				type="button"
				variant="outline"
				onClick={() =>
					navigator.clipboard
						.writeText(codes.join("\n"))
						.then(() => setCopied(true))
				}
			>
				<Copy /> {copied ? "Copied" : "Copy Codes"}
			</Button>
		</div>
	);
}

interface Setup {
	totpURI: string;
	backupCodes: string[];
}

/** Scan, enter a code, keep the backup codes. */
function SetupDialog({
	setup,
	onClose,
}: {
	setup: Setup;
	/** Tells whether it is on now. */
	onClose: (on: boolean) => void;
}) {
	const [on, setOn] = useState(false);
	const [error, setError] = useState("");
	const [busy, setBusy] = useState(false);
	const secret = new URL(setup.totpURI).searchParams.get("secret") ?? "";

	async function submit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		const code = new FormData(event.currentTarget).get("code");
		setBusy(true);
		setError("");
		try {
			await post("/api/auth/two-factor/verify-totp", {
				code: String(code).replace(/\s/g, ""),
			});
			setOn(true);
		} catch (error) {
			setError((error as Error).message);
		}
		setBusy(false);
	}

	return (
		<Dialog open onOpenChange={(open) => !open && !busy && onClose(on)}>
			<DialogContent className="max-h-[calc(100vh-2rem)] overflow-y-auto sm:max-w-md">
				{on ? (
					<div className="grid gap-5">
						<DialogHeader>
							<DialogTitle>Save Your Backup Codes</DialogTitle>
							<DialogDescription>
								Each of them logs you in once if you lose your device. They
								aren't shown again.
							</DialogDescription>
						</DialogHeader>
						<BackupCodes codes={setup.backupCodes} />
						<DialogFooter>
							<Button onClick={() => onClose(true)}>I Saved Them</Button>
						</DialogFooter>
					</div>
				) : (
					<form onSubmit={submit} className="grid gap-5">
						<DialogHeader>
							<DialogTitle>Set Up Two-Factor Authentication</DialogTitle>
							<DialogDescription>
								Scan this with an authenticator app, then enter the code it
								shows.
							</DialogDescription>
						</DialogHeader>
						<QrCode text={setup.totpURI} />
						<p className="text-center text-xs text-muted-foreground">
							Or enter this key:
							<br />
							<span className="font-mono break-all text-foreground select-all">
								{secret}
							</span>
						</p>
						<Field id="setup-code" label="Code">
							<Input
								id="setup-code"
								name="code"
								inputMode="numeric"
								autoComplete="one-time-code"
								placeholder="123456"
								required
							/>
						</Field>
						<Problem>{error}</Problem>
						<DialogFooter>
							<Button
								type="button"
								variant="outline"
								disabled={busy}
								onClick={() => onClose(false)}
							>
								Cancel
							</Button>
							<Button type="submit" disabled={busy}>
								{busy ? "Checking" : "Turn On"}
							</Button>
						</DialogFooter>
					</form>
				)}
			</DialogContent>
		</Dialog>
	);
}

type Step = "enable" | "disable" | "codes";

const ASK: Record<Step, [string, string, string]> = {
	enable: [
		"Set Up Two-Factor Authentication",
		"Enter your password to continue.",
		"Continue",
	],
	disable: [
		"Turn Off Two-Factor Authentication?",
		"Your password alone will be enough to log in.",
		"Turn Off",
	],
	codes: [
		"New Backup Codes",
		"The ones you have now stop working.",
		"Create Codes",
	],
};

export function TwoFactor({
	account,
	onChanged,
}: {
	account: Account;
	onChanged: () => void;
}) {
	const [asking, setAsking] = useState<Step | null>(null);
	const [setup, setSetup] = useState<Setup | null>(null);
	const [codes, setCodes] = useState<string[] | null>(null);
	const on = account.twoFactorEnabled;
	const Icon = on ? ShieldCheck : ShieldOff;

	async function confirmed(step: Step, password: string) {
		if (step === "enable") {
			setSetup(await post<Setup>("/api/auth/two-factor/enable", { password }));
		} else if (step === "disable") {
			await post("/api/auth/two-factor/disable", { password });
			onChanged();
		} else {
			const { backupCodes } = await post<{ backupCodes: string[] }>(
				"/api/auth/two-factor/generate-backup-codes",
				{ password },
			);
			setCodes(backupCodes);
		}
	}

	return (
		<Card
			title="Two-Factor Authentication"
			description="Asks for a code from an authenticator app when you log in"
		>
			<p className="flex items-center gap-2 text-sm">
				<Icon
					className={`size-4 ${on ? "text-emerald-600 dark:text-emerald-400" : "text-muted-foreground"}`}
				/>
				{on ? "Turned on" : "Turned off"}
			</p>
			<div className="flex flex-wrap gap-2">
				{on ? (
					<>
						<Button variant="outline" onClick={() => setAsking("codes")}>
							New Backup Codes
						</Button>
						<Button variant="destructive" onClick={() => setAsking("disable")}>
							Turn Off
						</Button>
					</>
				) : (
					<Button onClick={() => setAsking("enable")}>Set Up</Button>
				)}
			</div>
			{asking && (
				<ConfirmPassword
					title={ASK[asking][0]}
					note={ASK[asking][1]}
					action={ASK[asking][2]}
					destructive={asking === "disable"}
					onClose={() => setAsking(null)}
					onConfirm={(password) => confirmed(asking, password)}
				/>
			)}
			{setup && (
				<SetupDialog
					setup={setup}
					onClose={(on) => {
						setSetup(null);
						if (on) onChanged();
					}}
				/>
			)}
			{codes && (
				<Dialog open onOpenChange={(open) => !open && setCodes(null)}>
					<DialogContent className="sm:max-w-md">
						<DialogHeader>
							<DialogTitle>Your New Backup Codes</DialogTitle>
							<DialogDescription>
								Each of them logs you in once. They aren't shown again.
							</DialogDescription>
						</DialogHeader>
						<BackupCodes codes={codes} />
					</DialogContent>
				</Dialog>
			)}
		</Card>
	);
}
