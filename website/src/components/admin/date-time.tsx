import { format } from "date-fns";
import { CalendarIcon } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Calendar } from "@/components/ui/calendar";
import {
	Popover,
	PopoverContent,
	PopoverTrigger,
} from "@/components/ui/popover";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";

const two = (number: number) => String(number).padStart(2, "0");
const HOURS = Array.from({ length: 24 }, (_, hour) => hour);
const MINUTES = Array.from({ length: 12 }, (_, index) => index * 5);

function Part({
	name,
	value,
	options,
	onChange,
}: {
	name: string;
	value: number;
	options: number[];
	onChange: (value: number) => void;
}) {
	// A time that was saved before can lie between the options.
	const all = options.includes(value)
		? options
		: [...options, value].sort((a, b) => a - b);
	return (
		<Select
			value={two(value)}
			onValueChange={(value) => onChange(Number(value))}
		>
			<SelectTrigger aria-label={name} className="flex-1">
				<SelectValue />
			</SelectTrigger>
			<SelectContent className="max-h-60">
				{all.map((option) => (
					<SelectItem key={option} value={two(option)}>
						{two(option)}
					</SelectItem>
				))}
			</SelectContent>
		</Select>
	);
}

/** A day and time in the browser's time zone, or none. */
export function DateTime({
	id,
	value,
	onChange,
}: {
	id: string;
	value: number | null;
	onChange: (value: number | null) => void;
}) {
	const date = value === null ? undefined : new Date(value);

	function change(edit: (date: Date) => void) {
		const changed = date ? new Date(date) : new Date(new Date().setHours(0, 0));
		changed.setSeconds(0, 0);
		edit(changed);
		onChange(changed.getTime());
	}

	return (
		<Popover>
			<PopoverTrigger
				render={
					<Button
						id={id}
						type="button"
						variant="outline"
						className="w-full justify-start px-2.5 font-normal"
					/>
				}
			>
				<CalendarIcon className="text-muted-foreground" />
				{date ? (
					<span className="truncate">{format(date, "d MMM yyyy, HH:mm")}</span>
				) : (
					<span className="text-muted-foreground">Pick a date</span>
				)}
			</PopoverTrigger>
			<PopoverContent className="w-auto gap-3 p-3" align="start">
				<Calendar
					className="p-0"
					mode="single"
					selected={date}
					defaultMonth={date}
					onSelect={(day) =>
						day &&
						change((date) =>
							date.setFullYear(
								day.getFullYear(),
								day.getMonth(),
								day.getDate(),
							),
						)
					}
				/>
				<div className="flex items-center gap-2">
					<Part
						name="Hour"
						value={date?.getHours() ?? 0}
						options={HOURS}
						onChange={(hour) => change((date) => date.setHours(hour))}
					/>
					:
					<Part
						name="Minute"
						value={date?.getMinutes() ?? 0}
						options={MINUTES}
						onChange={(minute) => change((date) => date.setMinutes(minute))}
					/>
					<Button
						type="button"
						variant="ghost"
						disabled={!date}
						onClick={() => onChange(null)}
					>
						Clear
					</Button>
				</div>
			</PopoverContent>
		</Popover>
	);
}
