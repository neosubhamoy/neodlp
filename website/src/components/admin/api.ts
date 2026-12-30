/** Throws an error with a message for the user. */
export async function request<T>(url: string, init?: RequestInit): Promise<T> {
	let response: Response;
	try {
		response = await fetch(url, init);
	} catch {
		throw new Error("The server can't be reached");
	}
	// Logged out meanwhile.
	if (response.status === 401 && url.startsWith("/api/admin"))
		window.location.assign("/admin/login");
	const body: any = await response.json().catch(() => null);
	if (!response.ok)
		throw new Error(
			body?.error ?? body?.message ?? `The server answered ${response.status}`,
		);
	return body;
}

/** With `body` as JSON. */
export const send = <T>(method: string, url: string, body: unknown) =>
	request<T>(url, {
		method,
		headers: { "Content-Type": "application/json" },
		body: JSON.stringify(body),
	});

export const post = <T>(url: string, body: unknown) =>
	send<T>("POST", url, body);
