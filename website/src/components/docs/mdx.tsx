import { Step, Steps } from "fumadocs-ui/components/steps";
import { Tab, Tabs } from "fumadocs-ui/components/tabs";
import { DocsBody } from "fumadocs-ui/layouts/docs/page";
import defaultMdxComponents from "fumadocs-ui/mdx";
import type { MDXComponents } from "mdx/types";
import { Screenshot } from "./screenshot";

/** What the pages in `content/docs` can use without importing it. */
export default {
	...defaultMdxComponents,
	Screenshot,
	Step,
	Steps,
	Tab,
	Tabs,
	wrapper: DocsBody,
} satisfies MDXComponents;
