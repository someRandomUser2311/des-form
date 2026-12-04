//! Model roles (requirements §3.1): which model does what, app-wide and per
//! project, pins from the composer, routing settings and capability warnings.

use kiln_agent::{Route, RouteInput, Routing, route};
use kiln_core::KilnError;
use kiln_store::{APP_SCOPE, AgentRole, MessageRole, ModelRow, ProviderRow, Store};
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::State;

use super::settings::DEFAULT_MODEL;
use crate::state::{AppState, db_err};

pub const ROUTING: &str = "roles.routing";

fn chat_pin_key(chat_id: &str) -> String {
    format!("chat.pin.{chat_id}")
}
fn plan_apply_key(project_id: &str) -> String {
    format!("project.planApply.{project_id}")
}

/// A choice from the composer's model menu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Pin {
    Role {
        role: AgentRole,
    },
    #[serde(rename_all = "camelCase")]
    Model {
        model_id: String,
    },
}

/// Where a role's model came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum RoleSource {
    /// A model pinned in the composer.
    Pinned,
    /// The project's override.
    Project,
    /// The app-wide default (Settings → Model roles).
    App,
    /// Nothing set for the role: it uses the Design lead's model.
    SameAsLead,
    /// No roles set at all: the default model from Settings → Models.
    DefaultModel,
}

#[derive(Debug, Clone)]
pub struct Resolved {
    pub model: ModelRow,
    pub provider: ProviderRow,
    pub source: RoleSource,
}

fn load(store: &Store, model_id: &str) -> Option<(ModelRow, ProviderRow)> {
    let m = store.model(model_id).ok()?;
    let p = store.provider(&m.provider_id).ok()?;
    Some((m, p))
}

/// The model for `role` in a project (or app-wide when `project_id` is None).
pub fn resolve_role(
    store: &Store,
    project_id: Option<&str>,
    role: AgentRole,
) -> Result<Option<Resolved>, KilnError> {
    let found = |id: Option<String>, source| {
        id.and_then(|id| load(store, &id))
            .map(|(model, provider)| Resolved {
                model,
                provider,
                source,
            })
    };
    if let Some(pid) = project_id
        && let Some(r) = found(
            store.role_model(pid, role).map_err(db_err)?,
            RoleSource::Project,
        )
    {
        return Ok(Some(r));
    }
    if let Some(r) = found(
        store.role_model(APP_SCOPE, role).map_err(db_err)?,
        RoleSource::App,
    ) {
        return Ok(Some(r));
    }
    if role != AgentRole::Lead {
        return Ok(
            resolve_role(store, project_id, AgentRole::Lead)?.map(|r| Resolved {
                source: RoleSource::SameAsLead,
                ..r
            }),
        );
    }
    let default: Option<String> = store
        .setting::<Option<String>>(DEFAULT_MODEL)
        .map_err(db_err)?
        .flatten();
    Ok(found(default, RoleSource::DefaultModel))
}

/// What the role needs that the model lacks (requirements MR-8).
pub fn role_warnings(role: AgentRole, m: &ModelRow) -> Vec<String> {
    let mut out = vec![];
    let needs_tools = matches!(
        role,
        AgentRole::Lead | AgentRole::Editor | AgentRole::Motion
    );
    if needs_tools {
        match m.tools() {
            Some(false) => out.push(format!(
                "{}: no tool calling. Edits run in artifact mode (whole-file rewrites).",
                m.name
            )),
            None => out.push(format!(
                "{}: tool calling not tested yet. Run Test connection in Providers.",
                m.name
            )),
            Some(true) => {}
        }
    }
    if role == AgentRole::Vision {
        match m.vision() {
            Some(false) => out.push(format!("{}: no image input. Images can't be read.", m.name)),
            None => out.push(format!(
                "{}: image input not tested yet. Run Test connection in Providers.",
                m.name
            )),
            Some(true) => {}
        }
    }
    if role == AgentRole::Lead
        && let Some(w) = m.context_window
        && w < 100_000
    {
        out.push(format!(
            "{}: {}k context is small for whole-page work.",
            m.name,
            w / 1000
        ));
    }
    out
}

