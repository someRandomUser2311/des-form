/**
 * Model roles: which model does what (app-wide and per project), pins from the
 * composer's model menu, routing settings and the live route preview.
 */
import {
	commands,
	type AgentRole,
	type Pin,
	type ProjectRoles_Serialize,
	type RoleInfo_Serialize,
	type RoleSettings_Serialize,
	type RoleSource,
	type RouteRequest_Deserialize,
	type Routed_Serialize,
	type Routing
} from './bindings';
import { ipcCall as call } from './agent.ts';

export type { AgentRole, Pin, RoleSource, Routing };
export type RoleInfo = RoleInfo_Serialize;
export type RoleSettings = RoleSettings_Serialize;
export type ProjectRoles = ProjectRoles_Serialize;
export type Routed = Routed_Serialize;
export type RouteRequest = RouteRequest_Deserialize;

export const roleSettings = () => call(() => commands.roleSettings());
export const setRoleModel = (projectId: string | null, role: AgentRole, modelId: string | null) =>
	call(() => commands.setRoleModel(projectId, role, modelId));
export const setRouting = (routing: Routing) => call(() => commands.setRouting(routing));
export const resetRoles = () => call(() => commands.resetRoles());
export const projectRoles = (projectId: string) => call(() => commands.projectRoles(projectId));
export const setProjectPlanApply = (projectId: string, planApply: boolean | null) =>
	call(() => commands.setProjectPlanApply(projectId, planApply));
export const setChatPin = (projectId: string, pin: Pin | null) => call(() => commands.setChatPin(projectId, pin));
export const routeMessage = (projectId: string, request: RouteRequest) => call(() => commands.routeMessage(projectId, request));

export const ROLES: { key: AgentRole; name: string; cls: string; desc: string; needs: ('tools' | 'vision')[] }[] = [
	{
		key: 'lead',
		name: 'Design lead',
		cls: 'lead',
		desc: 'Thinking and major design: first drafts from a brief, new sections, layout changes, restyles across files, plans for big changes.',
		needs: ['tools']
	},
	{
		key: 'editor',
		name: 'Editor',
		cls: 'editor',
		desc: 'Small, scoped edits: selected elements, comment fixes, copy and style tweaks. Pick something fast.',
		needs: ['tools']
	},
	{ key: 'vision', name: 'Vision', cls: 'vision', desc: 'Reads images: screenshots and reference images attached to a message.', needs: ['vision'] },
	{ key: 'motion', name: 'Motion', cls: 'motion', desc: 'Designs UI animations and answers motion requests in chat.', needs: ['tools'] },
	{ key: 'utility', name: 'Utility', cls: '', desc: 'Housekeeping: chat titles, revision labels and summaries. Pick something cheap.', needs: [] }
];

export const roleName = (r: AgentRole | null | undefined) => ROLES.find((x) => x.key === r)?.name ?? 'Agent';
export const roleClass = (r: AgentRole | null | undefined) => ROLES.find((x) => x.key === r)?.cls ?? '';

export function sourceLabel(s: RoleSource | null | undefined): string {
	switch (s) {
		case 'pinned':
			return 'chosen in the menu';
		case 'project':
			return 'project override';
		case 'app':
			return 'app default';
		case 'sameAsLead':
			return 'same as Design lead';
		case 'defaultModel':
			return 'default model';
		default:
			return '';
	}
}