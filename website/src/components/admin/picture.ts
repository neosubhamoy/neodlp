import { type Kind, MAX_IMAGE_BYTES } from "@/lib/sponsored/model";

/** Twice what the app shows, for sharp screens. */
const SIZES = { card: [256, 256], banner: [1280, 720] } as const;

/** Cuts the middle out of a picture in the shape the app shows, and makes it small. */
export async function cropped(file: File, kind: Kind): Promise<Blob> {
	const [width, height] = SIZES[kind];
	const image = await createImageBitmap(file).catch(() => {
		throw new Error("This picture can't be read");
	});
	const scale = Math.max(width / image.width, height / image.height);
	const canvas = document.createElement("canvas");
	canvas.width = width;
	canvas.height = height;
	const context = canvas.getContext("2d");
	if (!context) throw new Error("This browser can't edit pictures");
	context.imageSmoothingQuality = "high";
	const [w, h] = [image.width * scale, image.height * scale];
	context.drawImage(image, (width - w) / 2, (height - h) / 2, w, h);
	// Browsers that can't write WebP return a PNG, which can be too large.
	const types: [string, number?][] = [
		["image/webp", 0.9],
		["image/jpeg", 0.9],
	];
	for (const [type, quality] of types) {
		const blob = await new Promise<Blob | null>((resolve) =>
			canvas.toBlob(resolve, type, quality),
		);
		if (blob && blob.size <= MAX_IMAGE_BYTES) return blob;
	}
	throw new Error("This picture is too large");
}