pub fn routing(store: &Store) -> Result<Routing, KilnError> {
    Ok(store
        .setting::<Routing>(ROUTING)
        .map_err(db_err)?
        .unwrap_or_default())
}

pub fn chat_pin(store: &Store, chat_id: &str) -> Result<Option<Pin>, KilnError> {
    Ok(store
        .setting::<Option<Pin>>(&chat_pin_key(chat_id))
        .map_err(db_err)?
        .flatten())
}

pub fn store_chat_pin(store: &Store, chat_id: &str, pin: Option<&Pin>) -> Result<(), KilnError> {
    store
        .set_setting(&chat_pin_key(chat_id), &pin)
        .map_err(db_err)
}

pub fn project_plan_apply(store: &Store, project_id: &str) -> Result<Option<bool>, KilnError> {
    Ok(store
        .setting::<Option<bool>>(&plan_apply_key(project_id))
        .map_err(db_err)?
        .flatten())
}

/// One role as Settings or the Studio shows it.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RoleInfo {
    pub role: AgentRole,
    /// The model set in this scope (app, or the project's override).
    pub model_id: Option<String>,
    /// The model the role actually uses.
    pub effective: Option<ModelRow>,
    pub provider_name: Option<String>,
    pub source: Option<RoleSource>,
    pub warnings: Vec<String>,
}

