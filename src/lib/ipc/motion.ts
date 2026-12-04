/** Animate mode: motion.json with its playback plan, and timeline edits. */
import { commands, type MotionSpec_Deserialize } from './bindings';
import { call } from './projects.ts';
import type { MotionSpec } from '#lib/animate/spec.ts';
import type { MotionPlayTrack } from '#lib/bridge/protocol.ts';

export type PerfClass = 'compositor' | 'paint' | 'layout';

/** A scene of the playback plan (kiln-motion `PlanScene`). */
export interface PlanScene {
	id: string;
	title: string;
	trigger: string;
	target: string | null;
	tracks: (MotionPlayTrack & { elements: string; easingLabel: string; perf: PerfClass })[];
}

export interface MotionState {
	spec: MotionSpec;
	/** motion.json doesn't parse or validate: the timeline is read-only. */
	errors: string[];
	plan: { scenes: PlanScene[] };
	perf: { tracks: { id: string; class: PerfClass; note: string }[]; warnings: string[] };
	/** Tracks whose generated code was edited by hand. */
	custom: string[];
	css: string;
	js: string;
}

export interface MotionSaved {
	state: MotionState;
	/** Files written: motion.json, motion.css, motion.js, linked pages. */
	changed: string[];
}

export const motionState = (projectId: string) => call(async () => (await commands.motionState(projectId)) as unknown as MotionState);

/** Write the spec and regenerate the code; `regenerate` overwrites these custom tracks. */
export const motionWrite = (projectId: string, spec: MotionSpec, regenerate: string[], label: string) =>
	call(async () => (await commands.motionWrite(projectId, spec as unknown as MotionSpec_Deserialize, regenerate, label)) as unknown as MotionSaved);
