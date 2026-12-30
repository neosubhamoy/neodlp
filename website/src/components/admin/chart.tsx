import { useState } from "react";

export interface Point {
	/** What it stands for, such as "30 Dec". */
	label: string;
	value: number;
}

/** For a day such as 2026-12-30, or a month such as 2026-12. */
export const dateLabel = (day: string) =>
	new Date(day).toLocaleDateString(undefined, {
		...(day.length > 7 ? { day: "numeric" } : { year: "numeric" }),
		month: "short",
		timeZone: "UTC",
	});

/** The next round number, so that the axis has a clean end. */
export function roundUp(value: number): number {
	if (value <= 4) return 4;
	const size = 10 ** Math.floor(Math.log10(value));
	const step = [1, 2, 4, 6, 8, 10].find((step) => step * size >= value) ?? 10;
	return step * size;
}

/** One measure over time. Two measures of different size get a chart each. */
export function BarChart({
	title,
	summary,
	points,
}: {
	title: string;
	/** Shown while no bar is pointed at. */
	summary: string;
	points: Point[];
}) {
	const [hovered, setHovered] = useState<number | null>(null);
	const max = roundUp(Math.max(0, ...points.map((point) => point.value)));
	const shown = hovered === null ? null : points[hovered];
	return (
		<figure className="rounded-xl border bg-card p-4">
			<figcaption className="flex items-baseline justify-between gap-2 text-sm">
				<span className="font-medium">{title}</span>
				<span className="text-xs text-muted-foreground tabular-nums">
					{shown ? `${shown.label}: ${shown.value.toLocaleString()}` : summary}
				</span>
			</figcaption>
			<div className="mt-4 flex gap-2">
				<div className="flex h-32 w-10 flex-col justify-between text-right text-[11px] leading-none text-muted-foreground tabular-nums">
					{[max, max / 2, 0].map((tick) => (
						<span key={tick}>{tick.toLocaleString()}</span>
					))}
				</div>
				<div className="min-w-0 flex-1">
					<div
						className="relative flex h-32 border-b"
						onPointerLeave={() => setHovered(null)}
					>
						<div className="pointer-events-none absolute inset-x-0 top-0 border-t" />
						<div className="pointer-events-none absolute inset-x-0 top-1/2 border-t" />
						{points.map((point, index) => (
							// The whole column can be pointed at, however small its bar is.
							<div
								key={point.label}
								role="img"
								aria-label={`${point.label}: ${point.value}`}
								onPointerEnter={() => setHovered(index)}
								className={`relative flex min-w-0 flex-1 items-end justify-center px-px ${hovered === index ? "bg-muted" : ""}`}
							>
								<div
									className="w-full max-w-6 rounded-t-[4px] bg-[#257de0] dark:bg-[#338ced]"
									style={{
										height: `${(point.value / max) * 100}%`,
										minHeight: point.value ? 2 : 0,
									}}
								/>
							</div>
						))}
					</div>
					<div className="mt-1.5 flex justify-between text-[11px] text-muted-foreground">
						<span>{points[0]?.label}</span>
						<span>{points[points.length - 1]?.label}</span>
					</div>
				</div>
			</div>
		</figure>
	);
}
