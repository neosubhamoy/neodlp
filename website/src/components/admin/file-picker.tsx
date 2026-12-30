import { ImageUpIcon } from "lucide-react";
import { type DragEvent, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

const TYPES = ["image/png", "image/jpeg", "image/webp"];

/** Takes a picture by clicking or dropping. `kept` tells that there is one already. */
export function FilePicker({
	id,
	file,
	kept,
	onChange,
}: {
	id: string;
	file: File | null;
	kept: boolean;
	onChange: (file: File) => void;
}) {
	const input = useRef<HTMLInputElement>(null);
	const [over, setOver] = useState(false);

	function drop(event: DragEvent) {
		event.preventDefault();
		setOver(false);
		const dropped = event.dataTransfer.files[0];
		if (dropped && TYPES.includes(dropped.type)) onChange(dropped);
	}

	return (
		<>
			<Button
				id={id}
				type="button"
				variant="outline"
				className={cn(
					"h-20 w-full flex-col gap-1 border-dashed font-normal",
					over && "border-primary bg-muted",
				)}
				onClick={() => input.current?.click()}
				onDragOver={(event) => {
					event.preventDefault();
					setOver(true);
				}}
				onDragLeave={() => setOver(false)}
				onDrop={drop}
			>
				<ImageUpIcon className="size-5 text-muted-foreground" />
				<span className="max-w-full truncate">
					{file?.name ?? (kept ? "Replace the picture" : "Choose a picture")}
				</span>
				<span className="text-xs text-muted-foreground">
					Click or drop a PNG, JPEG or WebP
				</span>
			</Button>
			{/* Only opens the system's dialog. */}
			<input
				ref={input}
				type="file"
				hidden
				accept={TYPES.join(",")}
				onChange={(event) => {
					const chosen = event.target.files?.[0];
					if (chosen) onChange(chosen);
					// So that the same file can be chosen again.
					event.target.value = "";
				}}
			/>
		</>
	);
}
