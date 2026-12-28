import { useEffect, useState } from "react";
import { ThemeProvider } from "@/lib/theme-provider";
import { defaultSettings, loadSettings } from "@/lib/settings";

function App({ children }: { children: React.ReactNode }) {
	const [settings, setSettings] = useState(defaultSettings);

	useEffect(() => {
		loadSettings().then(setSettings, (error) =>
			console.error("Failed to load settings:", error),
		);
	}, []);

	return (
		<ThemeProvider defaultTheme={settings.theme} storageKey="vite-ui-theme">
			{children}
		</ThemeProvider>
	);
}

export default App;
