import { env } from "cloudflare:workers";
import { forAdmin, json, refusing } from "@/lib/auth";
import { readForm } from "@/lib/sponsored/form";
import { remove, update } from "@/lib/sponsored/store";

const gone = () => json({ error: "This placement doesn't exist anymore" }, 404);

export const PUT = forAdmin(
	refusing(async ({ params, request }) => {
		const { input, picture } = await readForm(request);
		const id = params.id ?? "";
		return (await update(env, id, input, picture, Date.now()))
			? json({ id })
			: gone();
	}),
);

export const DELETE = forAdmin(async ({ params }) =>
	(await remove(env, params.id ?? "")) ? json({ id: params.id }) : gone(),
);
