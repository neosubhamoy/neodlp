import { env } from "cloudflare:workers";
import { parseProfile } from "@/lib/accounts/model";
import { logins, sessions, updateProfile } from "@/lib/accounts/store";
import { authFor, confirmPassword, forAdmin, json, refusing } from "@/lib/auth";

/** The account that asks. */
export const GET = forAdmin(async (_, { user, session }) => {
	const [history, open] = await Promise.all([
		logins(env.DB, user.id),
		sessions(env.DB, user.id, session.id, Date.now()),
	]);
	return json({
		account: {
			id: user.id,
			name: user.name,
			email: user.email,
			twoFactorEnabled: user.twoFactorEnabled === true,
		},
		logins: history,
		sessions: open,
	});
});

/** A new email needs the password, since it is what one logs in with. */
export const PUT = forAdmin(
	refusing(async (context, session) => {
		const body: any = await context.request.json().catch(() => null);
		const profile = parseProfile(body);
		if (profile.email !== session.user.email)
			await confirmPassword(context, session, body.confirm);
		await updateProfile(authFor(context.url), session.user.id, profile);
		return json({ id: session.user.id });
	}),
);
