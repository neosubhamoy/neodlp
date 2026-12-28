import type { APIRoute, GetStaticPaths } from "astro";
import { docsLlms } from "@/lib/source";

export const prerender = true;

/** `/llms.txt`, `/llms-full.txt` and every page of the documentation as Markdown. */
export const getStaticPaths = (async () =>
	(await docsLlms.files()).map((path) => ({
		params: { llms: path.slice(1) },
	}))) satisfies GetStaticPaths;

export const GET: APIRoute = async ({ params }) =>
	(await docsLlms.serve(`/${params.llms}`)) ??
	new Response("Not found", { status: 404 });
