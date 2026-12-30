import {
	CircleCheck,
	Info,
	Pencil,
	Plus,
	Trash2,
	TriangleAlert,
	X,
} from "lucide-react";
import { type FormEvent, useState } from "react";
import { Badge } from "@/components/ui/badge";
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
import { Label } from "@/components/ui/label";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { Textarea } from "@/components/ui/textarea";
import {
	type Announcement,
	type AnnouncementInput,
	LEVELS,
	type Level,
	MAX_MESSAGE,
	MAX_TITLE,
	parseAnnouncement,
} from "@/lib/announcements/model";
import { request, send } from "./api";
import { DateTime } from "./date-time";
import {
	ConfirmDelete,
	EmptyRow,
	Field,
	Problem,
	useData,
	ValidityCells,
} from "./shared";

const API = "/api/admin/announcements";

const store = (
	method: "POST" | "PUT",
	announcement: AnnouncementInput,
	id?: string,
) => send(method, id ? `${API}/${id}` : API, announcement);

const LOOK: Record<Level, [typeof Info, string]> = {
	info: [Info, "text-blue-600 dark:text-blue-400"],
	success: [CircleCheck, "text-emerald-600 dark:text-emerald-400"],
	warning: [TriangleAlert, "text-amber-600 dark:text-amber-400"],
};

/** How the app shows it, see `crates/app/src/widgets/announcement.rs`. */
function Preview({ level, title, message, url }: AnnouncementInput) {
	const [Icon, color] = LOOK[level];
	return (
		<div className="relative flex gap-3 rounded-lg border bg-card py-3 pr-10 pl-4 text-sm">
			<Icon className={`mt-0.5 size-4 shrink-0 ${color}`} />
			<div className="grid min-w-0 justify-items-start gap-0.5">
				<p className={`max-w-full truncate font-medium ${color}`}>
					{title || "Title"}
				</p>
				<p className="max-w-full break-words text-muted-foreground">
					{message || "Message"}
				</p>
				{url && (
					<span className="mt-1.5 rounded-md border px-2.5 py-1 text-xs font-medium">
						Learn More
					</span>
				)}
			</div>
			<X className="absolute top-3 right-3 size-4 text-muted-foreground" />
		</div>
	);
}

const EMPTY: AnnouncementInput = {
	level: "info",
	title: "",
	message: "",
	url: null,
	enabled: true,
	startsAt: null,
	endsAt: null,
};

/** Creates an announcement, or changes `announcement`. */
function Editor({
	announcement,
	onClose,
	onSaved,
}: {
	announcement: Announcement | null;
	onClose: () => void;
	onSaved: () => void;
}) {
	const [value, setValue] = useState<AnnouncementInput>(announcement ?? EMPTY);
	const [error, setError] = useState("");
	const [busy, setBusy] = useState(false);
	const set = (change: Partial<AnnouncementInput>) =>
		setValue((value) => ({ ...value, ...change }));

	async function save(event: FormEvent) {
		event.preventDefault();
		setError("");
		setBusy(true);
		try {
			const input = parseAnnouncement(value);
			await store(announcement ? "PUT" : "POST", input, announcement?.id);
			onSaved();
		} catch (error) {
			setError((error as Error).message);
			setBusy(false);
		}
	}

	return (
		<Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
			<DialogContent className="max-h-[calc(100vh-2rem)] overflow-y-auto sm:max-w-xl">
				<form onSubmit={save} className="grid gap-5">
					<DialogHeader>
						<DialogTitle>
							{announcement ? "Edit Announcement" : "New Announcement"}
						</DialogTitle>
						<DialogDescription>
							Shown below the app's search box. Who closed it won't see it
							again, also after changes.
						</DialogDescription>
					</DialogHeader>
					<div className="grid gap-4">
						<fieldset>
							<legend className="mb-3 text-sm font-medium">Type</legend>
							<RadioGroup
								aria-label="Type"
								className="flex gap-4"
								value={value.level}
								onValueChange={(level: Level) => set({ level })}
							>
								{Object.entries(LEVELS).map(([level, name]) => (
									<Label key={level} className="font-normal">
										<RadioGroupItem value={level} />
										{name}
									</Label>
								))}
							</RadioGroup>
						</fieldset>
						<Field
							id="title"
							label="Title"
							hint={`${value.title.length}/${MAX_TITLE}`}
						>
							<Input
								id="title"
								value={value.title}
								maxLength={MAX_TITLE}
								onChange={(event) => set({ title: event.target.value })}
							/>
						</Field>
						<Field
							id="message"
							label="Message"
							hint={`${value.message.length}/${MAX_MESSAGE}`}
						>
							<Textarea
								id="message"
								rows={3}
								value={value.message}
								maxLength={MAX_MESSAGE}
								onChange={(event) => set({ message: event.target.value })}
							/>
						</Field>
						<Field id="url" label="Link" hint="Optional">
							<Input
								id="url"
								value={value.url ?? ""}
								placeholder="https://"
								onChange={(event) => set({ url: event.target.value || null })}
							/>
						</Field>
						<div className="grid gap-4 sm:grid-cols-2">
							<Field id="starts" label="Starts" hint="Optional">
								<DateTime
									id="starts"
									value={value.startsAt}
									onChange={(startsAt) => set({ startsAt })}
								/>
							</Field>
							<Field id="ends" label="Ends" hint="Optional">
								<DateTime
									id="ends"
									value={value.endsAt}
									onChange={(endsAt) => set({ endsAt })}
								/>
							</Field>
						</div>
						<div className="flex items-center gap-2">
							<Switch
								id="enabled"
								checked={value.enabled}
								onCheckedChange={(enabled) => set({ enabled })}
							/>
							<Label htmlFor="enabled">Turned on</Label>
						</div>
						<div className="grid gap-2">
							<p className="text-sm font-medium">Preview</p>
							<Preview {...value} />
						</div>
					</div>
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
						<Button type="submit" disabled={busy}>
							{busy ? "Saving" : "Save"}
						</Button>
					</DialogFooter>
				</form>
			</DialogContent>
		</Dialog>
	);
}

