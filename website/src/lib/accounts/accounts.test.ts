import { createOTP } from "@better-auth/utils/otp";
import { beforeEach, expect, test } from "vitest";
import { fakes } from "../testing";
import { deviceOf, parsePassword, parseProfile } from "./model";
import { type Auth, createAuth } from "./setup";
import {
	accounts,
	create,
	endSessions,
	logins,
	remove,
	removeTwoFactor,
	saveLogin,
	sessions,
	setPassword,
	updateProfile,
} from "./store";

const ORIGIN = "https://site.test";
const PASSWORD = "a long password";
const ANN = { name: "Ann", email: "ann@site.test" };
const BOB = { name: "Bob", email: "bob@site.test" };

let auth: Auth;
let db: D1Database;
let ann: string;
let pending: Promise<unknown>[];

beforeEach(async () => {
	const { env, sqlite } = fakes();
	db = env.DB;
	pending = [];
	auth = createAuth({
		database: sqlite,
		secret: "a secret that is only used in tests",
		origin: ORIGIN,
		saveLogin: (row) => saveLogin(db, row, Date.now()),
		background: (work) => void pending.push(work),
	});
	ann = await create(auth, ANN, PASSWORD);
});

/** A browser, which keeps its cookies. */
function browser(address = "1.2.3.4") {
	const cookies = new Map<string, string>();
	const headers = () => ({
		"Content-Type": "application/json",
		Origin: ORIGIN,
		"User-Agent": "Mozilla/5.0 (X11; Linux x86_64) Firefox/150.0",
		"cf-connecting-ip": address,
		Cookie: [...cookies].map((cookie) => cookie.join("=")).join("; "),
	});
	return {
		headers: () => new Headers(headers()),
		async post(path: string, body: unknown) {
			const response = await auth.handler(
				new Request(`${ORIGIN}/api/auth${path}`, {
					method: "POST",
					headers: headers(),
					body: JSON.stringify(body),
				}),
			);
			for (const cookie of response.headers.getSetCookie()) {
				const [name, value] = cookie.split(";")[0].split(/=(.*)/);
				if (value && !/max-age=0/i.test(cookie)) cookies.set(name, value);
				else cookies.delete(name);
			}
			await Promise.all(pending);
			return { status: response.status, body: (await response.json()) as any };
		},
		logIn(password = PASSWORD, email = ANN.email) {
			return this.post("/sign-in/email", { email, password });
		},
		session() {
			return auth.api.getSession({ headers: this.headers() });
		},
	};
}

const codeFor = (uri: string) => {
	const secret = new URL(uri).searchParams.get("secret") ?? "";
	return createOTP(decode(secret)).totp();
};

/** The secret in the address is Base32. */
function decode(text: string): string {
	const letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
	const bits = [...text]
		.map((letter) => letters.indexOf(letter).toString(2).padStart(5, "0"))
		.join("");
	const bytes = bits.match(/.{8}/g) ?? [];
	return String.fromCharCode(...bytes.map((byte) => Number.parseInt(byte, 2)));
}

async function turnTwoFactorOn(user: ReturnType<typeof browser>) {
	const { body } = await user.post("/two-factor/enable", {
		password: PASSWORD,
	});
	const code = await codeFor(body.totpURI);
	const { status } = await user.post("/two-factor/verify-totp", { code });
	expect(status).toBe(200);
	return body as { totpURI: string; backupCodes: string[] };
}

const outcomes = async () =>
	(await logins(db, ann)).map(({ outcome }) => outcome);

test("nobody can sign up", async () => {
	const { status } = await browser().post("/sign-up/email", {
		...BOB,
		password: PASSWORD,
	});
	expect(status).toBe(400);
	expect(await accounts(db)).toHaveLength(1);
});

test("logins and wrong passwords are remembered", async () => {
	const user = browser();
	expect((await user.logIn("wrong")).status).toBe(401);
	expect((await user.logIn(PASSWORD, "nobody@site.test")).status).toBe(401);
	expect((await user.logIn()).status).toBe(200);
	const [login, attempt, ...others] = await logins(db, ann);
	expect(others).toEqual([]);
	expect(attempt.outcome).toBe("password");
	expect(login).toMatchObject({ outcome: "success", ipAddress: "1.2.3.4" });
	expect(deviceOf(login.userAgent)).toBe("Firefox on Linux");
	expect((await accounts(db))[0].lastLogin).toBe(login.time);
});

test("logins are forgotten after 90 days", async () => {
	const row = { userId: ann, outcome: "success" as const };
	const save = (time: number) =>
		saveLogin(db, { ...row, ipAddress: null, userAgent: null }, time);
	await save(0);
	await save(1000);
	await save(1000 + 90 * 24 * 60 * 60 * 1000);
	expect((await logins(db, ann)).map(({ time }) => time)).toEqual([
		1000 + 90 * 24 * 60 * 60 * 1000,
		1000,
	]);
});

