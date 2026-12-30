import { type FormEvent, useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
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
import { Textarea } from "@/components/ui/textarea";
import {
	type Kind,
	MAX_DESCRIPTION,
	MAX_TITLE,
	type Placement,
	type PlacementInput,
	parsePlacement,
	SLOTS,
	type Slot,
} from "@/lib/sponsored/model";
import { request } from "./api";
import { DateTime } from "./date-time";
import { FilePicker } from "./file-picker";
import { cropped } from "./picture";
import { Preview } from "./preview";
import { Field, Problem } from "./shared";

const EMPTY: PlacementInput = {
	kind: "card",
	slots: ["proxy", "mcp"],
	title: "",
	description: "",
	url: "",
	enabled: true,
	startsAt: null,
	endsAt: null,
};

/** Creates a placement, or changes `placement`. */
export function Editor({
	placement,
	onClose,
	onSaved,
}: {
	placement: Placement | null;
	onClose: () => void;
	onSaved: () => void;
}) {
	const [value, setValue] = useState<PlacementInput>(placement ?? EMPTY);
	const [file, setFile] = useState<File | null>(null);
	const [picture, setPicture] = useState<{ blob: Blob; url: string } | null>(
		null,
	);
	const [error, setError] = useState("");
	const [busy, setBusy] = useState(false);
	const set = (change: Partial<PlacementInput>) =>
		setValue((value) => ({ ...value, ...change }));

	useEffect(() => {
		if (!file) return setPicture(null);
		let url = "";
		let current = true;
		cropped(file, value.kind).then(
			(blob) => {
				if (!current) return;
				url = URL.createObjectURL(blob);
				setError("");
				setPicture({ blob, url });
			},
			(error: Error) => current && setError(error.message),
		);
		return () => {
			current = false;
			URL.revokeObjectURL(url);
		};
	}, [file, value.kind]);

	// A picture has the shape of its kind.
	const kept =
		placement?.kind === value.kind
			? `/api/sponsored/images/${placement.image}`
			: null;
	const image = picture?.url ?? kept;

	async function save(event: FormEvent) {
		event.preventDefault();
		setError("");
		setBusy(true);
		try {
			const input = parsePlacement(value);
			if (!image) throw new Error("Choose a picture");
			const form = new FormData();
			form.set("placement", JSON.stringify(input));
			if (picture) form.set("image", picture.blob);
			await request(
				`/api/admin/placements${placement ? `/${placement.id}` : ""}`,
				{
					method: placement ? "PUT" : "POST",
					body: form,
				},
			);
			onSaved();
		} catch (error) {
			setError((error as Error).message);
			setBusy(false);
		}
	}

	return (
		<Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
			<DialogContent className="max-h-[calc(100vh-2rem)] overflow-y-auto sm:max-w-3xl">
				<form onSubmit={save} className="grid gap-5">
					<DialogHeader>
						<DialogTitle>
							{placement ? "Edit Placement" : "New Placement"}
						</DialogTitle>
						<DialogDescription>
							The app gets changes when it starts, and every few hours.
						</DialogDescription>
					</DialogHeader>
					<div className="grid gap-5 md:grid-cols-2">
						<div className="grid content-start gap-4">
							<fieldset className="grid gap-2">
								<legend className="mb-2 text-sm font-medium">Type</legend>
								<RadioGroup
									aria-label="Type"
									className="flex gap-4 text-sm"
									value={value.kind}
									onValueChange={(kind: Kind) =>
										set({ kind, slots: Object.keys(SLOTS[kind]) as Slot[] })
									}
								>
									{(["card", "banner"] as Kind[]).map((kind) => (
										<Label key={kind} className="font-normal">
											<RadioGroupItem value={kind} />
											{kind === "card" ? "Card" : "Banner"}
										</Label>
									))}
								</RadioGroup>
							</fieldset>
							<fieldset className="grid gap-2">
								<legend className="mb-2 text-sm font-medium">Shown in</legend>
								<div className="flex flex-wrap gap-4 text-sm">
									{Object.entries(SLOTS[value.kind]).map(([slot, name]) => (
										<Label key={slot} className="font-normal">
											<Checkbox
												checked={value.slots.includes(slot as Slot)}
												onCheckedChange={(checked) =>
													set({
														slots: checked
															? [...value.slots, slot as Slot]
															: value.slots.filter((it) => it !== slot),
													})
												}
											/>
											{name}
										</Label>
									))}
								</div>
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
								id="description"
								label="Description"
								hint={`${value.description.length}/${MAX_DESCRIPTION}`}
							>
								<Textarea
									id="description"
									rows={2}
									value={value.description}
									maxLength={MAX_DESCRIPTION}
									onChange={(event) => set({ description: event.target.value })}
								/>
							</Field>
							<Field id="url" label="Link">
								<Input
									id="url"
									value={value.url}
									placeholder="https://"
									onChange={(event) => set({ url: event.target.value })}
								/>
							</Field>
						</div>
						<div className="grid content-start gap-4">
							<Field
								id="image"
								label={value.kind === "card" ? "Avatar" : "Banner image"}
								hint={value.kind === "card" ? "Square" : "16:9"}
							>
								<FilePicker
									id="image"
									file={file}
									kept={kept !== null}
									onChange={setFile}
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
								<Preview {...value} image={image} />
							</div>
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
