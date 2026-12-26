// Gets a challenge from YouTube, lets the worker solve it, and mints tokens with the result.
import { getChallenge } from "bgutils-js/botguard";
import { buildURL, getHeaders } from "bgutils-js/utils";
import workerCode from "worker-code";
import { startWorker } from "./sandbox.js";

const REQUEST_KEY = "O43z0dpjhgX20SCx4KAo";
const REQUEST_TIMEOUT = 15_000;
const STEP_TIMEOUT = 10_000;
const SCRIPT_HOSTS = ["www.google.com", "www.youtube.com"];

/** Asks the worker to do one step after the other. */
class Sandbox {
	#waiting = new Map();
	#next = 0;
	#worker;

	constructor() {
		this.#worker = startWorker(workerCode);
		this.#worker.onmessage = ({ data }) => {
			const { resolve, reject } = this.#waiting.get(data.id) ?? {};
			if (data.error) reject?.(new Error(data.error));
			else resolve?.(data.value);
		};
		this.#worker.onerror = (event) => {
			event.preventDefault();
			for (const { reject } of this.#waiting.values()) reject(new Error(event.message));
		};
	}

	async do(step, value) {
		const id = this.#next++;
		let timer;
		try {
			return await new Promise((resolve, reject) => {
				this.#waiting.set(id, { resolve, reject });
				timer = setTimeout(() => reject(new Error(`YouTube's script didn't finish (${step})`)), STEP_TIMEOUT);
				this.#worker.postMessage({ id, step, value });
			});
		} finally {
			clearTimeout(timer);
			this.#waiting.delete(id);
		}
	}

	close() {
		this.#worker.terminate();
	}
}

/** A `fetch` that goes through the same proxy and address as yt-dlp, or fails. */
export function fetcher({ proxy, source_address: localAddress, disable_tls_verification: insecure }) {
	// Deno can only do that for the whole program.
	if (insecure) throw new Error("PO tokens need certificate checks to be on");
	let client;
	if (proxy || localAddress) {
		if (proxy && !/^(https?|socks5h?):\/\//i.test(proxy))
			throw new Error("PO tokens only work with HTTP, HTTPS and SOCKS5 proxies");
		client = Deno.createHttpClient({
			...(proxy && { proxy: { url: proxy } }),
			...(localAddress && { localAddress }),
		});
	}
	const get = async (url, options) => {
		const { hostname } = new URL(url);
		const signal = AbortSignal.timeout(REQUEST_TIMEOUT);
		const response = await fetch(url, { ...options, client, signal }).catch((error) => {
			throw new Error(`Could not reach ${hostname}: ${error.cause?.message ?? error.message}`);
		});
		if (!response.ok) throw new Error(`${hostname} answered with HTTP ${response.status}`);
		return response;
	};
	return { get, close: () => client?.close() };
}

export async function scriptOf(challenge, get) {
	const script = challenge.interpreterJavascript?.privateDoNotAccessOrElseSafeScriptWrappedValue;
	if (script) return script;
	const address = challenge.interpreterUrl?.privateDoNotAccessOrElseTrustedResourceUrlWrappedValue;
	if (!address) throw new Error("The challenge has no script");
	const url = new URL(address, "https://www.youtube.com/");
	if (url.protocol !== "https:" || !SCRIPT_HOSTS.includes(url.hostname))
		throw new Error(`The challenge's script is at an unexpected address: ${url.origin}`);
	return (await get(url)).text();
}

/** `request` is what the plugin sent. Its challenge comes from the video's page, if there was one. */
export async function createMinter(request) {
	const { get, close } = fetcher(request);
	const sandbox = new Sandbox();
	try {
		const challenge = request.challenge ?? (await getChallenge({ fetchFunction: get, requestKey: REQUEST_KEY }));
		const { program, globalName } = challenge;
		const answer = await sandbox.do("load", { script: await scriptOf(challenge, get), program, globalName });
		const response = await get(buildURL("GenerateIT", true), {
			method: "POST",
			headers: getHeaders(),
			body: JSON.stringify([REQUEST_KEY, answer]),
		});
		const [integrityToken, estimatedTtlSecs, mintRefreshThreshold, websafeFallbackToken] = await response.json();
		if (!integrityToken) throw new Error("YouTube didn't accept the answer to its challenge");
		await sandbox.do("start", { integrityToken, estimatedTtlSecs, mintRefreshThreshold, websafeFallbackToken });
		return {
			lifetime: Math.max(estimatedTtlSecs - (mintRefreshThreshold ?? 0), 60),
			mint: (binding) => sandbox.do("mint", binding),
			close: () => sandbox.close(),
		};
	} catch (error) {
		sandbox.close();
		throw error;
	} finally {
		close();
	}
}
