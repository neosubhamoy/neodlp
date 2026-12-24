import { beforeEach, describe, expect, it } from "vitest";
import {
	setYtDlpAutoUpdateDefault,
	useSettingsPageStatesStore,
} from "@/services/store";

const autoUpdate = () =>
	useSettingsPageStatesStore.getState().settings.ytdlp_auto_update;

describe("the default of yt-dlp's auto-update", () => {
	beforeEach(() => setYtDlpAutoUpdateDefault(true));

	it("is used at launch and after a reset", () => {
		setYtDlpAutoUpdateDefault(false);
		expect(autoUpdate()).toBe(false);
		useSettingsPageStatesStore
			.getState()
			.setSettingsKey("ytdlp_auto_update", true);
		expect(autoUpdate()).toBe(true);
		useSettingsPageStatesStore.getState().resetSettings();
		expect(autoUpdate()).toBe(false);
	});
});
