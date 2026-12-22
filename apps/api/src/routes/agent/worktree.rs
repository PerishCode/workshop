use super::super::workspace;
use super::*;

pub(in crate::routes) struct Request {
    pub worktree: bool,
    pub branch: Option<String>,
    pub item: Option<String>,
    pub target: Option<String>,
}

impl Request {
    pub(in crate::routes) fn requested(&self) -> bool {
        self.worktree
            || workspace::clean_opt(self.branch.clone()).is_some()
            || workspace::clean_opt(self.item.clone()).is_some()
            || workspace::clean_opt(self.target.clone()).is_some()
    }
}

pub(in crate::routes) async fn open_for_agent(
    agent: &mut Agent,
    repos: &[ProjectRepo],
    item_key: Option<&str>,
    item_id: Option<ItemId>,
    req: Request,
) -> Api<Option<Checkout>> {
    if !req.requested() {
        return Ok(None);
    }
    let raw_repo = agent
        .repo_root
        .clone()
        .or_else(|| (repos.len() == 1).then(|| repos[0].repo_root.clone()))
        .ok_or_else(|| {
            Failure(
                StatusCode::BAD_REQUEST,
                "repo_root is required for worktree checkout".into(),
            )
        })?;
    let repo_root = raw_repo
        .canonicalize()
        .map_err(|e| Failure(StatusCode::BAD_REQUEST, e.to_string()))?;
    let base_branch = workspace::default_branch(repos, None, agent.base_branch.clone(), &repo_root);
    let short_group = &agent.group_id.to_string()[..8];
    let ws_item = workspace::clean_opt(req.item).unwrap_or_else(|| match item_key {
        Some(key) => format!("g{short_group}-{}", key.to_lowercase()),
        None => format!("g{short_group}"),
    });
    let suffix = workspace::clean_opt(req.target).unwrap_or_else(|| {
        format!(
            "{}-{}",
            workspace::slug(&agent.name, "agent"),
            &agent.id.to_string()[..6]
        )
    });
    let branch =
        workspace::clean_opt(req.branch).unwrap_or_else(|| format!("workshop/{ws_item}/{suffix}"));
    let opened =
        workspace::open_flat(agent.group_id, repo_root.clone(), None, ws_item, branch).await?;
    agent.repo_root = Some(repo_root.clone());
    agent.base_branch = Some(base_branch.clone());
    agent.worktree_path = Some(opened.ticket.root.clone());
    agent.branch = Some(opened.ticket.branch.clone());
    agent.cwd = Some(opened.ticket.root.clone());
    let checkout = workspace::build_checkout(
        CheckoutId::new(),
        agent.group_id,
        item_id,
        repo_root,
        base_branch,
        Some(agent.id),
        opened,
    );
    Ok(Some(checkout))
}

pub(in crate::routes) fn persist(
    app: &App,
    db: &Store,
    id: GroupId,
    checkout: &Checkout,
    item_id: Option<ItemId>,
) -> Api<()> {
    db.create_checkout(checkout)?;
    app.emit(
        db,
        Some(id),
        EventPayload::CheckoutChanged(checkout.clone()),
    )?;
    if let Some(iid) = item_id
        && let Some(mut item) = db.get_item(iid)?
        && item.checkout_id.is_none()
    {
        item.checkout_id = Some(checkout.id);
        if item.repo_root.is_none() {
            item.repo_root = Some(checkout.repo_root.clone());
        }
        if item.base_branch.is_none() {
            item.base_branch = Some(checkout.base_branch.clone());
        }
        item.updated_at = checkout.updated_at;
        db.update_item(&item)?;
        app.emit(db, Some(id), EventPayload::ItemChanged(item))?;
    }
    Ok(())
}
