import { env } from "cloudflare:workers";
import { forAdmin, json, refusing } from "@/lib/auth";
import { InvalidInput } from "@/lib/input";
import { readForm } from "@/lib/sponsored/form";
import { create, daily, list } from "@/lib/sponsored/store";

/** How far back the charts go. */
const DAYS = 30;

export const GET = forAdmin(async () => {
	const [placements, days] = await Promise.all([
		list(env),
		daily(env, DAYS, Date.now()),
	]);
	return json({ placements, days });
});

export const POST = forAdmin(
	refusing(async ({ request }) => {
		const { input, picture } = await readForm(request);
		if (!picture) throw new InvalidInput("Choose a picture");
		return json({ id: await create(env, input, picture, Date.now()) }, 201);
	}),
);
