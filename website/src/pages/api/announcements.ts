import type { APIRoute } from "astro";
import { env } from "cloudflare:workers";
import { active } from "@/lib/announcements/store";

/** What the app shows on its downloader page. */
export const GET: APIRoute = async () =>
	Response.json(
		{ items: await active(env, Date.now()) },
		{ headers: { "Cache-Control": "public, max-age=60" } },
	);