export function Announcements() {
	const { data, error, load, change } = useData<{
		announcements: Announcement[];
	}>(API);
	const [editing, setEditing] = useState<Announcement | "new" | null>(null);
	const [deleting, setDeleting] = useState<Announcement | null>(null);
	const announcements = data?.announcements ?? [];

	return (
		<div className="grid gap-4">
			<div className="flex flex-wrap items-center justify-between gap-2">
				<p className="text-sm text-muted-foreground">
					The app shows the newest active one that its user didn't close
				</p>
				<Button onClick={() => setEditing("new")}>
					<Plus /> New Announcement
				</Button>
			</div>
			<Problem>{error}</Problem>
			<section className="overflow-hidden rounded-xl border bg-card">
				<Table>
					<TableHeader>
						<TableRow>
							<TableHead className="pl-4">Announcement</TableHead>
							<TableHead>Type</TableHead>
							<TableHead>Status</TableHead>
							<TableHead>Validity</TableHead>
							<TableHead>On</TableHead>
							<TableHead>
								<span className="sr-only">Actions</span>
							</TableHead>
						</TableRow>
					</TableHeader>
					<TableBody>
						{announcements.map((it) => (
							<TableRow key={it.id}>
								<TableCell className="max-w-80 pl-4">
									<p className="truncate font-medium">{it.title}</p>
									<p className="truncate text-xs text-muted-foreground">
										{it.message}
									</p>
								</TableCell>
								<TableCell>
									<Badge variant="secondary">{LEVELS[it.level]}</Badge>
								</TableCell>
								<ValidityCells of={it} />
								<TableCell>
									<Switch
										aria-label={`Show ${it.title}`}
										checked={it.enabled}
										onCheckedChange={(enabled) =>
											change(() => store("PUT", { ...it, enabled }, it.id))
										}
									/>
								</TableCell>
								<TableCell>
									<div className="flex justify-end gap-1 pr-2">
										<Button
											variant="ghost"
											size="icon-sm"
											aria-label={`Edit ${it.title}`}
											onClick={() => setEditing(it)}
										>
											<Pencil />
										</Button>
										<Button
											variant="ghost"
											size="icon-sm"
											aria-label={`Delete ${it.title}`}
											onClick={() => setDeleting(it)}
										>
											<Trash2 />
										</Button>
									</div>
								</TableCell>
							</TableRow>
						))}
						{!announcements.length && (
							<EmptyRow columns={6}>
								{data
									? "No announcements yet"
									: error
										? "Not loaded"
										: "Loading"}
							</EmptyRow>
						)}
					</TableBody>
				</Table>
			</section>
			{editing && (
				<Editor
					announcement={editing === "new" ? null : editing}
					onClose={() => setEditing(null)}
					onSaved={() => {
						setEditing(null);
						load();
					}}
				/>
			)}
			<ConfirmDelete
				title={deleting?.title}
				note="The app stops showing it. Turn it off instead to keep it here."
				onClose={() => setDeleting(null)}
				onDelete={() => {
					const id = deleting?.id;
					setDeleting(null);
					change(() => request(`${API}/${id}`, { method: "DELETE" }));
				}}
			/>
		</div>
	);
}
