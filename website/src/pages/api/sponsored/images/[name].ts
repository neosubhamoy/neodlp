import type { APIRoute } from "astro";
import { env } from "cloudflare:workers";

export const GET: APIRoute = async ({ params }) => {
	const picture = await env.PICTURES.get(params.name ?? "");
	if (!picture) return new Response(null, { status: 404 });
	return new Response(picture.body, {
		headers: {
			"Content-Type":
				picture.httpMetadata?.contentType ?? "application/octet-stream",
			// A new picture gets a new name.
			"Cache-Control": "public, max-age=31536000, immutable",
			"X-Content-Type-Options": "nosniff",
		},
	});
};
