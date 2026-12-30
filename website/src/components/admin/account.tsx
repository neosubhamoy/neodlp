/** The account of who is logged in. */

import { type FormEvent, useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import {
	type Account,
	deviceOf,
	type Login,
	MIN_PASSWORD,
	type Outcome,
	type Profile,
	parseProfile,
	type Session,
} from "@/lib/accounts/model";
import { post, request, send } from "./api";
import { Admins } from "./admins";
import { ConfirmPassword } from "./confirm-password";
import { Card, EmptyRow, Field, Problem, time, useData } from "./shared";
import { TwoFactor } from "./two-factor";

const API = "/api/admin/account";

/** A form that says whether it was saved. */
function useForm(save: (form: HTMLFormElement) => Promise<unknown>) {
	const [state, setState] = useState({ busy: false, saved: false, error: "" });
	async function submit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		const form = event.currentTarget;
		setState({ busy: true, saved: false, error: "" });
		try {
			const saved = (await save(form)) !== false;
			setState({ busy: false, saved, error: "" });
		} catch (error) {
			const { message } = error as Error;
			setState({ busy: false, saved: false, error: message });
		}
	}
	return { ...state, submit };
}

function SaveButton({ busy, saved }: { busy: boolean; saved: boolean }) {
	return (
		<div className="flex items-center gap-3">
			<Button type="submit" disabled={busy}>
				{busy ? "Saving" : "Save"}
			</Button>
			<span role="status" className="text-sm text-muted-foreground">
				{saved && "Saved"}
			</span>
		</div>
	);
}

function ProfileCard({
	account,
	onSaved,
}: {
	account: Account;
	onSaved: (profile: Profile) => void;
}) {
	/** Waits for the password, which a new email needs. */
	const [waiting, setWaiting] = useState<Profile | null>(null);
	async function save(profile: Profile, confirm?: string) {
		await send("PUT", API, { ...profile, confirm });
		onSaved(profile);
	}
	const form = useForm(async (form) => {
		const profile = parseProfile(Object.fromEntries(new FormData(form)));
		if (profile.email === account.email) return save(profile);
		setWaiting(profile);
		return false;
	});
	return (
		<Card title="Profile" description="Your email is what you log in with">
			<form onSubmit={form.submit} className="grid gap-4">
				<Field id="name" label="Name">
					<Input
						id="name"
						name="name"
						autoComplete="name"
						maxLength={60}
						defaultValue={account.name}
						required
					/>
				</Field>
				<Field id="email" label="Email">
					<Input
						id="email"
						name="email"
						type="email"
						autoComplete="email"
						defaultValue={account.email}
						required
					/>
				</Field>
				<Problem>{form.error}</Problem>
				<SaveButton {...form} />
			</form>
			{waiting && (
				<ConfirmPassword
					title="Change Your Email?"
					note={`You will log in with ${waiting.email}.`}
					action="Change"
					onClose={() => setWaiting(null)}
					onConfirm={(password) => save(waiting, password)}
				/>
			)}
		</Card>
	);
}

function PasswordCard({ onSaved }: { onSaved: () => void }) {
	const form = useForm(async (form) => {
		const values = new FormData(form);
		if (values.get("new") !== values.get("repeated"))
			throw new Error("The new passwords are different");
		await post("/api/auth/change-password", {
			currentPassword: values.get("current"),
			newPassword: values.get("new"),
			revokeOtherSessions: true,
		});
		form.reset();
		onSaved();
	});
	const field = (name: string, label: string, isNew: boolean) => (
		<Field id={`password-${name}`} label={label}>
			<Input
				id={`password-${name}`}
				name={name}
				type="password"
				autoComplete={isNew ? "new-password" : "current-password"}
				minLength={isNew ? MIN_PASSWORD : undefined}
				maxLength={128}
				required
			/>
		</Field>
	);
	return (
		<Card title="Password" description="Logs you out on your other devices">
			<form onSubmit={form.submit} className="grid gap-4">
				{field("current", "Current password", false)}
				<div className="grid gap-4 sm:grid-cols-2">
					{field("new", "New password", true)}
					{field("repeated", "Repeat it", true)}
				</div>
				<Problem>{form.error}</Problem>
				<SaveButton {...form} />
			</form>
		</Card>
	);
}

