// Makes the one file that the app ships: `npm run build`. It is committed, so that building the app
// needs neither Node nor a network; the checks compare it with these sources.
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { builtinModules } from "node:module";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const here = (path) => fileURLToPath(new URL(path, import.meta.url));
const { version } = JSON.parse(readFileSync(here("package.json"), "utf8"));
const packages = new Set();

/** Deno wants Node's own modules with their prefix. */
const nodePrefix = {
	name: "node-prefix",
	setup(build) {
		const names = new Set(builtinModules.filter((name) => !name.startsWith("_") && !name.startsWith("node:")));
		build.onResolve({ filter: /^[a-z_/0-9]+$/ }, ({ path }) =>
			names.has(path) ? { path: `node:${path}`, external: true } : null,
		);
	},
};

/** jsdom and css-tree read files beside them, which one file doesn't have. */
const embedFiles = {
	name: "embed-files",
	setup(build) {
		const change = (filter, pattern, text) =>
			build.onLoad({ filter }, ({ path }) => {
				const code = readFileSync(path, "utf8");
				if (!pattern.test(code)) throw new Error(`${path} has changed`);
				return { contents: code.replace(pattern, (_, kept) => (typeof kept === "string" ? kept : text)), loader: "js" };
			});
		const css = readFileSync(here("node_modules/jsdom/lib/jsdom/browser/default-stylesheet.css"), "utf8");
		change(/computed-style\.js$/, /fs\.readFileSync\([\s\S]*?\n\)/, JSON.stringify(css));
		change(/XMLHttpRequest-impl\.js$/, /require\.resolve\("\.\/xhr-sync-worker\.js"\)/, "null");
		change(
			/css-tree[\\/]lib[\\/](data|data-patch|version)\.js$/,
			/import \{ createRequire \}[^\n]*\n([\s\S]*?)const require = createRequire[^\n]*\n/,
			"",
		);
		// Optional for jsdom, and a program of its own for every system.
		build.onResolve({ filter: /^canvas$/ }, () => ({ path: "canvas", namespace: "missing" }));
		build.onLoad({ filter: /.*/, namespace: "missing" }, () => ({ contents: 'throw new Error("not included")' }));
	},
};

async function bundle(entry, options) {
	const result = await build({
		entryPoints: [here(entry)],
		absWorkingDir: here("."),
		bundle: true,
		platform: "node",
		format: "esm",
		target: "es2023",
		minify: true,
		legalComments: "none",
		metafile: true,
		write: false,
		logLevel: "warning",
		// Or the one of the app, in the folder above, has a say.
		tsconfigRaw: {},
		...options,
	});
	for (const file of Object.keys(result.metafile.inputs)) {
		const name = file.match(/^.*node_modules\/((?:@[^/]+\/)?[^/]+)\//);
		if (name) packages.add(name[0]);
	}
	return result.outputFiles[0].text;
}

const worker = await bundle("src/worker.js", {
	format: "cjs",
	banner: { js: '"use strict";' },
	plugins: [nodePrefix, embedFiles],
});
const server = await bundle("src/main.js", {
	define: { VERSION: JSON.stringify(version) },
	plugins: [
		{
			name: "worker-code",
			setup(build) {
				build.onResolve({ filter: /^worker-code$/ }, () => ({ path: "worker-code", namespace: "worker" }));
				build.onLoad({ filter: /.*/, namespace: "worker" }, () => ({ contents: worker, loader: "text" }));
			},
		},
	],
});

const licenses = [...packages].sort().map((path) => {
	const { name, version, license } = JSON.parse(readFileSync(here(`${path}package.json`), "utf8"));
	const files = readdirSync(here(path)).filter((file) => /^(licen[sc]e|copying|notice)/i.test(file)).sort();
	const texts = files.map((file) => readFileSync(here(path + file), "utf8").replaceAll("\r\n", "\n").trim());
	return [`${name} ${version} (${license})`, ...texts].join("\n\n");
});
// For the test.
mkdirSync(here("dist"), { recursive: true });
writeFileSync(here("dist/worker.js"), worker);
const out = here("../src-tauri/resources/pot/");
writeFileSync(`${out}neodlp-pot.js`, server);
writeFileSync(
	`${out}licenses.txt`,
	`neodlp-pot.js contains these libraries:\n\n${licenses.join(`\n\n${"-".repeat(80)}\n\n`)}\n`,
);
console.log(`${(server.length / 1024 / 1024).toFixed(1)} MB, ${packages.size} libraries`);
