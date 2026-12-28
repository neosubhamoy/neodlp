import { navigate } from "astro:transitions/client";
import {
	type SerializedPageTree,
	useFumadocsLoader,
} from "fumadocs-core/source/client";
import type { TOCItemType } from "fumadocs-core/toc";
import { DocsLayout } from "fumadocs-ui/layouts/docs";
import {
	DocsDescription,
	DocsPage,
	DocsTitle,
	MarkdownCopyButton,
	ViewOptionsPopover,
} from "fumadocs-ui/layouts/docs/page";
import { RootProvider } from "fumadocs-ui/provider/astro";
import type { ReactNode } from "react";
import DocsSearch from "@/components/docs/search";

const REPOSITORY = "https://github.com/neosubhamoy/neodlp";

export interface DocsProps {
	/** `Astro.url.pathname` */
	pathname: string;
	/** `Astro.params` */
	params: Record<string, string | undefined>;
	tree: SerializedPageTree;
	title: string;
	description?: string;
	toc: TOCItemType[];
	markdownUrl: string;
	/** Of the page's file, below `website/content/docs`. */
	file: string;
	children?: ReactNode;
}

/** A page of the documentation. Its content is passed as children. */
export function Docs({
	pathname,
	params,
	tree,
	title,
	description,
	toc,
	markdownUrl,
	file,
	children,
}: DocsProps) {
	const data = useFumadocsLoader({ tree });

	return (
		<RootProvider
			pathname={pathname}
			params={params}
			navigate={navigate}
			search={{ SearchDialog: DocsSearch }}
		>
			<DocsLayout
				tree={data.tree}
				nav={{
					title: (
						<>
							<img src="/neodlp.svg" alt="" className="size-6" />
							NeoDLP
						</>
					),
				}}
				githubUrl={REPOSITORY}
				links={[
					{ text: "Download", url: "/download" },
					{ text: "Browser Extension", url: "/extension" },
				]}
			>
				<DocsPage toc={toc}>
					<DocsTitle>{title}</DocsTitle>
					<DocsDescription>{description}</DocsDescription>
					<div className="flex flex-row items-center gap-2 border-b pb-6">
						<MarkdownCopyButton markdownUrl={markdownUrl} />
						<ViewOptionsPopover
							markdownUrl={markdownUrl}
							githubUrl={`${REPOSITORY}/blob/main/website/content/docs/${file}`}
						/>
					</div>
					{children}
				</DocsPage>
			</DocsLayout>
		</RootProvider>
	);
}
