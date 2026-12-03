//! Which model each role uses: app-wide defaults and per-project overrides.

use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::{AgentRole, Result, Store};

/// Scope of the app-wide defaults; project overrides use the project id.
pub const APP_SCOPE: &str = "app";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RoleAssignment {
    pub role: AgentRole,
    pub model_id: String,
}

impl Store {
    /// Assignments in `scope` ("app" or a project id).
    pub fn role_assignments(&self, scope: &str) -> Result<Vec<RoleAssignment>> {
        let mut stmt = self
            .conn()
            .prepare("SELECT role, model_id FROM role_assignments WHERE scope = ?1")?;
        let rows = stmt.query_map([scope], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (role, model_id) = row?;
            if let Some(role) = AgentRole::parse(&role) {
                out.push(RoleAssignment { role, model_id });
            }
        }
        out.sort_by_key(|a| AgentRole::ALL.iter().position(|r| *r == a.role));
        Ok(out)
    }

    pub fn role_model(&self, scope: &str, role: AgentRole) -> Result<Option<String>> {
        Ok(self
            .role_assignments(scope)?
            .into_iter()
            .find(|a| a.role == role)
            .map(|a| a.model_id))
    }

    /// Set or clear (None) the model for a role in a scope.
    pub fn set_role_model(
        &self,
        scope: &str,
        role: AgentRole,
        model_id: Option<&str>,
    ) -> Result<()> {
        match model_id {
            Some(m) => self.conn().execute(
                "INSERT INTO role_assignments (scope, role, model_id) VALUES (?1, ?2, ?3)
                 ON CONFLICT (scope, role) DO UPDATE SET model_id = excluded.model_id",
                params![scope, role.as_str(), m],
            )?,
            None => self.conn().execute(
                "DELETE FROM role_assignments WHERE scope = ?1 AND role = ?2",
                params![scope, role.as_str()],
            )?,
        };
        Ok(())
    }

    pub fn clear_roles(&self, scope: &str) -> Result<()> {
        self.conn()
            .execute("DELETE FROM role_assignments WHERE scope = ?1", [scope])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assignments_per_scope() {
        let s = Store::open_in_memory().unwrap();
        s.set_role_model(APP_SCOPE, AgentRole::Editor, Some("m2"))
            .unwrap();
        s.set_role_model(APP_SCOPE, AgentRole::Lead, Some("m1"))
            .unwrap();
        s.set_role_model("p1", AgentRole::Lead, Some("m3")).unwrap();
        let app = s.role_assignments(APP_SCOPE).unwrap();
        assert_eq!(
            app.iter().map(|a| a.role).collect::<Vec<_>>(),
            vec![AgentRole::Lead, AgentRole::Editor]
        );
        assert_eq!(
            s.role_model("p1", AgentRole::Lead).unwrap().as_deref(),
            Some("m3")
        );
        s.set_role_model(APP_SCOPE, AgentRole::Editor, Some("m4"))
            .unwrap();
        s.set_role_model(APP_SCOPE, AgentRole::Lead, None).unwrap();
        assert_eq!(
            s.role_assignments(APP_SCOPE).unwrap(),
            vec![RoleAssignment {
                role: AgentRole::Editor,
                model_id: "m4".into()
            }]
        );
        s.clear_roles("p1").unwrap();
        assert!(s.role_assignments("p1").unwrap().is_empty());
    }
}
