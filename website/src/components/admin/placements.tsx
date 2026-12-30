import { Pencil, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { DAYS, fill } from "@/lib/activity/model";
import { statusOf } from "@/lib/input";
import {
	type DayStat,
	type PlacementWithTotals,
	SLOTS,
} from "@/lib/sponsored/model";
import { request } from "./api";
import { BarChart, dateLabel, type Point } from "./chart";
import { Editor } from "./editor";
import {
	ConfirmDelete,
	EmptyRow,
	Problem,
	Tile,
	useData,
	ValidityCells,
} from "./shared";

const API = "/api/admin/placements";

const names: Record<string, string> = { ...SLOTS.banner, ...SLOTS.card };

const rate = (clicks: number, impressions: number) =>
	impressions ? `${((clicks / impressions) * 100).toFixed(2)}%` : "-";

/** The last days, also those without numbers. */
function perDay(
	stats: DayStat[],
	measure: "impressions" | "clicks",
): { points: Point[]; summary: string } {
	const sums = new Map<string, number>();
	for (const stat of stats)
		sums.set(stat.day, (sums.get(stat.day) ?? 0) + stat[measure]);
	const days = fill(
		[...sums].map(([day, count]) => ({ day, count })),
		"day",
		DAYS,
		Date.now(),
	);
	const total = days.reduce((sum, { count }) => sum + count, 0);
	return {
		points: days.map(({ day, count }) => ({
			label: dateLabel(day),
			value: count,
		})),
		summary: `${total.toLocaleString()} in ${DAYS} days`,
	};
}

export function Placements() {
	const { data, error, load, change } = useData<{
		placements: PlacementWithTotals[];
		days: DayStat[];
	}>(API);
	const [selected, setSelected] = useState<string | null>(null);
	const [editing, setEditing] = useState<PlacementWithTotals | "new" | null>(
		null,
	);
	const [deleting, setDeleting] = useState<PlacementWithTotals | null>(null);

	const turn = (placement: PlacementWithTotals, enabled: boolean) =>
		change(() => {
			const form = new FormData();
			form.set("placement", JSON.stringify({ ...placement, enabled }));
			return request(`${API}/${placement.id}`, { method: "PUT", body: form });
		});

	const placements = data?.placements ?? [];
	const chosen = placements.find(({ id }) => id === selected);
	const counted = chosen ? [chosen] : placements;
	const sum = (measure: "impressions" | "clicks") =>
		counted.reduce((sum, placement) => sum + placement[measure], 0);
	const [impressions, clicks] = [sum("impressions"), sum("clicks")];
	const days = (data?.days ?? []).filter(
		({ placementId }) => !chosen || placementId === chosen.id,
	);
	const now = Date.now();
	const active = placements.filter((it) => statusOf(it, now) === "active");

	return (
		<div className="flex flex-col gap-6">
			<Problem>{error}</Problem>
			<section className="grid gap-4">
				<div className="flex flex-wrap items-center justify-between gap-2">
					<p className="flex h-6 items-center gap-2 text-sm text-muted-foreground">
						{chosen ? (
							<>
								Numbers of {chosen.title}
								<Button
									size="xs"
									variant="outline"
									onClick={() => setSelected(null)}
								>
									Show All
								</Button>
							</>
						) : (
							"Numbers of all placements"
						)}
					</p>
					<Button onClick={() => setEditing("new")}>
						<Plus /> New Placement
					</Button>
				</div>
				<div className="grid grid-cols-2 gap-4 md:grid-cols-4">
					<Tile name="Active placements" value={String(active.length)} />
					<Tile name="Impressions" value={impressions.toLocaleString()} />
					<Tile name="Clicks" value={clicks.toLocaleString()} />
					<Tile name="Click rate" value={rate(clicks, impressions)} />
				</div>
				<div className="grid gap-4 md:grid-cols-2">
					<BarChart
						title="Impressions per day"
						{...perDay(days, "impressions")}
					/>
					<BarChart title="Clicks per day" {...perDay(days, "clicks")} />
				</div>
			</section>

			<section className="overflow-hidden rounded-xl border bg-card">
				<Table>
					<TableHeader>
						<TableRow>
							<TableHead className="pl-4">Placement</TableHead>
							<TableHead>Status</TableHead>
							<TableHead>Validity</TableHead>
							<TableHead className="text-right">Impressions</TableHead>
							<TableHead className="text-right">Clicks</TableHead>
							<TableHead className="text-right">Rate</TableHead>
							<TableHead>On</TableHead>
							<TableHead>
								<span className="sr-only">Actions</span>
							</TableHead>
						</TableRow>
					</TableHeader>
					<TableBody>
						{placements.map((placement) => {
							return (
								<TableRow
									key={placement.id}
									data-state={
										placement.id === selected ? "selected" : undefined
									}
								>
									<TableCell className="pl-4">
										<div className="flex items-center gap-3">
											<img
												src={`/api/sponsored/images/${placement.image}`}
												alt=""
												className={
													placement.kind === "card"
														? "size-10 rounded-full"
														: "h-10 rounded-md"
												}
											/>
											<div className="grid justify-items-start gap-1">
												<button
													type="button"
													className="max-w-60 truncate font-medium hover:underline"
													title="Show only its numbers"
													onClick={() => setSelected(placement.id)}
												>
													{placement.title}
												</button>
												<div className="flex flex-wrap gap-1">
													<Badge variant="secondary">
														{placement.kind === "card" ? "Card" : "Banner"}
													</Badge>
													{placement.slots.map((slot) => (
														<Badge key={slot} variant="outline">
															{names[slot]}
														</Badge>
													))}
												</div>
											</div>
										</div>
									</TableCell>
									<ValidityCells of={placement} />
									<TableCell className="text-right tabular-nums">
										{placement.impressions.toLocaleString()}
									</TableCell>
									<TableCell className="text-right tabular-nums">
										{placement.clicks.toLocaleString()}
									</TableCell>
									<TableCell className="text-right tabular-nums">
										{rate(placement.clicks, placement.impressions)}
									</TableCell>
									<TableCell>
										<Switch
											aria-label={`Show ${placement.title}`}
											checked={placement.enabled}
											onCheckedChange={(enabled) => turn(placement, enabled)}
										/>
									</TableCell>
									<TableCell>
										<div className="flex justify-end gap-1 pr-2">
											<Button
												variant="ghost"
												size="icon-sm"
												aria-label={`Edit ${placement.title}`}
												onClick={() => setEditing(placement)}
											>
												<Pencil />
											</Button>
											<Button
												variant="ghost"
												size="icon-sm"
												aria-label={`Delete ${placement.title}`}
												onClick={() => setDeleting(placement)}
											>
												<Trash2 />
											</Button>
										</div>
									</TableCell>
								</TableRow>
							);
						})}
						{!placements.length && (
							<EmptyRow columns={8}>
								{data ? "No placements yet" : error ? "Not loaded" : "Loading"}
							</EmptyRow>
						)}
					</TableBody>
				</Table>
			</section>

			{editing && (
				<Editor
					placement={editing === "new" ? null : editing}
					onClose={() => setEditing(null)}
					onSaved={() => {
						setEditing(null);
						load();
					}}
				/>
			)}
			<ConfirmDelete
				title={deleting?.title}
				note="Its numbers are deleted too. Turn it off instead to keep them."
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
