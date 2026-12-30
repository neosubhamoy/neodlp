/** Better Auth for the dashboard, without what only exists inside a Worker, so that tests can use it. */

import { betterAuth } from "better-auth";
import { twoFactor } from "better-auth/plugins";
import { type LoginRow, loginHistory } from "./history";
import { MIN_PASSWORD } from "./model";

/** Set by Cloudflare, so a visitor can't choose it. */
export const ADDRESS_HEADER = "cf-connecting-ip";

export interface AuthSetup {
	database: any;
	secret: string;
	origin: string;
	saveLogin: (row: LoginRow) => Promise<unknown>;
	/** Finishes work after the answer was sent. */
	background: (work: Promise<unknown>) => void;
}

export const createAuth = (setup: AuthSetup) =>
	betterAuth({
		appName: "NeoDLP Dashboard",
		database: setup.database,
		secret: setup.secret,
		baseURL: setup.origin,
		emailAndPassword: {
			enabled: true,
			disableSignUp: true,
			minPasswordLength: MIN_PASSWORD,
		},
		rateLimit: {
			enabled: true,
			storage: "database",
			// The plugin for the second factor has its own rule.
			customRules: {
				"/sign-in/email": { window: 60, max: 5 },
				"/change-password": { window: 60, max: 5 },
			},
		},
		advanced: {
			ipAddress: { ipAddressHeaders: [ADDRESS_HEADER] },
			backgroundTasks: { handler: setup.background },
		},
		// The history must come last: until the code was entered, the second factor takes the session back.
		plugins: [twoFactor(), loginHistory(setup.saveLogin, ADDRESS_HEADER)],
		telemetry: { enabled: false },
	});

export type Auth = ReturnType<typeof createAuth>;
