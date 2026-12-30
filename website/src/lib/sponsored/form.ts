import { InvalidInput } from "../input";
import {
	imageType,
	MAX_IMAGE_BYTES,
	parsePlacement,
	type PlacementInput,
} from "./model";
import type { Picture } from "./store";

/** Reads what the dashboard sends: `placement` as JSON and, if there is a new one, the `image`. */
export async function readForm(
	request: Request,
): Promise<{ input: PlacementInput; picture: Picture | null }> {
	const size = Number(request.headers.get("content-length"));
	if (!size || size > MAX_IMAGE_BYTES + 16 * 1024)
		throw new InvalidInput("The picture can have 1 MB at most");
	let form: FormData;
	let placement: unknown;
	try {
		form = await request.formData();
		placement = JSON.parse(String(form.get("placement")));
	} catch {
		throw new InvalidInput("The placement can't be read");
	}
	const input = parsePlacement(placement);
	const file = form.get("image");
	if (!(file instanceof File) || !file.size) return { input, picture: null };
	const bytes = new Uint8Array(await file.arrayBuffer());
	const type = imageType(bytes);
	if (!type)
		throw new InvalidInput("The picture must be a PNG, JPEG or WebP file");
	return { input, picture: { bytes, type } };
}
