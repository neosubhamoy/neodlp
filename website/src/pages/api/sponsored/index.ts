import type { APIRoute } from "astro";
import { env } from "cloudflare:workers";
import { active } from "@/lib/sponsored/store";

/** What the app shows, unless its user turned sponsored content off. */
export const GET: APIRoute = async ({ url }) => {
	const images = `${url.origin}/api/sponsored/images`;
	const items = await active(env, images, Date.now());
	return Response.json(
		{ items },
		{ headers: { "Cache-Control": "public, max-age=60" } },
	);
};
