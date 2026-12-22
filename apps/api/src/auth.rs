use crate::*;
use axum::{
    extract::{FromRequestParts, Request, State},
    http::{HeaderMap, Method, header::*, request::Parts},
    middleware::Next,
};
use sha2::{Digest, Sha256};
pub fn random() -> String {
    hex::encode(rand::random::<[u8; 32]>())
}
pub fn hash(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}
fn secretary_group_forbidden() -> Failure {
    Failure(
        StatusCode::FORBIDDEN,
        "secretary leader cannot retire the secretary group".into(),
    )
}
fn active_secretary(agent: Option<&Agent>, group: Option<&Group>) -> bool {
    agent.is_some_and(|a| a.is_leader() && !a.is_retired())
        && group.is_some_and(|g| !g.is_retired())
}
fn allowed(value: &str, app: &App) -> bool {
    let value = value.to_ascii_lowercase();
    let (host, port) = match value.split_once(':') {
        Some((host, p))
            if !p.is_empty()
                && p.bytes().all(|b| b.is_ascii_digit())
                && p.parse::<u16>().is_ok_and(|n| n != 0) =>
        {
            (host, Some(p))
        }
        Some(_) => return false,
        None => (value.as_str(), None),
    };
    match host {
        "workshop.perish" => matches!(port, None | Some("443")),
        "workshop.localhost" => true,
        "127.0.0.42" | "127.0.0.1" => port.is_some(),
        _ => {
            host == app.config.host || (port.is_some() && host == app.config.bind.ip().to_string())
        }
    }
}
fn header_origin(h: &HeaderMap) -> Option<&str> {
    let mut origins = h.get_all(ORIGIN).iter();
    let first = origins.next()?;
    if origins.next().is_some() {
        return None;
    }
    first.to_str().ok()
}
fn navigation(h: &HeaderMap, method: &Method, path: &str) -> bool {
    *method == Method::GET
        && !path.starts_with("/api/")
        && h.get("sec-fetch-mode")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("navigate"))
}
fn valid_fetch_site(h: &HeaderMap, method: &Method, path: &str) -> bool {
    let mut sites = h.get_all("sec-fetch-site").iter();
    let Some(first) = sites.next() else {
        return true;
    };
    if sites.next().is_some() {
        return false;
    }
    let Ok(value) = first.to_str() else {
        return false;
    };
    match value.to_ascii_lowercase().as_str() {
        "same-origin" | "none" => true,
        "cross-site" => {
            (path.starts_with("/api/v1/browser/")
                && header_origin(h).is_some_and(is_extension_origin))
                || navigation(h, method, path)
        }
        _ => false,
    }
}
fn is_extension_origin(origin: &str) -> bool {
    let Some(id) = origin.strip_prefix("chrome-extension://") else {
        return false;
    };
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}
fn valid_origin(h: &HeaderMap, app: &App, path: &str) -> bool {
    let mut origins = h.get_all(ORIGIN).iter();
    let Some(first) = origins.next() else {
        return true;
    };
    if origins.next().is_some() {
        return false;
    }
    let Ok(value) = first.to_str() else {
        return false;
    };
    if path.starts_with("/api/v1/browser/") && is_extension_origin(value) {
        return true;
    }
    value
        .strip_prefix("https://")
        .is_some_and(|origin| allowed(origin, app))
}
pub async fn guard(State(app): State<App>, req: Request, next: Next) -> Api<Response> {
    let h = req.headers();
    let bad = StatusCode::FORBIDDEN;
    let host = h
        .get(HOST)
        .and_then(|v| v.to_str().ok())
        .or_else(|| req.uri().authority().map(|v| v.as_str()))
        .ok_or(bad)?;
    if !allowed(host, &app)
        || h.get_all(HOST).iter().count() > 1
        || req
            .uri()
            .authority()
            .is_some_and(|a| !allowed(a.as_str(), &app))
        || !valid_fetch_site(h, req.method(), req.uri().path())
        || !valid_origin(h, &app, req.uri().path())
    {
        return Err(bad.into());
    }
    let private = req.uri().path().starts_with("/api/");
    let mut response = next.run(req).await;
    if private {
        response
            .headers_mut()
            .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    Ok(response)
}
#[derive(Clone)]
pub enum Mode {
    Operator,
    Lease(LeaseId),
}
#[allow(dead_code)]
pub fn channel_delivery_gate(mode: &Mode, db: &Store) -> Api<()> {
    if matches!(mode, Mode::Operator) || mode.secretary_leader(db)?.is_some() {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN.into())
    }
}
impl Mode {
    pub fn operator(&self) -> Api<()> {
        if matches!(self, Self::Lease(_)) {
            return Err(StatusCode::FORBIDDEN.into());
        }
        Ok(())
    }
    pub fn lease(&self, db: &Store) -> Api<Option<Lease>> {
        let Self::Lease(id) = self else {
            return Ok(None);
        };
        Ok(Some(
            db.get_lease(*id)?
                .filter(|l| l.check(l.generation).is_ok())
                .ok_or(StatusCode::UNAUTHORIZED)?,
        ))
    }
    pub fn scope(&self, db: &Store, id: GroupId) -> Api<Option<Lease>> {
        let lease = self.lease(db)?;
        if lease.as_ref().is_some_and(|v| v.group_id != id) {
            return Err(StatusCode::FORBIDDEN.into());
        }
        db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
        Ok(lease)
    }
    pub fn operator_or_leader(&self, db: &Store, id: GroupId) -> Api<Option<Agent>> {
        let Some(lease) = self.scope(db, id)? else {
            return Ok(None);
        };
        let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
        if !agent.is_leader() {
            return Err(StatusCode::FORBIDDEN.into());
        }
        Ok(Some(agent))
    }
    pub fn secretary_leader(&self, db: &Store) -> Api<Option<(Agent, Group)>> {
        let Some(lease) = self.lease(db)? else {
            return Ok(None);
        };
        let config = db.get_secretary_config()?;
        let group_id = config.group_id.ok_or(StatusCode::FORBIDDEN)?;
        if lease.group_id != group_id {
            return Err(StatusCode::FORBIDDEN.into());
        }
        let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
        let group = db.get_group(group_id)?.ok_or(StatusCode::NOT_FOUND)?;
        if !agent.is_leader() || agent.is_retired() || group.is_retired() {
            return Err(StatusCode::FORBIDDEN.into());
        }
        Ok(Some((agent, group)))
    }
    pub fn secretary_executive(&self, db: &Store) -> Api<Option<(Lease, Agent)>> {
        let Some(lease) = self.lease(db)? else {
            return Ok(None);
        };
        let group_id = db
            .get_secretary_config()?
            .group_id
            .ok_or(StatusCode::FORBIDDEN)?;
        if lease.group_id != group_id {
            return Err(StatusCode::FORBIDDEN.into());
        }
        let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
        if agent.is_retired()
            || (!agent.is_leader() && !agent.tags.iter().any(|t| t == "secretary:deputy"))
        {
            return Err(StatusCode::FORBIDDEN.into());
        }
        Ok(Some((lease, agent)))
    }
    pub fn secretary_envoy(&self, db: &Store) -> Api<Option<(Lease, Agent)>> {
        let Some(lease) = self.lease(db)? else {
            return Ok(None);
        };
        let group_id = db
            .get_secretary_config()?
            .group_id
            .ok_or(StatusCode::FORBIDDEN)?;
        if lease.group_id != group_id {
            return Err(StatusCode::FORBIDDEN.into());
        }
        let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
        if agent.is_retired()
            || (!agent.is_leader() && !agent.tags.iter().any(|tag| tag == "secretary:envoy"))
        {
            return Err(StatusCode::FORBIDDEN.into());
        }
        Ok(Some((lease, agent)))
    }
    pub fn secretary_member(&self, db: &Store) -> Api<Option<(Agent, Group)>> {
        let Some(lease) = self.lease(db)? else {
            return Ok(None);
        };
        let config = db.get_secretary_config()?;
        if config.group_id != Some(lease.group_id) {
            return Err(StatusCode::FORBIDDEN.into());
        }
        let agent = db
            .get_agent(lease.agent_id)?
            .filter(|a| !a.is_retired())
            .ok_or(StatusCode::FORBIDDEN)?;
        let group = db
            .get_group(lease.group_id)?
            .filter(|g| !g.is_retired())
            .ok_or(StatusCode::FORBIDDEN)?;
        Ok(Some((agent, group)))
    }
    pub fn is_secretary_reader_for_l1(&self, db: &Store, target: &Group) -> Api<bool> {
        if target.is_child() || target.is_retired() {
            return Ok(false);
        }
        if self.lease(db)?.is_none() {
            return Ok(false);
        }
        Ok(self.secretary_member(db).is_ok())
    }
    pub fn read_scope(&self, db: &Store, id: GroupId) -> Api<Option<Lease>> {
        let Some(lease) = self.lease(db)? else {
            db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
            return Ok(None);
        };
        let target = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
        if lease.group_id == id || self.is_secretary_reader_for_l1(db, &target)? {
            return Ok(Some(lease));
        }
        self.scope_or_parent_leader(db, id)
    }
    pub fn is_secretary_for_l1(&self, db: &Store, target: &Group) -> Api<bool> {
        if target.is_child() {
            return Ok(false);
        }
        let Some(lease) = self.lease(db)? else {
            return Ok(false);
        };
        let Some(group_id) = db.get_secretary_config()?.group_id else {
            return Ok(false);
        };
        if lease.group_id != group_id {
            return Ok(false);
        }
        let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
        let group = db.get_group(group_id)?.ok_or(StatusCode::NOT_FOUND)?;
        Ok(agent.is_leader() && !agent.is_retired() && !group.is_retired())
    }
    pub fn l1_leader(&self, db: &Store) -> Api<Option<(Agent, Group)>> {
        let Some(lease) = self.lease(db)? else {
            return Ok(None);
        };
        let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
        let group = db.get_group(lease.group_id)?.ok_or(StatusCode::NOT_FOUND)?;
        if !agent.is_leader() {
            return Err(StatusCode::FORBIDDEN.into());
        }
        if group.is_child() {
            return Err(Failure(
                StatusCode::FORBIDDEN,
                "L2 leaders cannot create sub-groups, max depth is 2".into(),
            ));
        }
        if group.is_retired() {
            return Err(StatusCode::CONFLICT.into());
        }
        Ok(Some((agent, group)))
    }
    pub fn scope_or_parent_leader(&self, db: &Store, id: GroupId) -> Api<Option<Lease>> {
        let Some(lease) = self.lease(db)? else {
            db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
            return Ok(None);
        };
        let target = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
        if lease.group_id == id {
            return Ok(Some(lease));
        }
        if self.is_secretary_for_l1(db, &target)? {
            return Ok(Some(lease));
        }
        let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
        let parent = target.parent_group_id.filter(|p| *p == lease.group_id);
        if parent.is_some()
            && agent.is_leader()
            && db
                .get_group(lease.group_id)?
                .is_some_and(|group| !group.is_retired())
        {
            return Ok(Some(lease));
        }
        Err(StatusCode::FORBIDDEN.into())
    }
    pub fn operator_or_parent_leader(&self, db: &Store, id: GroupId) -> Api<Option<Agent>> {
        let Some(lease) = self.lease(db)? else {
            db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
            return Ok(None);
        };
        let target = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
        if target.parent_group_id != Some(lease.group_id) {
            return Err(StatusCode::FORBIDDEN.into());
        }
        let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
        if !agent.is_leader()
            || !db
                .get_group(lease.group_id)?
                .is_some_and(|group| !group.is_retired())
        {
            return Err(StatusCode::FORBIDDEN.into());
        }
        Ok(Some(agent))
    }
    pub fn operator_or_parent_or_secretary_l1_non_self(
        &self,
        db: &Store,
        id: GroupId,
    ) -> Api<Option<Agent>> {
        let target = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
        if let Some(lease) = self.lease(db)? {
            let secretary_id = db.get_secretary_config()?.group_id;
            let agent = db.get_agent(lease.agent_id)?;
            let group = db.get_group(lease.group_id)?;
            let secretary = secretary_id == Some(lease.group_id)
                && active_secretary(agent.as_ref(), group.as_ref());
            if secretary && secretary_id == Some(id) {
                return Err(secretary_group_forbidden());
            }
            if secretary && !target.is_child() {
                return Ok(agent);
            }
        }
        self.operator_or_parent_leader(db, id)
    }
    pub fn operator_or_leader_or_secretary_l1(
        &self,
        db: &Store,
        id: GroupId,
    ) -> Api<Option<Agent>> {
        let Some(lease) = self.lease(db)? else {
            db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
            return Ok(None);
        };
        let target = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
        let agent = db
            .get_agent(lease.agent_id)?
            .filter(|a| !a.is_retired() && a.is_leader())
            .ok_or(StatusCode::FORBIDDEN)?;
        if lease.group_id == id || self.is_secretary_for_l1(db, &target)? {
            return Ok(Some(agent));
        }
        Err(StatusCode::FORBIDDEN.into())
    }
    pub fn operator_or_leader_or_parent_or_secretary_l1(
        &self,
        db: &Store,
        id: GroupId,
    ) -> Api<Option<Lease>> {
        let target = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
        if let Some(lease) = self.lease(db)? {
            if lease.group_id != id && self.is_secretary_for_l1(db, &target)? {
                return Ok(Some(lease));
            }
            if let Ok(Some((executive, _))) = self.secretary_executive(db)
                && (target.id == executive.group_id || !target.is_child())
            {
                return Ok(Some(executive));
            }
        }
        self.operator_or_leader_or_parent(db, id)
    }
    pub fn operator_or_leader_or_parent(&self, db: &Store, id: GroupId) -> Api<Option<Lease>> {
        let Some(lease) = self.lease(db)? else {
            db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
            return Ok(None);
        };
        let target = db.get_group(id)?.ok_or(StatusCode::NOT_FOUND)?;
        let agent = db.get_agent(lease.agent_id)?.ok_or(StatusCode::FORBIDDEN)?;
        if !agent.is_leader() {
            return Err(StatusCode::FORBIDDEN.into());
        }
        if lease.group_id == id {
            return Ok(Some(lease));
        }
        if target.parent_group_id == Some(lease.group_id)
            && db
                .get_group(lease.group_id)?
                .is_some_and(|group| !group.is_retired())
        {
            return Ok(Some(lease));
        }
        Err(StatusCode::FORBIDDEN.into())
    }
}
fn query_token(query: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, val) = pair.split_once('=')?;
        (key == "token" && !val.is_empty()).then(|| val.to_string())
    })
}
fn header_token(parts: &Parts) -> Api<Option<String>> {
    let Some(header) = parts.headers.get(AUTHORIZATION) else {
        return Ok(None);
    };
    let token = header
        .to_str()
        .ok()
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(Some(token.to_string()))
}
impl FromRequestParts<App> for Mode {
    type Rejection = Failure;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Api<Self> {
        let bad = StatusCode::UNAUTHORIZED;
        let raw = match header_token(parts)? {
            Some(token) => Some(token),
            None => parts.uri.query().and_then(query_token),
        };
        let Some(token) = raw else {
            return Ok(Self::Operator);
        };
        let digest = hash(&token);
        let id = token
            .split_once('.')
            .and_then(|(id, _)| id.parse().ok())
            .ok_or(bad)?;
        app.db
            .lock()
            .await
            .verify_lease_token(id, &digest)
            .map_err(|_| bad)?;
        Ok(Self::Lease(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fetch_site_rules() {
        let mut h = HeaderMap::new();
        h.insert("sec-fetch-site", HeaderValue::from_static("cross-site"));
        h.insert("sec-fetch-mode", HeaderValue::from_static("navigate"));
        assert!(valid_fetch_site(&h, &Method::GET, "/"));
        assert!(!valid_fetch_site(&h, &Method::POST, "/"));
        assert!(!valid_fetch_site(&h, &Method::GET, "/api/v1/groups"));
        let mut nonav = HeaderMap::new();
        nonav.insert("sec-fetch-site", HeaderValue::from_static("cross-site"));
        assert!(!valid_fetch_site(&nonav, &Method::GET, "/"));
    }
}
