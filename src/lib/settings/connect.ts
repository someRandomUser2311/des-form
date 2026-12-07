import { addModel, saveProvider, testProvider, type Check, type ProviderRow, type TestOutcome } from '#lib/ipc/llm.ts';
import { modelList, toInput, type ProviderDraft } from './draft.ts';

/**
 * Save the form (keys go to the encrypted key file), add the named models/deployments, and
 * clear the typed key from the form so it doesn't linger in the UI.
 */
export async function saveDraft(d: ProviderDraft): Promise<ProviderRow> {
	const p = await saveProvider(toInput(d));
	d.id = p.id;
	d.apiKey = '';
	d.keyHint = p.keyHint;
	d.keepKey = p.keyHint != null;
	for (const h of d.headers) {
		if (h.secret && h.value) {
			h.stored = true;
			h.value = '';
		}
	}
	for (const name of modelList(d)) await addModel(p.id, name);
	return p;
}

/** Save, then run the 4 checks against the first named model (or one picked from /models). */
export async function saveAndTest(d: ProviderDraft, onCheck: (c: Check) => void): Promise<TestOutcome> {
	const p = await saveDraft(d);
	return testProvider(p.id, modelList(d)[0] ?? null, onCheck);
}
