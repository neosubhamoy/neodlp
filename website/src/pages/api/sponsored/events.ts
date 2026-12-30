import type { APIRoute } from "astro";
import { env } from "cloudflare:workers";
import { parseEvent } from "@/lib/sponsored/model";
import { count } from "@/lib/sponsored/store";

/** Counts that something was shown or clicked. Nothing about the sender is stored. */
export const POST: APIRoute = async ({ request }) => {
	const sender = request.headers.get("cf-connecting-ip") ?? "unknown";
	const { success } = await env.EVENTS_LIMIT.limit({ key: sender });
	if (!success) return new Response(null, { status: 429 });
	if (Number(request.headers.get("content-length")) > 1024)
		return new Response(null, { status: 413 });
	const event = parseEvent(await request.json().catch(() => null));
	if (!event) return new Response(null, { status: 400 });
	await count(env, event, Date.now());
	return new Response(null, { status: 204 });
};
