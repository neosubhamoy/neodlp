import type { APIRoute } from "astro";
import { env } from "cloudflare:workers";
import { parseLast } from "@/lib/activity/model";
import { count } from "@/lib/activity/store";

/** Counts an app that is used today. Nothing about it is stored. */
export const POST: APIRoute = async ({ request }) => {
	const sender = request.headers.get("cf-connecting-ip") ?? "unknown";
	const { success } = await env.EVENTS_LIMIT.limit({ key: `active:${sender}` });
	if (!success) return new Response(null, { status: 429 });
	if (Number(request.headers.get("content-length")) > 1024)
		return new Response(null, { status: 413 });
	const last = parseLast(await request.json().catch(() => null));
	if (last === undefined) return new Response(null, { status: 400 });
	const day = await count(env.DB, last, Date.now());
	return Response.json({ day }, { headers: { "Cache-Control": "no-store" } });
};
