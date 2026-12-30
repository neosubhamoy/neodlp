import { KeyRound, Plus, ShieldOff, Trash2 } from "lucide-react";
import { useState } from "react";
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
import { type AccountInList, MIN_PASSWORD } from "@/lib/accounts/model";
import { send } from "./api";
import { ConfirmPassword } from "./confirm-password";
import { EmptyRow, Field, Problem, time, useData } from "./shared";

const API = "/api/admin/accounts";

type Action = "add" | "password" | "two-factor" | "remove";

function PasswordField({ label }: { label: string }) {
	return (
		<Field
			id="new-password"
			label={label}
			hint={`At least ${MIN_PASSWORD} characters`}
		>
			<Input
				id="new-password"
				name="password"
				type="password"
				autoComplete="new-password"
				minLength={MIN_PASSWORD}
				maxLength={128}
				required
			/>
		</Field>
	);
}

/** Everyone who may use the dashboard. */
export function Admins({ own }: { own: string }) {
	const { data, error, load } = useData<{ accounts: AccountInList[] }>(API);
	const [doing, setDoing] = useState<{
		action: Action;
		to?: AccountInList;
	} | null>(null);
	const accounts = data?.accounts ?? [];
	const name = doing?.to?.name;
	const url = `${API}/${doing?.to?.id}`;
	const close = () => setDoing(null);

	return (
		<section className="overflow-hidden rounded-xl border bg-card">
			<div className="flex flex-wrap items-center justify-between gap-2 p-4">
				<div>
					<h2 className="font-medium">Admins</h2>
					<p className="text-sm text-muted-foreground">
						All of them can do everything here, also manage each other
					</p>
				</div>
				<Button onClick={() => setDoing({ action: "add" })}>
					<Plus /> New Admin
				</Button>
			</div>
			{error && (
				<div className="px-4 pb-4">
					<Problem>{error}</Problem>
				</div>
			)}
			<div className="border-t">
				<Table>
					<TableHeader>
						<TableRow>
							<TableHead className="pl-4">Admin</TableHead>
							<TableHead>Two-factor</TableHead>
							<TableHead>Last login</TableHead>
							<TableHead>Added</TableHead>
							<TableHead>
								<span className="sr-only">Actions</span>
							</TableHead>
						</TableRow>
					</TableHeader>
					<TableBody>
						{accounts.map((it) => (
							<TableRow key={it.id}>
								<TableCell className="max-w-72 pl-4">
									<p className="flex items-center gap-2 font-medium">
										<span className="truncate">{it.name}</span>
										{it.id === own && <Badge variant="secondary">You</Badge>}
									</p>
									<p className="truncate text-xs text-muted-foreground">
										{it.email}
									</p>
								</TableCell>
								<TableCell>
									<Badge variant={it.twoFactorEnabled ? "default" : "outline"}>
										{it.twoFactorEnabled ? "On" : "Off"}
									</Badge>
								</TableCell>
								<TableCell className="text-muted-foreground">
									{it.lastLogin === null ? "-" : time(it.lastLogin)}
								</TableCell>
								<TableCell className="text-muted-foreground">
									{time(it.createdAt)}
								</TableCell>
								<TableCell>
									{it.id !== own && (
										<div className="flex justify-end gap-1 pr-2">
											{it.twoFactorEnabled && (
												<Button
													variant="ghost"
													size="icon-sm"
													title="Turn off two-factor authentication"
													aria-label={`Turn off two-factor authentication of ${it.name}`}
													onClick={() =>
														setDoing({ action: "two-factor", to: it })
													}
												>
													<ShieldOff />
												</Button>
											)}
											<Button
												variant="ghost"
												size="icon-sm"
												title="Set a new password"
												aria-label={`Set a new password for ${it.name}`}
												onClick={() => setDoing({ action: "password", to: it })}
											>
												<KeyRound />
											</Button>
											<Button
												variant="ghost"
												size="icon-sm"
												title="Remove"
												aria-label={`Remove ${it.name}`}
												onClick={() => setDoing({ action: "remove", to: it })}
											>
												<Trash2 />
											</Button>
										</div>
									)}
								</TableCell>
							</TableRow>
						))}
						{!accounts.length && (
							<EmptyRow columns={5}>
								{error ? "Not loaded" : "Loading"}
							</EmptyRow>
						)}
					</TableBody>
				</Table>
			</div>
			{doing?.action === "add" && (
				<ConfirmPassword
					title="New Admin"
					note="Tell them the password yourself. They can change it after logging in."
					action="Add"
					onClose={close}
					onConfirm={async (confirm, form) => {
						await send("POST", API, { ...Object.fromEntries(form), confirm });
						load();
					}}
				>
					<Field id="new-name" label="Name">
						<Input
							id="new-name"
							name="name"
							autoComplete="off"
							maxLength={60}
							required
						/>
					</Field>
					<Field id="new-email" label="Email">
						<Input
							id="new-email"
							name="email"
							type="email"
							autoComplete="off"
							required
						/>
					</Field>
					<PasswordField label="Their password" />
				</ConfirmPassword>
			)}
			{doing?.action === "password" && (
				<ConfirmPassword
					title={`New Password for ${name}`}
					note="They are logged out everywhere. Tell them the password yourself."
					action="Set Password"
					onClose={close}
					onConfirm={async (confirm, form) => {
						await send("PUT", url, {
							password: form.get("password"),
							confirm,
						});
						load();
					}}
				>
					<PasswordField label="Their new password" />
				</ConfirmPassword>
			)}
			{doing?.action === "two-factor" && (
				<ConfirmPassword
					title={`Turn Off Two-Factor Authentication of ${name}?`}
					note="For someone who lost their device and backup codes. They are logged out everywhere, and can set it up again."
					action="Turn Off"
					destructive
					onClose={close}
					onConfirm={async (confirm) => {
						await send("PUT", url, { twoFactor: false, confirm });
						load();
					}}
				/>
			)}
			{doing?.action === "remove" && (
				<ConfirmPassword
					title={`Remove ${name}?`}
					note="They are logged out everywhere and can't log in anymore. What they created stays."
					action="Remove"
					destructive
					onClose={close}
					onConfirm={async (confirm) => {
						await send("DELETE", url, { confirm });
						load();
					}}
				/>
			)}
		</section>
	);
}
