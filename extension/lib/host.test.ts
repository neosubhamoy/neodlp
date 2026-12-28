import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ask } from "@/lib/host";

type Listener = (value: unknown) => void;

function connect() {
	const listeners = {} as Record<"message" | "disconnect", Listener>;
	const on = (name: "message" | "disconnect") => ({
		addListener: (listener: Listener) => {
			listeners[name] = listener;
		},
	});
	const port = {
		postMessage: vi.fn(),
		disconnect: vi.fn(),
		onMessage: on("message"),
		onDisconnect: on("disconnect"),
	};
	const runtime = {
		connectNative: () => port,
		lastError: undefined as { message: string } | undefined,
	};
	vi.stubGlobal("browser", { runtime });
	return { port, runtime, listeners };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

const ping = { command: "ping" } as const;

it("returns the app's answer", async () => {
	const { port, listeners } = connect();
	const answer = ask(ping, 1000);
	expect(port.postMessage).toHaveBeenCalledWith(ping);
	listeners.message({ status: "received" });
	const response = '{"status":"success","version":"1.0.0"}';
	listeners.message({ status: "success", response });
	expect(await answer).toEqual({ status: "success", version: "1.0.0" });
	expect(port.disconnect).toHaveBeenCalled();
});

it.each([
	[{ status: "error", code: "server_off" }, "server_off"],
	[{ status: "error", code: "no_app" }, "not_installed"],
	[{ status: "error", message: "an older host" }, "not_running"],
	[
		{ status: "success", response: '{"status":"error","code":"nothing"}' },
		"nothing",
	],
	[{ status: "success", response: "Error receiving response" }, "failed"],
])("explains a failure: %j", async (message, code) => {
	const { listeners } = connect();
	const answer = ask(ping, 1000);
	listeners.message(message);
	await expect(answer).rejects.toMatchObject({ code });
});

it.each([
	["Specified native messaging host not found.", "not_installed"],
	["No such native application com.neosubhamoy.neodlp", "not_installed"],
	["Native host has exited.", "not_running"],
])("knows whether the app is installed: %s", async (reason, code) => {
	const chrome = connect();
	const answer = ask(ping, 1000);
	chrome.runtime.lastError = { message: reason };
	chrome.listeners.disconnect(chrome.port);
	await expect(answer).rejects.toMatchObject({ code });

	const firefox = connect();
	const other = ask(ping, 1000);
	firefox.listeners.disconnect({ error: { message: reason } });
	await expect(other).rejects.toMatchObject({ code });
});

it("takes silence for an old app", async () => {
	const { port, listeners } = connect();
	const answer = expect(ask(ping, 1000)).rejects.toMatchObject({
		code: "outdated",
	});
	listeners.message({ status: "received" });
	vi.advanceTimersByTime(1000);
	await answer;
	expect(port.disconnect).toHaveBeenCalled();
});
