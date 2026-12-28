import { getCollection } from "astro:content";
import { toFumadocsSource } from "@fumadocs/astro/source";
import { llms, loader } from "fumadocs-core/source";

export const source = loader(
	toFumadocsSource(await getCollection("docs"), await getCollection("meta")),
	{ baseUrl: "/docs" },
);

/** The documentation as Markdown, for AI agents. */
export const docsLlms = llms(source, {
	renderPage: async (page) => `# ${page.data.title} (${page.url})

${page.data.description ?? ""}

${await page.data.getText("processed")}`,
});
