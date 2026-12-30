/** Remembers who logged in from where, and which attempts failed. */

import type { BetterAuthPlugin } from "better-auth";
import { createAuthMiddleware } from "better-auth/api";
import type { Outcome } from "./model";

export interface LoginRow {
	userId: string;
	outcome: Outcome;
	ipAddress: string | null;
	userAgent: string | null;
}

const PASSWORD = "/sign-in/email";
const CODES = ["/two-factor/verify-totp", "/two-factor/verify-backup-code"];
/** More than any browser sends. */
const MAX_AGENT = 400;

export const loginHistory = (
	save: (row: LoginRow) => Promise<unknown>,
	addressHeader: string,
) =>
	({
		id: "login-history",
		hooks: {
			after: [
				{
					matcher: ({ path }) =>
						path === PASSWORD || CODES.includes(path ?? ""),
					handler: createAuthMiddleware(async (ctx) => {
						const { newSession, returned, internalAdapter } = ctx.context;
						const failed = returned instanceof Error;
						const byPassword = ctx.path === PASSWORD;
						const row = {
							ipAddress: ctx.headers?.get(addressHeader) ?? null,
							userAgent:
								ctx.headers?.get("user-agent")?.slice(0, MAX_AGENT) ?? null,
						};

						let user: () => Promise<string | undefined>;
						if (byPassword) {
							// Neither failed nor logged in: the code comes next.
							if (!failed && !newSession) return;
							user = async () =>
								newSession?.user.id ??
								(await internalAdapter.findUserByEmail(ctx.body?.email))?.user
									.id;
						} else {
							// Without this cookie it is not a login, but someone turning the second factor on.
							const cookie = ctx.context.createAuthCookie("two_factor");
							const challenge = await ctx.getSignedCookie(
								cookie.name,
								ctx.context.secret,
							);
							if (!challenge || (!failed && !newSession)) return;
							user = async () =>
								newSession?.user.id ??
								(await internalAdapter.findVerificationValue(challenge))?.value;
						}
						const outcome = !failed
							? "success"
							: byPassword
								? "password"
								: "code";
						// Afterwards, so that the time it takes doesn't tell which accounts exist.
						await ctx.context.runInBackgroundOrAwait(
							user().then(
								(userId) => userId && save({ ...row, userId, outcome }),
							),
						);
					}),
				},
			],
		},
	}) satisfies BetterAuthPlugin;
