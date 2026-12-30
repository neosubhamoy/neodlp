/** Who may use the dashboard. Accounts only come from `npm run admin`; nobody can sign up. */

import type { APIContext, APIRoute } from "astro";
import { env, waitUntil } from "cloudflare:workers";
import { type Auth, createAuth } from "./accounts/setup";
import { saveLogin } from "./accounts/store";
import { InvalidInput } from "./input";

/** Cloudflare only passes on requests for the site's own addresses, so the origin can be trusted. */
export const authFor = (url: URL) =>
	createAuth({
		database: env.DB,
		secret: env.BETTER_AUTH_SECRET,
		origin: url.origin,
		saveLogin: (row) => saveLogin(env.DB, row, Date.now()),
		background: waitUntil,
	});

type Session = NonNullable<Awaited<ReturnType<Auth["api"]["getSession"]>>>;

export const sessionOf = ({
	url,
	request,
}: APIContext): Promise<Session | null> =>
	authFor(url).api.getSession({ headers: request.headers });

export const userOf = async (context: APIContext) =>
	(await sessionOf(context))?.user ?? null;

export function json(value: unknown, status = 200): Response {
	return Response.json(value, {
		status,
		headers: { "Cache-Control": "no-store" },
	});
}

type AdminRoute = (
	context: APIContext,
	session: Session,
) => Response | Promise<Response>;

/** Everything below `/api/admin` goes through this. */
export const forAdmin =
	(handler: AdminRoute): APIRoute =>
	async (context) => {
		const session = await sessionOf(context);
		return session
			? handler(context, session)
			: json({ error: "You are not logged in" }, 401);
	};

/**
 * Asks for the password again, before something that would let a stolen session take over an
 * account.
 */
export async function confirmPassword(
	{ url, request }: APIContext,
	{ user }: Session,
	password: unknown,
): Promise<void> {
	const { success } = await env.EVENTS_LIMIT.limit({
		key: `password:${user.id}`,
	});
	if (!success) throw new InvalidInput("Too many attempts, try again later");
	const { status } = await authFor(url)
		.api.verifyPassword({
			headers: request.headers,
			body: { password: typeof password === "string" ? password : "" },
		})
		.catch(() => ({ status: false }));
	if (!status) throw new InvalidInput("Your password is wrong");
}

/** Tells the user what is wrong with the input. */
export const refusing =
	(handler: AdminRoute): AdminRoute =>
	async (context, session) => {
		try {
			return await handler(context, session);
		} catch (error) {
			if (error instanceof InvalidInput)
				return json({ error: error.message }, 400);
			throw error;
		}
	};
