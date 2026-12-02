// Apply the saved theme before first paint to avoid a light/dark flash.
try {
	const t = localStorage.getItem('kiln-theme');
	if (t === 'light' || t === 'dark') document.documentElement.dataset.theme = t;
} catch {
	// storage unavailable: fall back to the system theme
}
