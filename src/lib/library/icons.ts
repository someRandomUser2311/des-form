/** Lucide icons named in library front matter (`icon: gauge`), as components. */
import {
	Accessibility,
	BadgeDollarSign,
	Ban,
	Brain,
	CalendarRange,
	Footprints,
	Gauge,
	Languages,
	LayoutTemplate,
	Mail,
	Megaphone,
	Move,
	Newspaper,
	Palette,
	Presentation,
	Ruler,
	ScanEye,
	Smartphone,
	Table2,
	TextCursorInput,
	Type,
	WandSparkles
} from '@lucide/svelte';
import type { Component } from 'svelte';

const ICONS: Record<string, Component> = {
	accessibility: Accessibility,
	'badge-dollar-sign': BadgeDollarSign,
	ban: Ban,
	brain: Brain,
	'calendar-range': CalendarRange,
	footprints: Footprints,
	gauge: Gauge,
	languages: Languages,
	'layout-template': LayoutTemplate,
	mail: Mail,
	megaphone: Megaphone,
	move: Move,
	newspaper: Newspaper,
	palette: Palette,
	presentation: Presentation,
	ruler: Ruler,
	'scan-eye': ScanEye,
	smartphone: Smartphone,
	'table-2': Table2,
	'text-cursor-input': TextCursorInput,
	type: Type,
	'wand-sparkles': WandSparkles
};

/** The icon for a name; skills from elsewhere fall back to a wand. */
export const iconFor = (name: string | null | undefined): Component => (name && ICONS[name]) || WandSparkles;
