import { asMarkdown } from "fumadocs-core/server";
import { ImageZoom } from "fumadocs-ui/components/image-zoom";

interface Props {
	/** Of the files `public/screenshots/<name>-light.webp` and `-dark.webp`. */
	name: string;
	alt: string;
}

/** A picture of the app in the theme of the page. The browser only loads the one it shows. */
export function Screenshot({ name, alt }: Props) {
	const picture = (theme: "light" | "dark") => ({
		src: `/screenshots/${name}-${theme}.webp`,
		alt,
		width: 2160,
		height: 1360,
	});
	if (asMarkdown()) return <img {...picture("light")} alt={alt} />;
	const image = (theme: "light" | "dark") => (
		<ImageZoom
			{...picture(theme)}
			loading="lazy"
			className="my-0 rounded-lg border shadow-sm"
		/>
	);
	return (
		<div className="not-prose my-6">
			<div className="dark:hidden">{image("light")}</div>
			<div className="hidden dark:block">{image("dark")}</div>
		</div>
	);
}
