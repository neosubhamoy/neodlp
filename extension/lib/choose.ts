import { AppError } from "@/lib/host";

interface App {
	/** Shows the dialog for a video that the app knows by this id. */
	open(id: string, format: string): Promise<unknown>;
	/** Starts the app if it isn't running. */
	lookUp(url: string): Promise<{ id: string }>;
	search(url: string): Promise<unknown>;
}

function failedWith(error: unknown, ...codes: string[]) {
	return error instanceof AppError && codes.includes(error.code);
}

/**
 * Opens the app's download dialog. The app forgets its videos when it closes and after a while,
 * but the page keeps its button, so the video may have to be looked up again.
 */
export async function choose(
	app: App,
	id: string,
	format: string,
	url: string,
) {
	try {
		await app.open(id, format);
		return;
	} catch (error) {
		if (!failedWith(error, "expired", "not_running")) throw error;
	}
	try {
		const video = await app.lookUp(url);
		await app.open(video.id, format);
	} catch (error) {
		// The video or this quality is gone. A search shows what there is.
		if (!failedWith(error, "expired", "nothing")) throw error;
		await app.search(url);
	}
}
