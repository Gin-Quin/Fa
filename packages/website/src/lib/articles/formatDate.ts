/** `2026-11-30` becomes `November 30, 2026`. */
export const formatDate = (date: string) =>
	new Date(date).toLocaleDateString("en-US", {
		year: "numeric",
		month: "long",
		day: "numeric",
		timeZone: "UTC",
	});
