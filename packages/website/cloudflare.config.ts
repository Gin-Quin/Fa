import { defineConfig } from "cf/config";

export default defineConfig({
	accountId: "98507ae09bdfa35f515e6ea6402221e2",
	worker: {
		name: "fa",
		compatibilityDate: "2026-11-12",
		workersDev: true,
		domains: ["fa-lang.dev"],
		assets: {
			htmlHandling: "drop-trailing-slash",
		},
	},
});
