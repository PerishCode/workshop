use super::{Actor, dispatch_office};
use crate::commands::channel::Target;
use crate::commands::{Client, Result};
use clap::Subcommand;
use serde_json::{Value, json};

#[derive(Subcommand)]
pub enum Contact {
    Search {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        query: String,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
    Get {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        user_id: String,
        #[arg(long)]
        user_id_type: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum Sheets {
    Info {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        spreadsheet_token: String,
    },
    Read {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        spreadsheet_token: String,
        #[arg(long)]
        range: String,
    },
    Write {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        spreadsheet_token: String,
        #[arg(long)]
        range: String,
        #[arg(long)]
        values_json: String,
    },
}

#[derive(Subcommand)]
pub enum Bitable {
    Tables {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        app_token: String,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
    Records {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        app_token: String,
        #[arg(long)]
        table_id: String,
        #[arg(long)]
        filter: Option<String>,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
    Create {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        app_token: String,
        #[arg(long)]
        table_id: String,
        #[arg(long)]
        fields_json: String,
    },
    Update {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        app_token: String,
        #[arg(long)]
        table_id: String,
        #[arg(long)]
        record_id: String,
        #[arg(long)]
        fields_json: String,
    },
}

#[derive(Subcommand)]
pub enum Calendar {
    Agenda {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        calendar_id: Option<String>,
        #[arg(long)]
        start_time: String,
        #[arg(long)]
        end_time: String,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
    Freebusy {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        time_min: String,
        #[arg(long)]
        time_max: String,
        #[arg(long)]
        user_id: Option<String>,
        #[arg(long)]
        room_id: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum Task {
    List {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        completed: Option<bool>,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
    Get {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        task_guid: String,
    },
    Create {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long, allow_hyphen_values = true)]
        summary: String,
        #[arg(long)]
        description: Option<String>,
        #[arg(long)]
        due_timestamp: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum Approval {
    Get {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        approval_code: String,
    },
    List {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
}

pub async fn exec_contact(c: &Client, cmd: &Contact) -> Result {
    match cmd {
        Contact::Search {
            target,
            actor,
            query,
            page_size,
            page_token,
        } => {
            let body = json!({"action": "contact_search", "query": query, "page_size": page_size, "page_token": page_token});
            dispatch_office(c, target, *actor, body, None).await
        }
        Contact::Get {
            target,
            actor,
            user_id,
            user_id_type,
        } => {
            let body =
                json!({"action": "contact_get", "user_id": user_id, "user_id_type": user_id_type});
            dispatch_office(c, target, *actor, body, None).await
        }
    }
}

pub async fn exec_sheets(c: &Client, cmd: &Sheets) -> Result {
    match cmd {
        Sheets::Info {
            target,
            actor,
            spreadsheet_token,
        } => {
            let body = json!({"action": "sheets_info", "spreadsheet_token": spreadsheet_token});
            dispatch_office(c, target, *actor, body, None).await
        }
        Sheets::Read {
            target,
            actor,
            spreadsheet_token,
            range,
        } => {
            let body = json!({"action": "sheets_read", "spreadsheet_token": spreadsheet_token, "range": range});
            dispatch_office(c, target, *actor, body, None).await
        }
        Sheets::Write {
            target,
            actor,
            spreadsheet_token,
            range,
            values_json,
        } => {
            let values: Value = serde_json::from_str(values_json)?;
            let body = json!({"action": "sheets_write", "spreadsheet_token": spreadsheet_token, "range": range, "values": values});
            dispatch_office(c, target, *actor, body, None).await
        }
    }
}

pub async fn exec_bitable(c: &Client, cmd: &Bitable) -> Result {
    match cmd {
        Bitable::Tables {
            target,
            actor,
            app_token,
            page_size,
            page_token,
        } => {
            let body = json!({"action": "bitable_tables", "app_token": app_token, "page_size": page_size, "page_token": page_token});
            dispatch_office(c, target, *actor, body, None).await
        }
        Bitable::Records {
            target,
            actor,
            app_token,
            table_id,
            filter,
            page_size,
            page_token,
        } => {
            let body = json!({"action": "bitable_records", "app_token": app_token, "table_id": table_id, "filter": filter, "page_size": page_size, "page_token": page_token});
            dispatch_office(c, target, *actor, body, None).await
        }
        Bitable::Create {
            target,
            actor,
            app_token,
            table_id,
            fields_json,
        } => {
            let fields: Value = serde_json::from_str(fields_json)?;
            let body = json!({"action": "bitable_create", "app_token": app_token, "table_id": table_id, "fields": fields});
            dispatch_office(c, target, *actor, body, None).await
        }
        Bitable::Update {
            target,
            actor,
            app_token,
            table_id,
            record_id,
            fields_json,
        } => {
            let fields: Value = serde_json::from_str(fields_json)?;
            let body = json!({"action": "bitable_update", "app_token": app_token, "table_id": table_id, "record_id": record_id, "fields": fields});
            dispatch_office(c, target, *actor, body, None).await
        }
    }
}

pub async fn exec_calendar(c: &Client, cmd: &Calendar) -> Result {
    match cmd {
        Calendar::Agenda {
            target,
            actor,
            calendar_id,
            start_time,
            end_time,
            page_size,
            page_token,
        } => {
            let body = json!({"action": "calendar_agenda", "calendar_id": calendar_id, "start_time": start_time, "end_time": end_time, "page_size": page_size, "page_token": page_token});
            dispatch_office(c, target, *actor, body, None).await
        }
        Calendar::Freebusy {
            target,
            actor,
            time_min,
            time_max,
            user_id,
            room_id,
        } => {
            let body = json!({"action": "calendar_freebusy", "time_min": time_min, "time_max": time_max, "user_id": user_id, "room_id": room_id});
            dispatch_office(c, target, *actor, body, None).await
        }
    }
}

pub async fn exec_task(c: &Client, cmd: &Task) -> Result {
    match cmd {
        Task::List {
            target,
            actor,
            completed,
            page_size,
            page_token,
        } => {
            let body = json!({"action": "task_list", "completed": completed, "page_size": page_size, "page_token": page_token});
            dispatch_office(c, target, *actor, body, None).await
        }
        Task::Get {
            target,
            actor,
            task_guid,
        } => {
            let body = json!({"action": "task_get", "task_guid": task_guid});
            dispatch_office(c, target, *actor, body, None).await
        }
        Task::Create {
            target,
            actor,
            summary,
            description,
            due_timestamp,
        } => {
            let body = json!({"action": "task_create", "summary": summary, "description": description, "due_timestamp": due_timestamp});
            dispatch_office(c, target, *actor, body, None).await
        }
    }
}

pub async fn exec_approval(c: &Client, cmd: &Approval) -> Result {
    match cmd {
        Approval::Get {
            target,
            actor,
            approval_code,
        } => {
            let body = json!({"action": "approval_get", "approval_code": approval_code});
            dispatch_office(c, target, *actor, body, None).await
        }
        Approval::List {
            target,
            actor,
            page_size,
            page_token,
        } => {
            let body = json!({"action": "approval_list", "page_size": page_size, "page_token": page_token});
            dispatch_office(c, target, *actor, body, None).await
        }
    }
}
