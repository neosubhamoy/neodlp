/** Starts a worker without any permissions that runs `code`, a CommonJS script. */
export function startWorker(code) {
	// Deno reads modules itself before running them, which took 200 MB of memory for this much code.
	// So the module is tiny and gets the code as text. The path only has to be valid on every system.
	const boot = `import { createRequire } from "node:module";
		globalThis.onmessage = ({ data }) => new Function("require", data)(createRequire("file:///C:/"));`;
	const url = URL.createObjectURL(new Blob([boot], { type: "text/javascript" }));
	const worker = new Worker(url, { type: "module", deno: { permissions: "none" } });
	worker.postMessage(code);
	return worker;
}
