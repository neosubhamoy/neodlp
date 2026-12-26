import { createMinter } from "./minter.js";
import { createHandler } from "./server.js";

const version = VERSION;
const port = Number(Deno.args[Deno.args.indexOf("--port") + 1]);
if (!Deno.args.includes("--port") || !(port > 0 && port < 65536)) {
	console.error("Usage: neodlp-pot.js --port <port>");
	Deno.exit(2);
}
// How the app stops it on Linux and macOS.
if (Deno.build.os !== "windows") Deno.addSignalListener("SIGINT", () => Deno.exit(0));

try {
	Deno.serve(
		{
			hostname: "127.0.0.1",
			port,
			// The app waits for a line that starts like this.
			onListen: () => console.log(`POT server ${version} listening on port ${port}`),
		},
		createHandler({ version, createMinter }),
	);
} catch (error) {
	console.error(`Could not listen on port ${port}: ${error.message}`);
	Deno.exit(1);
}
