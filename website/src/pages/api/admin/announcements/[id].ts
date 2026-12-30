import { env } from "cloudflare:workers";
import { parseAnnouncement } from "@/lib/announcements/model";
import { remove, update } from "@/lib/announcements/store";
import { forAdmin, json, refusing } from "@/lib/auth";

const gone = () =>
	json({ error: "This announcement doesn't exist anymore" }, 404);

export const PUT = forAdmin(
	refusing(async ({ params, request }) => {
		const input = parseAnnouncement(await request.json().catch(() => null));
		const id = params.id ?? "";
		return (await update(env, id, input, Date.now())) ? json({ id }) : gone();
	}),
);

export const DELETE = forAdmin(async ({ params }) =>
	(await remove(env, params.id ?? "")) ? json({ id: params.id }) : gone(),
);
