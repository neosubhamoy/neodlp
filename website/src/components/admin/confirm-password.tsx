import { type FormEvent, type ReactNode, useState } from "react";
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
import { Field, Problem } from "./shared";

/** Asks for the password of who is logged in, and closes once `onConfirm` worked. */
export function ConfirmPassword({
	title,
	note,
	action,
	destructive = false,
	children,
	onClose,
	onConfirm,
}: {
	title: string;
	note: string;
	/** What the button says. */
	action: string;
	destructive?: boolean;
	/** More fields above the password. */
	children?: ReactNode;
	onClose: () => void;
	onConfirm: (password: string, form: FormData) => Promise<unknown>;
}) {
	const [error, setError] = useState("");
	const [busy, setBusy] = useState(false);

	async function submit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		// The dialog isn't part of the form around it, but React passes events on.
		event.stopPropagation();
		const form = new FormData(event.currentTarget);
		setBusy(true);
		setError("");
		try {
			await onConfirm(String(form.get("confirm")), form);
			onClose();
		} catch (error) {
			setError((error as Error).message);
			setBusy(false);
		}
	}

	return (
		<Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
			<DialogContent className="sm:max-w-md">
				<form onSubmit={submit} className="grid gap-5">
					<DialogHeader>
						<DialogTitle>{title}</DialogTitle>
						<DialogDescription>{note}</DialogDescription>
					</DialogHeader>
					{children}
					<Field id="confirm" label="Your password">
						<Input
							id="confirm"
							name="confirm"
							type="password"
							autoComplete="current-password"
							required
						/>
					</Field>
					<Problem>{error}</Problem>
					<DialogFooter>
						<Button
							type="button"
							variant="outline"
							disabled={busy}
							onClick={onClose}
						>
							Cancel
						</Button>
						<Button
							type="submit"
							variant={destructive ? "destructive" : "default"}
							disabled={busy}
						>
							{busy ? "Please wait" : action}
						</Button>
					</DialogFooter>
				</form>
			</DialogContent>
		</Dialog>
	);
}
