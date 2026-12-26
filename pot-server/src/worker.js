// Runs YouTube's script (BotGuard) in a simulated page. This worker has no permissions at all: the
// server does every request for it.
import { BotGuardClient } from "bgutils-js/botguard";
import { USER_AGENT } from "bgutils-js/utils";
import { WebPoMinter } from "bgutils-js/webpo";
import { JSDOM, VirtualConsole } from "jsdom";

const PAGE = "https://www.youtube.com/";
const signals = [];
let minter;

const steps = {
	/** Returns the script's answer, which YouTube exchanges for an integrity token. */
	async load({ script, program, globalName }) {
		const { window } = new JSDOM('<!DOCTYPE html><html lang="en"><head><title></title></head><body></body></html>', {
			url: PAGE,
			referrer: PAGE,
			userAgent: USER_AGENT,
			// Without listeners: what the page can't do is no error.
			virtualConsole: new VirtualConsole(),
		});
		const { document, location, origin, navigator } = window;
		for (const [name, value] of Object.entries({ window, document, location, origin, navigator })) {
			Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
		}
		new Function(script)();
		const guard = await BotGuardClient.create({ program, globalName, globalObject: globalThis });
		return guard.snapshot({ webPoSignalOutput: signals });
	},
	async start(integrity) {
		minter = await WebPoMinter.create(integrity, signals);
	},
	mint: (binding) => minter.mintAsWebsafeString(binding),
};

// The script may fail in its own time, which must not end the server.
for (const type of ["error", "unhandledrejection"]) globalThis.addEventListener(type, (event) => event.preventDefault());

const reply = globalThis.postMessage.bind(globalThis);
globalThis.onmessage = async ({ data: { id, step, value } }) => {
	try {
		reply({ id, value: await steps[step](value) });
	} catch (error) {
		reply({ id, error: String(error?.message ?? error) });
	}
};
