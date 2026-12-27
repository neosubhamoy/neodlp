// Goes into the 0.4.6 that `upgrade.py bridge` updates (see checks.yml): presses the buttons a user
// would, as WebViews on macOS can't be driven from outside.
const pressing = setInterval(() => {
	const press = (name) => {
		const button = [...document.querySelectorAll("button")].find(
			(button) => button.textContent.trim() === name && !button.disabled,
		);
		button?.click();
		return Boolean(button);
	};
	// The changelog's button. The other one opens it.
	if (press("Update")) clearInterval(pressing);
	else press("Update Now");
}, 1000);
