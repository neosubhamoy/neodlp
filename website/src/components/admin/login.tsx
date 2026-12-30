import { type FormEvent, useState } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { post } from "./api";
import { Field, Problem } from "./shared";

type Step = "password" | "code" | "backup";

export default function Login() {
	const [step, setStep] = useState<Step>("password");
	const [error, setError] = useState("");
	const [busy, setBusy] = useState(false);

	function go(step: Step) {
		setStep(step);
		setError("");
	}

	/** Returns whether a code is needed as well. */
	async function logIn(form: FormData): Promise<boolean> {
		if (step === "password") {
			const { twoFactorRedirect } = await post<{ twoFactorRedirect?: boolean }>(
				"/api/auth/sign-in/email",
				{ email: form.get("email"), password: form.get("password") },
			);
			return twoFactorRedirect === true;
		}
		const code = String(form.get("code")).replace(/\s/g, "");
		const kind = step === "code" ? "verify-totp" : "verify-backup-code";
		await post(`/api/auth/two-factor/${kind}`, { code });
		return false;
	}

	async function submit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		const form = new FormData(event.currentTarget);
		setBusy(true);
		setError("");
		try {
			if (await logIn(form)) {
				go("code");
				setBusy(false);
			} else window.location.assign("/admin");
		} catch (error) {
			setError((error as Error).message);
			setBusy(false);
		}
	}

	return (
		<main className="flex min-h-screen items-center justify-center p-4">
			<form
				onSubmit={submit}
				method="post"
				className="flex w-full max-w-sm flex-col gap-5 rounded-xl border bg-card p-6"
			>
				<div className="flex items-center gap-3">
					<img src="/neodlp.svg" alt="" className="size-10 rounded-lg" />
					<div>
						<h1 className="font-semibold">NeoDLP Dashboard</h1>
						<p className="text-sm text-muted-foreground">
							NeoDLP administrative login
						</p>
					</div>
				</div>
				{step === "password" ? (
					<>
						<Field id="email" label="Email">
							<Input
								id="email"
								name="email"
								type="email"
								autoComplete="username"
								required
							/>
						</Field>
						<Field id="password" label="Password">
							<Input
								id="password"
								name="password"
								type="password"
								autoComplete="current-password"
								required
							/>
						</Field>
					</>
				) : (
					<Field
						key={step}
						id="code"
						label={step === "code" ? "Code from your app" : "Backup code"}
					>
						<Input
							id="code"
							name="code"
							autoFocus
							inputMode={step === "code" ? "numeric" : "text"}
							autoComplete={step === "code" ? "one-time-code" : "off"}
							placeholder={step === "code" ? "123456" : "abcde-12345"}
							required
						/>
					</Field>
				)}
				<Problem>{error}</Problem>
				<Button type="submit" disabled={busy}>
					{busy ? "Logging in" : "Log In"}
				</Button>
				{step !== "password" && (
					<div className="flex justify-between">
						<Button
							type="button"
							variant="link"
							size="sm"
							className="px-0"
							onClick={() => go("password")}
						>
							Back
						</Button>
						<Button
							type="button"
							variant="link"
							size="sm"
							className="px-0"
							onClick={() => go(step === "code" ? "backup" : "code")}
						>
							{step === "code" ? "Use a Backup Code" : "Use a Code"}
						</Button>
					</div>
				)}
			</form>
		</main>
	);
}
