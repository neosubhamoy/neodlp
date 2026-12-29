import { IndianFlagIcon } from "@/components/icons";
import { Heart } from "lucide-react";

export default function Footer() {
	const manifest = browser.runtime.getManifest();

	return (
		<footer className="flex flex-col items-center justify-center text-center w-full">
			<p className="text-xs text-muted-foreground">
				<a href={manifest.homepage_url} target="_blank" className="">
					NeoDLP Extension
				</a>{" "}
				&copy; {new Date().getFullYear()} -{" "}
				<a
					href="https://github.com/neosubhamoy/neodlp-extension/blob/main/LICENSE"
					target="_blank"
				>
					MIT License
				</a>{" "}
				<br></br> Proudly made with{" "}
				<Heart className="inline size-3 mb-0.5 fill-primary stroke-primary" />{" "}
				in India{" "}
				<IndianFlagIcon className="inline h-auto w-4 ml-0.5 mb-[0.1rem]" />
			</p>
		</footer>
	);
}
