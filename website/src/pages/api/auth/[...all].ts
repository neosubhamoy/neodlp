import type { APIRoute } from "astro";
import { authFor } from "@/lib/auth";

export const ALL: APIRoute = ({ url, request }) =>
	authFor(url).handler(request);
