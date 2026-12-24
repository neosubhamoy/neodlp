import type { DownloadState } from "@/types/download";

/**
 * Whether `folder`, the one holding the downloaded file, was made for this download and may be
 * deleted with everything in it. Several playlist items share such a folder. A custom command can
 * set its own `--output` though, even straight into the user's download folder, so then the folder
 * name has to carry the download id.
 */
export function ownsFolder(
	download: Pick<
		DownloadState,
		"download_id" | "playlist_id" | "playlist_indices" | "custom_command"
	>,
	folder: string,
): boolean {
	const isMultiplePlaylistItems =
		download.playlist_id !== null &&
		download.playlist_indices !== null &&
		download.playlist_indices.includes(",");
	const isRoot = /^([A-Za-z]:)?[\\/]*$/.test(folder);
	if (!isMultiplePlaylistItems || isRoot) return false;
	return (
		!download.custom_command || folder.endsWith(`[${download.download_id}]`)
	);
}
