import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";

/** A release's changelog, which is Markdown. HTML and pictures in it are left out. */
export function Changelog({ text }: { text?: string }) {
	if (!text?.trim()) {
		return (
			<p className="text-sm text-muted-foreground">
				This release has no changelog.
			</p>
		);
	}
	return (
		<div className="flex flex-col gap-3 text-sm wrap-anywhere">
			<Markdown
				remarkPlugins={[remarkGfm]}
				skipHtml
				components={{
					h1: ({ children }) => (
						<h1 className="text-lg font-semibold">{children}</h1>
					),
					h2: ({ children }) => (
						<h2 className="text-base font-semibold">{children}</h2>
					),
					h3: ({ children }) => (
						<h3 className="text-base font-medium">{children}</h3>
					),
					ul: ({ children }) => (
						<ul className="list-disc pl-5 space-y-1">{children}</ul>
					),
					ol: ({ children }) => (
						<ol className="list-decimal pl-5 space-y-1">{children}</ol>
					),
					li: ({ children }) => <li>{children}</li>,
					blockquote: ({ children }) => (
						<blockquote className="border-l-2 pl-3 space-y-1 text-muted-foreground">
							{children}
						</blockquote>
					),
					code: ({ children }) => (
						<code className="rounded bg-muted px-1 font-mono text-xs">
							{children}
						</code>
					),
					pre: ({ children }) => (
						<pre className="overflow-x-auto rounded-md bg-muted p-2">
							{children}
						</pre>
					),
					table: ({ children }) => (
						<div className="overflow-x-auto">
							<table className="w-full text-xs">{children}</table>
						</div>
					),
					th: ({ children }) => (
						<th className="border px-2 py-1 text-left">{children}</th>
					),
					td: ({ children }) => (
						<td className="border px-2 py-1">{children}</td>
					),
					a: ({ children, href }) => (
						<a
							className="underline underline-offset-2"
							href={href}
							target="_blank"
							rel="noreferrer"
						>
							{children}
						</a>
					),
					img: () => null,
				}}
			>
				{text}
			</Markdown>
		</div>
	);
}
