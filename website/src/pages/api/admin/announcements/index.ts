import { env } from "cloudflare:workers";
import { parseAnnouncement } from "@/lib/announcements/model";
import { create, list } from "@/lib/announcements/store";
import { forAdmin, json, refusing } from "@/lib/auth";

export const GET = forAdmin(async () =>
	json({ announcements: await list(env) }),
);

export const POST = forAdmin(
	refusing(async ({ request }) => {
		const input = parseAnnouncement(await request.json().catch(() => null));
		return json({ id: await create(env, input, Date.now()) }, 201);
	}),
);
