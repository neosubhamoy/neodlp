/** The accounts that may use the dashboard. All of them may do the same. */

import { InvalidInput } from "../input";
import type { LoginRow } from "./history";
import type { AccountInList, Login, Outcome, Profile, Session } from "./model";
import type { Auth } from "./setup";

const DAY = 24 * 60 * 60 * 1000;
/** How long logins are remembered. */
const KEPT = 90 * DAY;
const SHOWN = 50;

export async function saveLogin(
	db: D1Database,
	{ userId, outcome, ipAddress, userAgent }: LoginRow,
	now: number,
): Promise<void> {
	await db.batch([
		db.prepare("delete from login where time < ?1").bind(now - KEPT),
		db
			.prepare(
				"insert into login (userId, time, outcome, ipAddress, userAgent) values (?1, ?2, ?3, ?4, ?5)",
			)
			.bind(userId, now, outcome, ipAddress, userAgent),
	]);
}

/** Newest first. */
export async function logins(db: D1Database, userId: string): Promise<Login[]> {
	const { results } = await db
		.prepare(
			`select id, time, outcome, ipAddress, userAgent from login
			where userId = ?1 order by time desc, id desc limit ${SHOWN}`,
		)
		.bind(userId)
		.all<Login & { outcome: Outcome }>();
	return results;
}

/** Without the tokens: they are as good as a password. */
export async function sessions(
	db: D1Database,
	userId: string,
	current: string,
	now: number,
): Promise<Session[]> {
	const { results } = await db
		.prepare(
			`select id, createdAt, ipAddress, userAgent from session
			where userId = ?1 and expiresAt > ?2 order by createdAt desc`,
		)
		.bind(userId, new Date(now).toISOString())
		.all<{
			id: string;
			createdAt: string;
			ipAddress: string | null;
			userAgent: string | null;
		}>();
	return results.map(({ id, createdAt, ipAddress, userAgent }) => ({
		id,
		since: Date.parse(createdAt),
		ipAddress: ipAddress || null,
		userAgent,
		current: id === current,
	}));
}

/** Logs out one session of the user, or without an `id` all but the current one. */
export async function endSessions(
	db: D1Database,
	userId: string,
	current: string,
	id: string | null,
): Promise<void> {
	await db
		.prepare(
			"delete from session where userId = ?1 and id <> ?2 and (?3 is null or id = ?3)",
		)
		.bind(userId, current, id)
		.run();
}

/** Oldest first. */
export async function accounts(db: D1Database): Promise<AccountInList[]> {
	const { results } = await db
		.prepare(
			`select id, name, email, coalesce(twoFactorEnabled, 0) as twoFactorEnabled, createdAt,
				(select max(time) from login where userId = user.id and outcome = 'success') as lastLogin
			from user order by createdAt, id`,
		)
		.all<
			Omit<AccountInList, "twoFactorEnabled" | "createdAt"> & {
				twoFactorEnabled: number;
				createdAt: string;
			}
		>();
	return results.map((row) => ({
		...row,
		twoFactorEnabled: row.twoFactorEnabled === 1,
		createdAt: Date.parse(row.createdAt),
	}));
}

/** Refuses an email that another account has. */
async function checkEmail(auth: Auth, email: string, own: string | null) {
	const { internalAdapter } = await auth.$context;
	const found = await internalAdapter.findUserByEmail(email);
	if (found && found.user.id !== own)
		throw new InvalidInput("There is already an account with this email");
}

export async function create(
	auth: Auth,
	profile: Profile,
	password: string,
): Promise<string> {
	await checkEmail(auth, profile.email, null);
	const { internalAdapter, password: passwords } = await auth.$context;
	const hash = await passwords.hash(password);
	const user = await internalAdapter.createUser(
		{ ...profile, emailVerified: true },
		{ method: "admin" },
	);
	await internalAdapter.linkAccount({
		userId: user.id,
		providerId: "credential",
		accountId: user.id,
		password: hash,
	});
	return user.id;
}

export async function updateProfile(
	auth: Auth,
	id: string,
	profile: Profile,
): Promise<void> {
	await checkEmail(auth, profile.email, id);
	const { internalAdapter } = await auth.$context;
	await internalAdapter.updateUser(id, profile);
}

const exists = async (auth: Auth, id: string) =>
	(await (await auth.$context).internalAdapter.findUserById(id)) !== null;

/** Also logs the account out everywhere. Returns whether there is one, like the functions below. */
export async function setPassword(
	auth: Auth,
	id: string,
	password: string,
): Promise<boolean> {
	if (!(await exists(auth, id))) return false;
	const { internalAdapter, password: passwords } = await auth.$context;
	await internalAdapter.updatePassword(id, await passwords.hash(password));
	await internalAdapter.deleteUserSessions(id);
	return true;
}

/** For someone who lost the device with the codes. */
export async function removeTwoFactor(
	auth: Auth,
	id: string,
): Promise<boolean> {
	if (!(await exists(auth, id))) return false;
	const { internalAdapter, adapter } = await auth.$context;
	await internalAdapter.updateUser(id, { twoFactorEnabled: false });
	await adapter.deleteMany({
		model: "twoFactor",
		where: [{ field: "userId", value: id }],
	});
	await internalAdapter.deleteUserSessions(id);
	return true;
}

/** With everything that belongs to it. Whoever asks can't be removed, so one always remains. */
export async function remove(
	auth: Auth,
	id: string,
	own: string,
): Promise<boolean> {
	if (id === own) throw new InvalidInput("You can't remove your own account");
	if (!(await exists(auth, id))) return false;
	const { internalAdapter } = await auth.$context;
	await internalAdapter.deleteUserSessions(id);
	await internalAdapter.deleteUser(id);
	return true;
}