test("with the second factor the password isn't enough", async () => {
	const { totpURI, backupCodes } = await turnTwoFactorOn(
		await loggedIn(browser()),
	);
	// Turning it on is not a login.
	expect(await outcomes()).toEqual(["success"]);

	const user = browser("5.6.7.8");
	expect((await user.logIn()).body.twoFactorRedirect).toBe(true);
	expect(await user.session()).toBeNull();
	expect(await outcomes()).toEqual(["success"]);

	const wrong = await user.post("/two-factor/verify-totp", { code: "abcdef" });
	expect(wrong.status).toBe(401);
	expect(await user.session()).toBeNull();
	const code = await codeFor(totpURI);
	await user.post("/two-factor/verify-totp", { code });
	expect((await user.session())?.user.id).toBe(ann);
	expect(await outcomes()).toEqual(["success", "code", "success"]);

	const lost = browser("9.9.9.9");
	await lost.logIn();
	await lost.post("/two-factor/verify-backup-code", { code: backupCodes[0] });
	expect((await lost.session())?.user.id).toBe(ann);
	expect(await outcomes()).toHaveLength(4);
});

async function loggedIn(user: ReturnType<typeof browser>) {
	expect((await user.logIn()).status).toBe(200);
	return user;
}

test("another admin can turn the second factor off", async () => {
	const user = await loggedIn(browser());
	await turnTwoFactorOn(user);
	expect((await accounts(db))[0].twoFactorEnabled).toBe(true);
	expect(await removeTwoFactor(auth, ann)).toBe(true);
	expect(await user.session()).toBeNull();
	await loggedIn(browser("5.6.7.8"));
	expect((await accounts(db))[0].twoFactorEnabled).toBe(false);
});

test("sessions are listed without tokens and can be ended", async () => {
	const [here, there, elsewhere] = [
		await loggedIn(browser("1.1.1.1")),
		await loggedIn(browser("2.2.2.2")),
		await loggedIn(browser("3.3.3.3")),
	];
	const current = (await here.session())?.session.id ?? "";
	const open = () => sessions(db, ann, current, Date.now());
	const all = await open();
	expect(all).toHaveLength(3);
	expect(JSON.stringify(all)).not.toContain("token");
	expect(all.filter((it) => it.current).map((it) => it.ipAddress)).toEqual([
		"1.1.1.1",
	]);
	const second = all.find((it) => it.ipAddress === "2.2.2.2")?.id ?? "";
	await endSessions(db, "someone else", current, second);
	expect(await open()).toHaveLength(3);
	await endSessions(db, ann, current, second);
	expect(await there.session()).toBeNull();
	expect(await elsewhere.session()).not.toBeNull();
	await endSessions(db, ann, current, null);
	expect((await open()).map(({ id }) => id)).toEqual([current]);
});

test("accounts are added, changed and removed", async () => {
	const bob = await create(auth, BOB, PASSWORD);
	await expect(create(auth, BOB, PASSWORD)).rejects.toThrow("already");
	const user = browser();
	expect((await user.logIn(PASSWORD, BOB.email)).status).toBe(200);

	expect(await setPassword(auth, bob, "another password")).toBe(true);
	expect(await user.session()).toBeNull();
	expect((await user.logIn(PASSWORD, BOB.email)).status).toBe(401);
	expect((await user.logIn("another password", BOB.email)).status).toBe(200);

	await expect(updateProfile(auth, bob, ANN)).rejects.toThrow("already");
	await updateProfile(auth, bob, { ...BOB, name: "Robert" });
	expect((await user.session())?.user.name).toBe("Robert");

	await expect(remove(auth, bob, bob)).rejects.toThrow("your own");
	expect(await remove(auth, bob, ann)).toBe(true);
	expect(await user.session()).toBeNull();
	expect((await accounts(db)).map(({ name }) => name)).toEqual(["Ann"]);
	expect(await remove(auth, bob, ann)).toBe(false);
	expect(await setPassword(auth, bob, PASSWORD)).toBe(false);
	expect(await removeTwoFactor(auth, bob)).toBe(false);
});

test("the password is checked with the session", async () => {
	const user = await loggedIn(browser());
	const check = (password: string) =>
		auth.api.verifyPassword({ headers: user.headers(), body: { password } });
	expect(await check(PASSWORD)).toEqual({ status: true });
	await expect(check("wrong")).rejects.toThrow();
	await expect(check("")).rejects.toThrow();
});

test("profiles and passwords are checked", () => {
	expect(parseProfile({ name: " Ann ", email: "Ann@Site.test" })).toEqual(ANN);
	for (const bad of [null, {}, { name: "Ann" }, { name: "Ann", email: "ann@" }])
		expect(() => parseProfile(bad)).toThrow();
	expect(parsePassword(PASSWORD)).toBe(PASSWORD);
	for (const bad of [undefined, 5, "short", "x".repeat(129)])
		expect(() => parsePassword(bad)).toThrow();
});

test("devices are recognised", () => {
	const chrome =
		"Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/150.0 Safari/537.36";
	expect(deviceOf(chrome)).toBe("Chrome on Windows");
	expect(deviceOf(`${chrome} Edg/150.0`)).toBe("Edge on Windows");
	expect(
		deviceOf(
			"Mozilla/5.0 (iPhone; CPU iPhone OS 20_0 like Mac OS X) Version/20.0 Safari/604.1",
		),
	).toBe("Safari on iOS");
	expect(deviceOf("curl/8.0")).toBe("Unknown device");
	expect(deviceOf(null)).toBe("Unknown device");
});
