import { env } from "cloudflare:workers";
import { endSessions } from "@/lib/accounts/store";
import { forAdmin, json } from "@/lib/auth";

/** Logs out the session `?id=`, or without it all others. */
export const DELETE = forAdmin(async ({ url }, { user, session }) => {
	await endSessions(env.DB, user.id, session.id, url.searchParams.get("id"));
	return json({});
});