fn role_infos(store: &Store, project_id: Option<&str>) -> Result<Vec<RoleInfo>, KilnError> {
    let scope = project_id.unwrap_or(APP_SCOPE);
    let mut out = vec![];
    for role in AgentRole::ALL {
        let resolved = resolve_role(store, project_id, role)?;
        out.push(RoleInfo {
            role,
            model_id: store.role_model(scope, role).map_err(db_err)?,
            warnings: resolved
                .as_ref()
                .map(|r| role_warnings(role, &r.model))
                .unwrap_or_default(),
            provider_name: resolved.as_ref().map(|r| r.provider.name.clone()),
            source: resolved.as_ref().map(|r| r.source),
            effective: resolved.map(|r| r.model),
        });
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RoleSettings {
    pub roles: Vec<RoleInfo>,
    pub routing: Routing,
}

#[tauri::command]
#[specta::specta]
pub fn role_settings(state: State<'_, AppState>) -> Result<RoleSettings, KilnError> {
    let store = state.store();
    Ok(RoleSettings {
        roles: role_infos(&store, None)?,
        routing: routing(&store)?,
    })
}

/// Set (or clear, with None) a role's model, app-wide or for one project.
#[tauri::command]
#[specta::specta]
pub fn set_role_model(
    state: State<'_, AppState>,
    project_id: Option<String>,
    role: AgentRole,
    model_id: Option<String>,
) -> Result<(), KilnError> {
    let store = state.store();
    if let Some(id) = &model_id {
        store.model(id).map_err(db_err)?;
    }
    if let Some(pid) = &project_id {
        store.project(pid).map_err(db_err)?;
    }
    store
        .set_role_model(
            project_id.as_deref().unwrap_or(APP_SCOPE),
            role,
            model_id.as_deref(),
        )
        .map_err(db_err)?;
    tracing::info!(role = role.as_str(), project = ?project_id, model = ?model_id, "role model set");
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub fn set_routing(state: State<'_, AppState>, routing: Routing) -> Result<(), KilnError> {
    let r = Routing {
        editor_max_targets: routing.editor_max_targets.clamp(1, 50),
        editor_max_files: routing.editor_max_files.clamp(1, 20),
        editor_max_lines: routing.editor_max_lines.clamp(10, 5000),
        ..routing
    };
    state.store().set_setting(ROUTING, &r).map_err(db_err)
}

/// Clear the app-wide role models and routing settings.
#[tauri::command]
#[specta::specta]
pub fn reset_roles(state: State<'_, AppState>) -> Result<(), KilnError> {
    let store = state.store();
    store.clear_roles(APP_SCOPE).map_err(db_err)?;
    store
        .set_setting(ROUTING, &Routing::default())
        .map_err(db_err)
}

/// Roles as one project sees them, with its chat's pin.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRoles {
    pub roles: Vec<RoleInfo>,
    /// The project's plan-then-apply choice; None follows Settings.
    pub plan_apply: Option<bool>,
    pub routing: Routing,
    /// Kept for the rest of the chat.
    pub pin: Option<Pin>,
}

#[tauri::command]
#[specta::specta]
pub fn project_roles(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<ProjectRoles, KilnError> {
    let store = state.store();
    store.project(&project_id).map_err(db_err)?;
    let chat = store.ensure_chat(&project_id).map_err(db_err)?;
    Ok(ProjectRoles {
        roles: role_infos(&store, Some(&project_id))?,
        plan_apply: project_plan_apply(&store, &project_id)?,
        routing: routing(&store)?,
        pin: chat_pin(&store, &chat.id)?,
    })
}

#[tauri::command]
#[specta::specta]
pub fn set_project_plan_apply(
    state: State<'_, AppState>,
    project_id: String,
    plan_apply: Option<bool>,
) -> Result<(), KilnError> {
    let store = state.store();
    store.project(&project_id).map_err(db_err)?;
    store
        .set_setting(&plan_apply_key(&project_id), &plan_apply)
        .map_err(db_err)
}

/// Keep a role or model for the rest of the chat (None: back to Auto).
#[tauri::command]
#[specta::specta]
pub fn set_chat_pin(
    state: State<'_, AppState>,
    project_id: String,
    pin: Option<Pin>,
) -> Result<(), KilnError> {
    let store = state.store();
    let chat = store.ensure_chat(&project_id).map_err(db_err)?;
    store_chat_pin(&store, &chat.id, pin.as_ref())
}

/// What the composer is about to send.
#[derive(Debug, Clone, Default, Deserialize, Type)]
#[serde(rename_all = "camelCase", default)]
pub struct RouteRequest {
    pub text: String,
    pub selected: u32,
    pub comments: u32,
    /// Of those, comments pinned to an animation moment (they go to Motion).
    pub motion_comments: u32,
    pub images: u32,
    /// This message's pin; the chat's pin applies when None.
    pub pin: Option<Pin>,
    /// Escalated from an Editor run: always the Design lead.
    pub escalated: bool,
}

/// The decision for a message: role, reason, model, and the sub-steps it implies.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Routed {
    #[serde(flatten)]
    pub route: Route,
    pub model: Option<ModelRow>,
    pub provider_name: Option<String>,
    pub source: Option<RoleSource>,
    /// Images go to this Vision model first (the acting model can't read them).
    pub vision: Option<ModelRow>,
    /// Images are attached but no model can read them.
    pub vision_missing: bool,
}

/// Everything `agent_send` needs from routing, with resolved models.
pub struct Plan {
    pub routed: Routed,
    pub acting: Option<Resolved>,
    pub vision: Option<Resolved>,
}

pub fn plan_route(store: &Store, project_id: &str, req: &RouteRequest) -> Result<Plan, KilnError> {
    let chat = store.ensure_chat(project_id).map_err(db_err)?;
    let first_message = !store
        .list_messages(&chat.id)
        .map_err(db_err)?
        .iter()
        .any(|m| m.role == MessageRole::User);
    let pin = match &req.pin {
        Some(p) => Some(p.clone()),
        None => chat_pin(store, &chat.id)?,
    };
    let routing = routing(store)?;
    let pinned_role = match &pin {
        Some(Pin::Role { role }) => Some(*role),
        _ => None,
    };
    let mut r = if req.escalated {
        Route {
            role: AgentRole::Lead,
            reason: "escalated from the Editor".into(),
            auto: false,
        }
    } else {
        route(
            &RouteInput {
                text: &req.text,
                selected: req.selected,
                comments: req.comments,
                motion_comments: req.motion_comments,
                first_message,
                pinned: pinned_role,
            },
            &routing,
        )
    };
    let mut acting = resolve_role(store, Some(project_id), r.role)?;
    if !req.escalated
        && let Some(Pin::Model { model_id }) = &pin
        && let Some((model, provider)) = load(store, model_id)
    {
        acting = Some(Resolved {
            model,
            provider,
            source: RoleSource::Pinned,
        });
        r.reason = "model chosen in the menu".into();
        r.auto = false;
    }
    let mut vision = None;
    let mut vision_missing = false;
    if req.images > 0
        && let Some(a) = &acting
        && a.model.vision() != Some(true)
    {
        let v = resolve_role(store, Some(project_id), AgentRole::Vision)?
            .filter(|v| v.model.vision() != Some(false) && v.model.id != a.model.id);
        if routing.vision_prepass && v.is_some() {
            vision = v;
        } else if a.model.vision() == Some(false) || v.is_none() {
            vision_missing = a.model.vision() == Some(false) || !routing.vision_prepass;
        }
    }
    Ok(Plan {
        routed: Routed {
            route: r,
            model: acting.as_ref().map(|a| a.model.clone()),
            provider_name: acting.as_ref().map(|a| a.provider.name.clone()),
            source: acting.as_ref().map(|a| a.source),
            vision: vision.as_ref().map(|v| v.model.clone()),
            vision_missing,
        },
        acting,
        vision,
    })
}

/// Where a message would go, for the composer (updated as you type).
#[tauri::command]
#[specta::specta]
pub fn route_message(
    state: State<'_, AppState>,
    project_id: String,
    request: RouteRequest,
) -> Result<Routed, KilnError> {
    let store = state.store();
    store.project(&project_id).map_err(db_err)?;
    Ok(plan_route(&store, &project_id, &request)?.routed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kiln_store::{ModelSource, ProjectKind, ProjectRow, ProviderKind};

    fn setup() -> (Store, String, Vec<String>) {
        let s = Store::open_in_memory().unwrap();
        let p = s
            .save_provider(&ProviderRow {
                id: kiln_store::new_id(),
                kind: ProviderKind::Openai,
                name: "Mock".into(),
                base_url: "http://x/v1".into(),
                azure_api_version: None,
                azure_v1_route: false,
                headers: vec![],
                allow_private_network: true,
                key_hint: None,
                last_test: None,
                created_at: 0,
                updated_at: 0,
            })
            .unwrap();
        let ids = ["big", "mini", "eyes"]
            .iter()
            .map(|n| s.add_model(&p.id, n, ModelSource::Manual, None).unwrap().id)
            .collect::<Vec<_>>();
        let proj = ProjectRow::new(None, "P", ProjectKind::Landing, "/tmp/p");
        s.insert_project(&proj).unwrap();
        (s, proj.id, ids)
    }

    #[test]
    fn resolution_chain() {
        let (s, pid, ids) = setup();
        assert!(
            resolve_role(&s, Some(&pid), AgentRole::Editor)
                .unwrap()
                .is_none()
        );
        s.set_setting(DEFAULT_MODEL, &Some(ids[0].clone())).unwrap();
        let ed = resolve_role(&s, Some(&pid), AgentRole::Editor)
            .unwrap()
            .unwrap();
        assert_eq!(
            (ed.model.name.as_str(), ed.source),
            ("big", RoleSource::SameAsLead)
        );
        s.set_role_model(APP_SCOPE, AgentRole::Editor, Some(&ids[1]))
            .unwrap();
        let ed = resolve_role(&s, Some(&pid), AgentRole::Editor)
            .unwrap()
            .unwrap();
        assert_eq!(
            (ed.model.name.as_str(), ed.source),
            ("mini", RoleSource::App)
        );
        s.set_role_model(&pid, AgentRole::Editor, Some(&ids[2]))
            .unwrap();
        let ed = resolve_role(&s, Some(&pid), AgentRole::Editor)
            .unwrap()
            .unwrap();
        assert_eq!(
            (ed.model.name.as_str(), ed.source),
            ("eyes", RoleSource::Project)
        );
        // App scope ignores the project override.
        assert_eq!(
            resolve_role(&s, None, AgentRole::Editor)
                .unwrap()
                .unwrap()
                .model
                .name,
            "mini"
        );
        // A deleted model falls through.
        s.delete_model(&ids[2]).unwrap();
        assert_eq!(
            resolve_role(&s, Some(&pid), AgentRole::Editor)
                .unwrap()
                .unwrap()
                .model
                .name,
            "mini"
        );
    }

    #[test]
    fn routes_with_pins_and_vision() {
        let (s, pid, ids) = setup();
        s.set_setting(DEFAULT_MODEL, &Some(ids[0].clone())).unwrap();
        s.set_role_model(APP_SCOPE, AgentRole::Editor, Some(&ids[1]))
            .unwrap();
        s.set_role_model(APP_SCOPE, AgentRole::Vision, Some(&ids[2]))
            .unwrap();
        s.update_model(
            &ids[2],
            &kiln_store::ModelPatch {
                vision_override: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        let req = |text: &str, selected| RouteRequest {
            text: text.into(),
            selected,
            ..Default::default()
        };
        // First message is the brief (Design lead), unless it points at elements.
        let p = plan_route(&s, &pid, &req("a landing page", 0)).unwrap();
        assert_eq!(p.routed.route.reason, "new brief");
        let p = plan_route(&s, &pid, &req("make it bold", 1)).unwrap();
        assert_eq!(p.routed.route.role, AgentRole::Editor);
        let chat = s.ensure_chat(&pid).unwrap();
        let mut m = kiln_store::MessageRow::new(&chat.id, None, MessageRole::User, "brief");
        s.insert_message(&mut m).unwrap();

        let p = plan_route(&s, &pid, &req("make it bold", 1)).unwrap();
        assert_eq!(p.routed.route.role, AgentRole::Editor);
        assert_eq!(p.routed.model.unwrap().name, "mini");
        let p = plan_route(&s, &pid, &req("Redesign the hero", 0)).unwrap();
        assert_eq!(p.routed.model.unwrap().name, "big");

        // Images and a model without vision: Vision describes them first.
        let mut r = req("like this", 0);
        r.images = 1;
        let p = plan_route(&s, &pid, &r).unwrap();
        assert_eq!(p.routed.vision.unwrap().name, "eyes");

        // A pinned model wins; a chat pin applies when the message has none.
        r.pin = Some(Pin::Model {
            model_id: ids[2].clone(),
        });
        let p = plan_route(&s, &pid, &r).unwrap();
        assert_eq!(p.routed.model.unwrap().name, "eyes");
        assert!(
            p.routed.vision.is_none(),
            "the pinned model reads images itself"
        );
        store_chat_pin(
            &s,
            &chat.id,
            Some(&Pin::Role {
                role: AgentRole::Editor,
            }),
        )
        .unwrap();
        let p = plan_route(&s, &pid, &req("Redesign the hero", 0)).unwrap();
        assert_eq!(
            (p.routed.route.role, p.routed.route.auto),
            (AgentRole::Editor, false)
        );
        let mut esc = req("Redesign the hero", 0);
        esc.escalated = true;
        assert_eq!(
            plan_route(&s, &pid, &esc).unwrap().routed.route.role,
            AgentRole::Lead
        );
    }

    #[test]
    fn warnings() {
        let (s, _, ids) = setup();
        let mut m = s.model(&ids[0]).unwrap();
        assert_eq!(role_warnings(AgentRole::Editor, &m).len(), 1);
        m.tools_detected = Some(true);
        m.context_window = Some(32_000);
        assert!(role_warnings(AgentRole::Editor, &m).is_empty());
        assert!(role_warnings(AgentRole::Lead, &m)[0].contains("32k context"));
        m.vision_detected = Some(false);
        assert!(role_warnings(AgentRole::Vision, &m)[0].contains("no image input"));
        assert!(role_warnings(AgentRole::Utility, &m).is_empty());
    }
}
