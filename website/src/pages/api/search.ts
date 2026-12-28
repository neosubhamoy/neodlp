import type { APIRoute } from "astro";
import { createFromSource } from "fumadocs-core/search/server";
import { source } from "@/lib/source";

export const prerender = true;

/** The index that the documentation's search loads. */
export const GET: APIRoute = () =>
	createFromSource(source, { language: "english" }).staticGET();
