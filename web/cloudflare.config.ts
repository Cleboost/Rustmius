import { defineConfig } from "cf/config";

export default defineConfig({
	accountId: "3d227439b159fa507315610347a6d039",
	worker: {
		name: "rustmius-web",
		compatibilityDate: "2026-01-01",
		assets: {
			notFoundHandling: "single-page-application",
		},
		domains: [
			"rustmius.cleboost.com",
		],
	},
});
