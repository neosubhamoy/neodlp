import { LogOut } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Accounts } from "./account";
import { ActiveUsers } from "./activity";
import { Announcements } from "./announcements";
import { post } from "./api";
import { Placements } from "./placements";
import { Problem } from "./shared";

export default function Dashboard(user: { email: string }) {
	const [email, setEmail] = useState(user.email);
	const [error, setError] = useState("");

	async function logOut() {
		try {
			await post("/api/auth/sign-out", {});
			window.location.assign("/admin/login");
		} catch (error) {
			setError((error as Error).message);
		}
	}

	return (
		<div className="mx-auto flex max-w-6xl flex-col gap-6 p-4 md:p-8">
			<header className="flex items-center gap-3">
				<img src="/neodlp.svg" alt="" className="size-10 rounded-lg" />
				<div className="min-w-0 flex-1">
					<h1 className="text-lg font-semibold">NeoDLP Dashboard</h1>
					<p className="truncate text-sm text-muted-foreground">{email}</p>
				</div>
				<Button
					variant="outline"
					size="icon"
					aria-label="Log out"
					onClick={logOut}
				>
					<LogOut />
				</Button>
			</header>
			<Problem>{error}</Problem>
			<Tabs defaultValue="users" className="gap-6">
				<TabsList className="max-w-full justify-start overflow-x-auto overflow-y-hidden [scrollbar-width:none]">
					<TabsTrigger value="users">Active Users</TabsTrigger>
					<TabsTrigger value="sponsored">Sponsored Content</TabsTrigger>
					<TabsTrigger value="announcements">Announcements</TabsTrigger>
					<TabsTrigger value="accounts">Accounts</TabsTrigger>
				</TabsList>
				<TabsContent value="users">
					<ActiveUsers />
				</TabsContent>
				<TabsContent value="sponsored">
					<Placements />
				</TabsContent>
				<TabsContent value="announcements">
					<Announcements />
				</TabsContent>
				<TabsContent value="accounts">
					<Accounts onProfile={({ email }) => setEmail(email)} />
				</TabsContent>
			</Tabs>
		</div>
	);
}
