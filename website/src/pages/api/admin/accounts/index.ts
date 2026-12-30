import { env } from "cloudflare:workers";
import { parsePassword, parseProfile } from "@/lib/accounts/model";
import { accounts, create } from "@/lib/accounts/store";
import { authFor, confirmPassword, forAdmin, json, refusing } from "@/lib/auth";

export const GET = forAdmin(async () =>
	json({ accounts: await accounts(env.DB) }),
);

export const POST = forAdmin(
	refusing(async (context, session) => {
		const body: any = await context.request.json().catch(() => null);
		const profile = parseProfile(body);
		const password = parsePassword(body.password);
		await confirmPassword(context, session, body.confirm);
		return json(
			{ id: await create(authFor(context.url), profile, password) },
			201,
		);
	}),
);
