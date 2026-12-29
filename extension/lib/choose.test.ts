import { expect, it, vi } from "vitest";
import { choose } from "@/lib/choose";
import { AppError, type Failure } from "@/lib/host";

const URL = "https://example.com/v";

/** An app that only knows the video as `known`. */
function app(known: string, found: string | Failure = known) {
	const failures: string[] = ["nothing", "not_running", "outdated"];
	return {
		open: vi.fn(async (id: string, _format: string) => {
			if (id !== known) throw new AppError("expired");
		}),
		lookUp: vi.fn(async (_url: string) => {
			if (failures.includes(found)) throw new AppError(found as Failure);
			return { id: found };
		}),
		search: vi.fn(async (_url: string) => {}),
	};
}

it("opens a video that the app knows", async () => {
	const known = app("a");
	await choose(known, "a", "137", URL);
	expect(known.open.mock.calls).toEqual([["a", "137"]]);
	expect(known.lookUp).not.toHaveBeenCalled();
	expect(known.search).not.toHaveBeenCalled();
});

it("looks it up again if the app was restarted since", async () => {
	const restarted = app("new");
	await choose(restarted, "old", "137", URL);
	expect(restarted.lookUp).toHaveBeenCalledWith(URL);
	expect(restarted.open.mock.calls).toEqual([
		["old", "137"],
		["new", "137"],
	]);
	expect(restarted.search).not.toHaveBeenCalled();
});

it("starts the app again if it was closed", async () => {
	const closed = app("new");
	closed.open.mockRejectedValueOnce(new AppError("not_running"));
	await choose(closed, "old", "best", URL);
	expect(closed.open).toHaveBeenLastCalledWith("new", "best");
	expect(closed.search).not.toHaveBeenCalled();
});

it.each([
	["the video is gone", "nothing"],
	["it no longer has the quality", "other"],
])("searches if %s", async (_, found) => {
	const changed = app("new", found);
	await choose(changed, "old", "137", URL);
	expect(changed.search).toHaveBeenCalledWith(URL);
});

it("reports other problems", async () => {
	const missing = app("new", "not_running");
	await expect(choose(missing, "old", "137", URL)).rejects.toMatchObject({
		code: "not_running",
	});
	const old = app("a");
	old.open.mockRejectedValue(new AppError("outdated"));
	await expect(choose(old, "a", "137", URL)).rejects.toMatchObject({
		code: "outdated",
	});
	expect(old.lookUp).not.toHaveBeenCalled();
	expect(missing.search).not.toHaveBeenCalled();
});
