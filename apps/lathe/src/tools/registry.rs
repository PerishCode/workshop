use super::{bash, edit, fs, search, workshop};
use crate::engine::Cancel;
use crate::session::compact;
use crate::types::{Config, ToolResult, ToolSpec};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

pub struct Registry {
    read_root: PathBuf,
    write_root: Option<PathBuf>,
    scratch_dir: PathBuf,
    readonly: bool,
    tool_timeout: Duration,
    spill_bytes: usize,
    spill_lines: usize,
    control: workshop::ControlClient,
}

impl Registry {
    pub fn from_config(config: &Config) -> Self {
        let readonly = config.is_readonly();
        let read_root = config
            .worktree_root
            .clone()
            .unwrap_or_else(|| config.cwd.clone());
        let write_root = if readonly {
            None
        } else {
            config
                .worktree_root
                .clone()
                .or_else(|| Some(config.cwd.clone()))
        };
        Self {
            read_root,
            write_root,
            scratch_dir: config.scratch_dir(),
            readonly,
            tool_timeout: config.tool_timeout,
            spill_bytes: config.spill_bytes,
            spill_lines: config.spill_lines,
            control: workshop::ControlClient::from_config(config),
        }
    }

    pub fn readonly(&self) -> bool {
        self.readonly
    }

    pub fn specs(&self) -> Vec<ToolSpec> {
        let mut list = vec![
            fs::spec(),
            search::search_spec(),
            search::list_spec(),
            bash::spec(),
        ];
        if !self.readonly {
            list.push(edit::edit_spec());
            list.push(edit::write_spec());
        }
        list.extend(workshop::specs());
        list.sort_by(|a, b| a.name.cmp(&b.name));
        list
    }

    pub async fn execute(
        &self,
        call_id: &str,
        name: &str,
        args: &Value,
        cancel: &Cancel,
    ) -> ToolResult {
        let (raw, is_error) = self.dispatch(name, args, cancel).await;
        let content = match compact::spill_output(
            &self.scratch_dir,
            call_id,
            &raw,
            self.spill_bytes,
            self.spill_lines,
        ) {
            Ok(spilled) => spilled.content,
            Err(_) => raw,
        };
        ToolResult {
            call_id: call_id.to_string(),
            name: name.to_string(),
            content,
            is_error,
        }
    }

    async fn dispatch(&self, name: &str, args: &Value, cancel: &Cancel) -> (String, bool) {
        if workshop::is_workshop_tool(name) {
            return self.control.execute(name, args).await;
        }
        match name {
            "read_files" => fs::execute(&self.read_root, args).await,
            "search_code" => search::execute_search(&self.read_root, args),
            "list_files" => search::execute_list(&self.read_root, args),
            "bash" => bash::execute(&self.read_root, self.tool_timeout, cancel, args).await,
            "edit_file" => self.edit(args).await,
            "write_file" => self.write(args).await,
            other => (format!("unknown tool: {other}"), true),
        }
    }

    async fn edit(&self, args: &Value) -> (String, bool) {
        if self.readonly {
            return ("edit_file is disabled in read-only mode".into(), true);
        }
        let Some(root) = &self.write_root else {
            return ("edit_file requires an assigned worktree".into(), true);
        };
        edit::execute_edit(root, args).await
    }

    async fn write(&self, args: &Value) -> (String, bool) {
        if self.readonly {
            return ("write_file is disabled in read-only mode".into(), true);
        }
        let Some(root) = &self.write_root else {
            return ("write_file requires an assigned worktree".into(), true);
        };
        edit::execute_write(root, args).await
    }
}
