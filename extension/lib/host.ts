import type { AppRequest, AppState } from "@/types/index";

const HOST = "com.neosubhamoy.neodlp";

export type Failure =
	| Exclude<AppState, "ready">
	/** The page has no video that can be downloaded. */
	| "nothing"
	/** The app no longer knows the video. */
	| "expired"
	| "failed";

export class AppError extends Error {
	constructor(
		readonly code: Failure,
		message?: string,
	) {
		super(message ?? code);
	}
}

interface HostMessage {
	status: "received" | "success" | "error";
	code?: string;
	message?: string;
	/** The app's answer, as JSON. */
	response?: string;
}

const failures: Record<string, Failure> = {
	not_running: "not_running",
	server_off: "server_off",
	no_app: "not_installed",
	nothing: "nothing",
	expired: "expired",
};

/** Browsers only say in words why there is no messaging host. */
export function disconnectFailure(reason: string | undefined): Failure {
	return /not found|no such native application|forbidden/i.test(reason ?? "")
		? "not_installed"
		: "not_running";
}

/**
 * Sends one request to the app. The browser starts the messaging host for it, which ends after
 * the answer. An app from before 1.0.0 never answers what it doesn't know.
 */
export function ask<T = unknown>(
	request: AppRequest,
	timeout: number,
): Promise<T> {
	return new Promise((resolve, reject) => {
		const port = browser.runtime.connectNative(HOST);
		const timer = setTimeout(
			() => finish(() => reject(new AppError("outdated"))),
			timeout,
		);
		const finish = (settle: () => void) => {
			clearTimeout(timer);
			settle();
			port.disconnect();
		};
		port.onMessage.addListener((message: HostMessage) => {
			if (message.status === "error") {
				// The host from before 1.0.0 has no codes: it only fails if the app isn't running.
				const code = failures[message.code ?? "not_running"] ?? "failed";
				finish(() => reject(new AppError(code, message.message)));
			} else if (message.status === "success") {
				finish(() => {
					const answer = parse(message.response);
					if (answer?.status === "success") resolve(answer as T);
					else {
						const code = failures[String(answer?.code)] ?? "failed";
						reject(new AppError(code));
					}
				});
			}
		});
		port.onDisconnect.addListener((closed) => {
			clearTimeout(timer);
			// Firefox tells it on the port, others here.
			const error =
				(closed as { error?: { message: string } | null }).error ??
				browser.runtime.lastError;
			reject(new AppError(disconnectFailure(error?.message), error?.message));
		});
		port.postMessage(request);
	});
}

function parse(text: string | undefined): Record<string, unknown> | null {
	try {
		return JSON.parse(text ?? "");
	} catch {
		return null;
	}
}
