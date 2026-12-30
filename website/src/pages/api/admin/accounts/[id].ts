import { parsePassword } from "@/lib/accounts/model";
import { remove, removeTwoFactor, setPassword } from "@/lib/accounts/store";
import { authFor, confirmPassword, forAdmin, json, refusing } from "@/lib/auth";
import { InvalidInput } from "@/lib/input";

const gone = () => json({ error: "This account doesn't exist anymore" }, 404);

/** Sets a new `password`, or turns the second factor off. For the own account there are other ways. */
export const PUT = forAdmin(
	refusing(async (context, session) => {
		const body: any = await context.request.json().catch(() => null);
		const id = context.params.id ?? "";
		if (id === session.user.id)
			throw new InvalidInput("Change your own account above");
		const password =
			body?.twoFactor === false ? null : parsePassword(body?.password);
		await confirmPassword(context, session, body.confirm);
		const auth = authFor(context.url);
		const done =
			password === null
				? await removeTwoFactor(auth, id)
				: await setPassword(auth, id, password);
		return done ? json({ id }) : gone();
	}),
);

export const DELETE = forAdmin(
	refusing(async (context, session) => {
		const body: any = await context.request.json().catch(() => null);
		const id = context.params.id ?? "";
		await confirmPassword(context, session, body?.confirm);
		return (await remove(authFor(context.url), id, session.user.id))
			? json({ id })
			: gone();
	}),
);
