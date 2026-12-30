import {
	type Activity,
	type Count,
	DAYS,
	fill,
	MONTHS,
} from "@/lib/activity/model";
import { BarChart, dateLabel, type Point } from "./chart";
import { Problem, Tile, useData } from "./shared";

const points = (counts: Count[]): Point[] =>
	counts.map(({ day, count }) => ({ label: dateLabel(day), value: count }));

const peak = (counts: Count[]) =>
	`Peak ${Math.max(...counts.map(({ count }) => count)).toLocaleString()}`;

export function ActiveUsers() {
	const { data, error } = useData<Activity>("/api/admin/activity");
	const now = Date.now();
	const days = fill(data?.days ?? [], "day", DAYS, now);
	const months = fill(data?.months ?? [], "month", MONTHS, now);
	const last = (counts: Count[], ago: number) =>
		counts[counts.length - 1 - ago].count.toLocaleString();
	const shown = (value: string) => (data ? value : "-");

	return (
		<div className="grid gap-4">
			<p className="text-sm text-muted-foreground">
				Apps that ran on that day or in that month. Not counted are Flatpak and
				those whose users turned it off.
			</p>
			<Problem>{error}</Problem>
			<div className="grid gap-4 sm:grid-cols-2">
				<Tile
					name="Today"
					value={shown(last(days, 0))}
					note={shown(`Yesterday ${last(days, 1)}`)}
				/>
				<Tile
					name="This month"
					value={shown(last(months, 0))}
					note={shown(`Last month ${last(months, 1)}`)}
				/>
			</div>
			<div className="grid gap-4 md:grid-cols-2">
				<BarChart
					title="Daily active users"
					summary={peak(days)}
					points={points(days)}
				/>
				<BarChart
					title="Monthly active users"
					summary={peak(months)}
					points={points(months)}
				/>
			</div>
			<p className="text-xs text-muted-foreground">
				Days and months begin at midnight UTC
			</p>
		</div>
	);
}
