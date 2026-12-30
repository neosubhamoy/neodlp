import { env } from "cloudflare:workers";
import { activity } from "@/lib/activity/store";
import { forAdmin, json } from "@/lib/auth";

export const GET = forAdmin(async () =>
	json(await activity(env.DB, Date.now())),
);
