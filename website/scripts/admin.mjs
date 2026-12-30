// Creates the dashboard's first account. For one that exists, it is the way back in: sets a new
// password, turns two-factor authentication off and logs it out everywhere.
//
//   npm run admin -- <email>                      in the local database
//   npm run admin -- <email> <database id>        in the real one (`npx cf d1 list` has the id)
//
// Asks for the password, or reads it from ADMIN_PASSWORD.
import { spawnSync } from "node:child_process";
import { createInterface } from "node:readline/promises";
import { Writable } from "node:stream";
import { fileURLToPath } from "node:url";
import { generateId } from "better-auth";
import { hashPassword } from "better-auth/crypto";

/** Also in `src/lib/accounts/model.ts`. */
const MIN_PASSWORD = 12;
/** Also in `cloudflare.config.ts`. */
const LOCAL_DATABASE = "00000000-0000-4000-8000-000000000001";

const [email, database] = process.argv.slice(2);
if (!/^[^\s@]+@[^\s@]+$/.test(email ?? "")) {
	console.error("Usage: npm run admin -- <email> [<database id>]");
	process.exit(1);
}

async function askPassword() {
	if (process.env.ADMIN_PASSWORD) return process.env.ADMIN_PASSWORD;
	process.stdout.write("Password: ");
	const silent = new Writable({ write: (_, __, done) => done() });
	const terminal = createInterface({
		input: process.stdin,
		output: silent,
		terminal: process.stdin.isTTY,
	});
	const password = await terminal.question("");
	terminal.close();
	console.log();
	return password;
}

const password = await askPassword();
if (password.length < MIN_PASSWORD) {
	console.error(`The password needs at least ${MIN_PASSWORD} characters`);
	process.exit(1);
}

function run(sql, params) {
	const cf = fileURLToPath(new URL("../node_modules/cf/bin/cf", import.meta.url));
	const args = [cf, "d1", "raw", database ?? LOCAL_DATABASE, "--sql", sql];
	const result = spawnSync(
		process.execPath,
		[...args, "--params", ...params, ...(database ? [] : ["--local"])],
		{ stdio: ["ignore", "ignore", "inherit"] },
	);
	if (result.status !== 0) {
		console.error("The account could not be saved");
		process.exit(1);
	}
}

const now = new Date().toISOString();
const address = email.toLowerCase();
run(
	`insert into user (id, name, email, emailVerified, createdAt, updatedAt)
	values (?1, 'Admin', ?2, 1, ?3, ?3) on conflict (email) do nothing`,
	[generateId(), address, now],
);
run(
	`delete from account where providerId = 'credential' and userId = (select id from user where email = ?1)`,
	[address],
);
run(
	`insert into account (id, accountId, providerId, userId, password, createdAt, updatedAt)
	select ?1, id, 'credential', id, ?2, ?3, ?3 from user where email = ?4`,
	[generateId(), await hashPassword(password), now, address],
);
run(`delete from twoFactor where userId = (select id from user where email = ?1)`, [
	address,
]);
run(`update user set twoFactorEnabled = 0 where email = ?1`, [address]);
run(`delete from session where userId = (select id from user where email = ?1)`, [
	address,
]);
console.log(`${address} can log in now`);
