// Answers the yt-dlp plugin "bgutil": `GET /ping` and `POST /get_pot`.

/** `createMinter` as in `minter.js`; `now` in milliseconds. */
export function createHandler({ version, createMinter, log = console.log, now = Date.now }) {
	let current;
	let queue = Promise.resolve();

	async function mint(request) {
		// Another way to the internet looks like another visitor.
		const route = JSON.stringify([request.proxy ?? null, request.source_address ?? null]);
		const usable = current && current.route === route && now() < current.expires && !request.bypass_cache;
		if (!usable) {
			const minter = await createMinter(request);
			current?.minter.close();
			current = { minter, route, expires: now() + minter.lifetime * 1000 };
			log(`Ready to make tokens for ${minter.lifetime} seconds`);
		}
		try {
			return await current.minter.mint(request.content_binding);
		} catch (error) {
			// The next request starts afresh.
			current.minter.close();
			current = undefined;
			throw error;
		}
	}

	return async (request) => {
		// Browsers let websites connect to this computer, but name them.
		if (request.headers.has("origin")) return new Response(null, { status: 403 });
		const { pathname } = new URL(request.url);
		if (request.method === "GET" && pathname === "/ping") return Response.json({ version });
		if (request.method !== "POST" || pathname !== "/get_pot") return new Response(null, { status: 404 });
		try {
			const body = await request.json();
			if (typeof body?.content_binding !== "string" || !body.content_binding)
				return Response.json({ error: "content_binding is missing" }, { status: 400 });
			const result = queue.then(() => mint(body));
			queue = result.catch(() => {});
			const poToken = await result;
			log(`Made a token for ${body.content_binding}`);
			return Response.json({ poToken });
		} catch (error) {
			const message = String(error?.message ?? error);
			console.error(`Could not make a token: ${message}`);
			// The plugin only reads the message of an answer that is no HTTP error.
			return Response.json({ error: message });
		}
	};
}
