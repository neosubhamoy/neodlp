import { ExternalLink } from "lucide-react";
import type { PlacementInput } from "@/lib/sponsored/model";

function Sponsored() {
	return (
		<span className="absolute top-3 right-3 rounded-full border border-primary px-2 text-xs font-medium">
			Sponsored
		</span>
	);
}

/** How the app shows a placement, see `crates/app/src/widgets/sponsored.rs`. */
export function Preview({
	kind,
	title,
	description,
	image,
}: Pick<PlacementInput, "kind" | "title" | "description"> & {
	image: string | null;
}) {
	const heading = (
		<p className="flex min-w-0 items-center gap-1.5 pr-22 text-sm font-semibold">
			<span className="truncate">{title || "Title"}</span>
			<ExternalLink className="size-3 shrink-0 text-muted-foreground" />
		</p>
	);
	const text = (
		<p className="break-words text-xs text-muted-foreground">
			{description || "Description"}
		</p>
	);
	if (kind === "card")
		return (
			<div className="relative flex items-center gap-4 rounded-xl border bg-card p-4">
				{image ? (
					<img src={image} alt="" className="size-11 rounded-full" />
				) : (
					<div className="size-11 shrink-0 rounded-full bg-muted" />
				)}
				<div className="grid min-w-0 flex-1 gap-1">
					{heading}
					{text}
				</div>
				<Sponsored />
			</div>
		);
	return (
		<div className="relative grid w-74 max-w-full gap-2.5 rounded-xl border bg-card p-3">
			<div className="grid min-w-0 gap-1">
				{heading}
				{text}
			</div>
			<Sponsored />
			{image ? (
				<img
					src={image}
					alt=""
					className="aspect-video w-full rounded-lg object-cover"
				/>
			) : (
				<div className="aspect-video w-full rounded-lg bg-muted" />
			)}
		</div>
	);
}
