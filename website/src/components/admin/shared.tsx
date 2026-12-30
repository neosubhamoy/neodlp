/** What the tabs of the dashboard have in common. */

import { type ReactNode, useCallback, useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { TableCell, TableRow } from "@/components/ui/table";
import { type Status, statusOf, type Validity } from "@/lib/input";
import { request } from "./api";

/** Loads `url`, and again after every change. */
export function useData<T>(url: string) {
	const [data, setData] = useState<T | null>(null);
	const [error, setError] = useState("");
	const load = useCallback(async () => {
		try {
			setData(await request<T>(url));
			setError("");
		} catch (error) {
			setError((error as Error).message);
		}
	}, [url]);
	useEffect(() => {
		load();
	}, [load]);
	async function change(action: () => Promise<unknown>) {
		try {
			await action();
			await load();
		} catch (error) {
			setError((error as Error).message);
		}
	}
	return { data, error, load, change };
}

const STATUS: Record<Status, [string, string]> = {
	active: ["Active", "bg-emerald-600 dark:bg-emerald-500"],
	scheduled: ["Scheduled", "bg-amber-500"],
	ended: ["Ended", "bg-destructive"],
	off: ["Off", "bg-muted-foreground"],
};

export const time = (value: number) =>
	new Date(value).toLocaleString(undefined, {
		dateStyle: "medium",
		timeStyle: "short",
	});

function dates({ startsAt, endsAt }: Validity): string {
	if (startsAt !== null && endsAt !== null)
		return `${time(startsAt)} - ${time(endsAt)}`;
	if (startsAt !== null) return `From ${time(startsAt)}`;
	return endsAt === null ? "Always" : `Until ${time(endsAt)}`;
}

/** The cells for "Status" and "Validity". */
export function ValidityCells({ of }: { of: Validity }) {
	const [status, dot] = STATUS[statusOf(of, Date.now())];
	return (
		<>
			<TableCell>
				<span className="flex items-center gap-2">
					<span className={`size-2 rounded-full ${dot}`} />
					{status}
				</span>
			</TableCell>
			<TableCell className="max-w-44 text-xs whitespace-normal text-muted-foreground">
				{dates(of)}
			</TableCell>
		</>
	);
}

export function EmptyRow({
	columns,
	children,
}: {
	columns: number;
	children: ReactNode;
}) {
	return (
		<TableRow>
			<TableCell
				colSpan={columns}
				className="h-24 text-center text-muted-foreground"
			>
				{children}
			</TableCell>
		</TableRow>
	);
}

export function Problem({ children }: { children: string }) {
	return (
		children && (
			<p role="alert" className="text-sm text-destructive">
				{children}
			</p>
		)
	);
}

export function Card({
	title,
	description,
	children,
}: {
	title: string;
	description: string;
	children: ReactNode;
}) {
	return (
		<section className="grid content-start gap-4 rounded-xl border bg-card p-4">
			<div>
				<h2 className="font-medium">{title}</h2>
				<p className="text-sm text-muted-foreground">{description}</p>
			</div>
			{children}
		</section>
	);
}

export function Tile({
	name,
	value,
	note,
}: {
	name: string;
	value: string;
	note?: string;
}) {
	return (
		<div className="rounded-xl border bg-card p-4">
			<p className="text-sm text-muted-foreground">{name}</p>
			<p className="text-2xl font-semibold">{value}</p>
			{note && <p className="text-xs text-muted-foreground">{note}</p>}
		</div>
	);
}

export function Field({
	id,
	label,
	hint,
	children,
}: {
	id: string;
	label: string;
	hint?: string;
	children: ReactNode;
}) {
	return (
		<div className="grid content-start gap-2">
			<div className="flex items-baseline justify-between">
				<Label htmlFor={id}>{label}</Label>
				{hint && <span className="text-xs text-muted-foreground">{hint}</span>}
			</div>
			{children}
		</div>
	);
}

/** Asks before the item with this title is deleted. Closed without a title. */
export function ConfirmDelete({
	title,
	note,
	onClose,
	onDelete,
}: {
	title: string | undefined;
	note: string;
	onClose: () => void;
	onDelete: () => void;
}) {
	return (
		<Dialog
			open={title !== undefined}
			onOpenChange={(open) => !open && onClose()}
		>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>Delete {title}?</DialogTitle>
					<DialogDescription>{note}</DialogDescription>
				</DialogHeader>
				<DialogFooter>
					<Button variant="outline" onClick={onClose}>
						Cancel
					</Button>
					<Button variant="destructive" onClick={onDelete}>
						Delete
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
