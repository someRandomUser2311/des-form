/** The content library: skills, templates, craft guides and design systems. */
import {
	commands,
	type CheckRow,
	type CraftGuide,
	type CraftItem,
	type DesignDetail_Serialize,
	type DesignDraft_Deserialize,
	type FolderCheck,
	type LibFile,
	type LibraryItem_Serialize,
	type LibraryList,
	type NewSkill,
	type ProjectRef,
	type Skill,
	type Template,
	type Token
} from './bindings';
import { call, type DesignSystem, type ProjectInfo } from './projects.ts';

export type { CheckRow, CraftGuide, CraftItem, FolderCheck, LibFile, LibraryList, NewSkill, ProjectRef, Skill, Template, Token };
export type LibraryItem = LibraryItem_Serialize;
export type DesignDetail = DesignDetail_Serialize;
export type DesignDraft = DesignDraft_Deserialize;
export type Shelf = 'skills' | 'templates' | 'design-systems';

export const libraryList = () => call(() => commands.libraryList());
export const skillDetail = (id: string) => call(() => commands.librarySkill(id));
export const templateDetail = (id: string) => call(() => commands.libraryTemplate(id));
export const craftText = (id: string) => call(() => commands.libraryCraftText(id));
export const setCraft = (ids: string[]) => call(() => commands.librarySetCraft(ids));
export const checkSkillFolder = (path: string) => call(() => commands.libraryCheckSkill(path));
export const importSkill = (path: string) => call(() => commands.libraryImportSkill(path));
export const writeSkill = (input: NewSkill) => call(() => commands.libraryWriteSkill(input));
export const deleteSkill = (id: string) => call(() => commands.libraryDeleteSkill(id));
export const revealLibrary = (shelf: Shelf, id: string | null = null) => call(() => commands.libraryReveal(shelf, id));
export const setProjectSkill = (projectId: string, skillId: string | null) => call(() => commands.projectSetSkill(projectId, skillId));

export const designDetail = (id: string) => call(() => commands.dsDetail(id));
export const checkDesignFolder = (path: string) => call(() => commands.dsCheck(path));
export const importDesignSystem = (path: string, name: string) => call(async () => (await commands.dsImport(path, name)) as DesignSystem);
export const deleteDesignSystem = (id: string) => call(() => commands.dsDelete(id));
export const draftDesignSystem = (input: DesignDraft) => call(async () => (await commands.dsDraft(input)) as ProjectInfo);
export const saveDesignSystem = (projectId: string) => call(async () => (await commands.dsSave(projectId)) as DesignSystem);
