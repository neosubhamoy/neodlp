// `deno test --allow-net --allow-read --unstable-worker-options test.js`, after a build.
import { startWorker } from "./src/sandbox.js";
import { createHandler } from "./src/server.js";

const equal = (actual, expected) => {
	const [a, b] = [actual, expected].map((value) => JSON.stringify(value));
	if (a !== b) throw new Error(`${a} is not ${b}`);
};

function setup(failures = []) {
	const state = { made: [], closed: 0, time: 0 };
	const createMinter = async (request) => {
		state.made.push(request.proxy ?? null);
		const failure = failures.shift();
		if (failure === "create") throw new Error("no challenge");
		return {
			lifetime: 100,
			mint: async (binding) => {
				if (failure === "mint") throw new Error("stuck");
				return `token for ${binding}`;
			},
			close: () => state.closed++,
		};
	};
	const handler = createHandler({ version: "1.2.3", createMinter, log: () => {}, now: () => state.time });
	const ask = async (body) => {
		const request = new Request("http://127.0.0.1/get_pot", { method: "POST", body: JSON.stringify(body) });
		return (await handler(request)).json();
	};
	return { state, handler, ask };
}

Deno.test("answers a ping with its version", async () => {
	const response = await setup().handler(new Request("http://127.0.0.1/ping"));
	equal(await response.json(), { version: "1.2.3" });
});

Deno.test("refuses websites and unknown addresses", async () => {
	const { handler } = setup();
	const status = async (path, options) => (await handler(new Request(`http://127.0.0.1${path}`, options))).status;
	equal(await status("/ping", { headers: { origin: "https://evil.example" } }), 403);
	equal(await status("/get_pot"), 404);
	equal(await status("/other", { method: "POST" }), 404);
	equal(await status("/get_pot", { method: "POST", body: "{}" }), 400);
});

Deno.test("solves one challenge for many tokens, also at the same time", async () => {
	const { state, ask } = setup();
	const answers = await Promise.all(["a", "b", "c"].map((content_binding) => ask({ content_binding })));
	equal(answers.map((answer) => answer.poToken), ["token for a", "token for b", "token for c"]);
	equal(state.made.length, 1);
});

Deno.test("starts afresh when it is too old, asked to, or on another proxy", async () => {
	const { state, ask } = setup();
	await ask({ content_binding: "a" });
	state.time = 99_999;
	await ask({ content_binding: "a" });
	equal(state.made.length, 1);
	state.time = 100_000;
	await ask({ content_binding: "a" });
	equal(state.made.length, 2);
	await ask({ content_binding: "a", bypass_cache: true });
	equal(state.made.length, 3);
	await ask({ content_binding: "a", proxy: "http://p:1" });
	equal(state.made, [null, null, null, "http://p:1"]);
	equal(state.closed, 3);
});

Deno.test("a failure is told to the plugin and doesn't last", async () => {
	const { state, ask } = setup(["create", "mint"]);
	equal(await ask({ content_binding: "a" }), { error: "no challenge" });
	equal(await ask({ content_binding: "a" }), { error: "stuck" });
	equal(await ask({ content_binding: "a" }), { poToken: "token for a" });
	equal(state.closed, 1);
});

Deno.test("the code from YouTube has no permissions", async () => {
	// The worker as it is shipped, with a "script" that tries everything.
	const shipped = await Deno.readTextFile(new URL("./dist/worker.js", import.meta.url));
	const worker = startWorker(shipped);
	const script = `
		const tries = {
			net: () => fetch("https://www.youtube.com/"),
			read: () => Deno.readTextFile("/etc/hosts"),
			write: () => Deno.writeTextFile("/tmp/neodlp-pot-test", "x"),
			run: () => new Deno.Command("true").output(),
			env: async () => Deno.env.get("HOME"),
			sys: async () => Deno.hostname(),
		};
		globalThis.bad = { a: async (program, setup) => {
			const got = [];
			for (const [name, attempt] of Object.entries(tries)) {
				try { await attempt(); got.push(name + " allowed"); } catch (error) { got.push(name + " " + error.name); }
			}
			setup((done) => done(got.join(", ")), () => {}, () => {}, () => {});
			return [() => {}];
		} };`;
	try {
		const answer = await new Promise((resolve, reject) => {
			worker.onmessage = ({ data }) => (data.error ? reject(new Error(data.error)) : resolve(data.value));
			worker.onerror = (event) => reject(new Error(event.message));
			worker.postMessage({ id: 0, step: "load", value: { script, program: "p", globalName: "bad" } });
		});
		equal(answer, ["net", "read", "write", "run", "env", "sys"].map((name) => `${name} NotCapable`).join(", "));
	} finally {
		worker.terminate();
	}
});