function Sessions({
	sessions,
	onEnd,
}: {
	sessions: Session[];
	/** Without an ID: all others. */
	onEnd: (id?: string) => void;
}) {
	return (
		<Card title="Devices" description="Where you are logged in">
			<ul className="grid max-h-56 gap-3 overflow-y-auto">
				{sessions.map((session) => (
					<li key={session.id} className="flex items-center gap-3 text-sm">
						<div className="min-w-0 flex-1">
							<p className="truncate">{deviceOf(session.userAgent)}</p>
							<p className="truncate text-xs text-muted-foreground">
								{session.ipAddress ?? "Unknown address"}, since{" "}
								{time(session.since)}
							</p>
						</div>
						{session.current ? (
							<Badge variant="secondary">This one</Badge>
						) : (
							<Button
								size="sm"
								variant="outline"
								onClick={() => onEnd(session.id)}
							>
								Log Out
							</Button>
						)}
					</li>
				))}
			</ul>
			{sessions.length > 1 && (
				<Button
					variant="outline"
					className="justify-self-start"
					onClick={() => onEnd()}
				>
					Log Out All Others
				</Button>
			)}
		</Card>
	);
}

const OUTCOMES: Record<Outcome, [string, string]> = {
	success: ["Logged in", "bg-emerald-600 dark:bg-emerald-500"],
	password: ["Wrong password", "bg-destructive"],
	code: ["Wrong code", "bg-destructive"],
};

function LoginHistory({ logins }: { logins: Login[] }) {
	return (
		<section className="overflow-hidden rounded-xl border bg-card">
			<div className="p-4">
				<h2 className="font-medium">Login History</h2>
				<p className="text-sm text-muted-foreground">
					Your last 50 logins and failed attempts within 90 days
				</p>
			</div>
			<div className="max-h-80 overflow-y-auto border-t">
				<Table>
					<TableHeader>
						<TableRow>
							<TableHead className="pl-4">Time</TableHead>
							<TableHead>Result</TableHead>
							<TableHead>Device</TableHead>
							<TableHead className="pr-4">IP address</TableHead>
						</TableRow>
					</TableHeader>
					<TableBody>
						{logins.map((login) => {
							const [name, dot] = OUTCOMES[login.outcome];
							return (
								<TableRow key={login.id}>
									<TableCell className="pl-4 tabular-nums">
										{time(login.time)}
									</TableCell>
									<TableCell>
										<span className="flex items-center gap-2">
											<span className={`size-2 rounded-full ${dot}`} />
											{name}
										</span>
									</TableCell>
									<TableCell>{deviceOf(login.userAgent)}</TableCell>
									<TableCell className="pr-4 text-muted-foreground">
										{login.ipAddress ?? "Unknown"}
									</TableCell>
								</TableRow>
							);
						})}
						{!logins.length && (
							<EmptyRow columns={4}>No logins since this is recorded</EmptyRow>
						)}
					</TableBody>
				</Table>
			</div>
		</section>
	);
}

export function Accounts({
	onProfile,
}: {
	onProfile: (profile: Profile) => void;
}) {
	const { data, error, load, change } = useData<{
		account: Account;
		logins: Login[];
		sessions: Session[];
	}>(API);
	// Its list shows the own account as well.
	const [version, setVersion] = useState(0);
	const changed = () => {
		load();
		setVersion((version) => version + 1);
	};
	if (!data)
		return (
			<>
				<Problem>{error}</Problem>
				{!error && <p className="text-sm text-muted-foreground">Loading</p>}
			</>
		);
	return (
		<div className="grid gap-4">
			<Problem>{error}</Problem>
			<div className="grid gap-4 md:grid-cols-2">
				<ProfileCard
					account={data.account}
					onSaved={(profile) => {
						onProfile(profile);
						changed();
					}}
				/>
				<PasswordCard onSaved={changed} />
				<TwoFactor account={data.account} onChanged={changed} />
				<Sessions
					sessions={data.sessions}
					onEnd={(id) =>
						change(() =>
							request(
								`${API}/sessions${id ? `?id=${encodeURIComponent(id)}` : ""}`,
								{ method: "DELETE" },
							),
						)
					}
				/>
			</div>
			<LoginHistory logins={data.logins} />
			<Admins key={version} own={data.account.id} />
		</div>
	);
}
