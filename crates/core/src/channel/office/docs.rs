#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DriveDocRef {
    pub doc_token: String,
    pub doc_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum OfficeAction {
    DocGet {
        document_id: String,
    },
    DocRawContent {
        document_id: String,
    },
    DocListBlocks {
        document_id: String,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    DocCreate {
        title: String,
        #[serde(default)]
        folder_token: Option<String>,
    },
    DocAppendBlocks {
        document_id: String,
        block_id: String,
        children: serde_json::Value,
        #[serde(default)]
        index: Option<i32>,
    },
    DocUpdateBlock {
        document_id: String,
        block_id: String,
        payload: serde_json::Value,
    },
    WikiListSpaces {
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    WikiGetNode {
        token: String,
        #[serde(default)]
        obj_type: Option<String>,
    },
    WikiListNodes {
        space_id: String,
        #[serde(default)]
        parent_node_token: Option<String>,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    WikiCreateNode {
        space_id: String,
        obj_type: String,
        node_type: String,
        #[serde(default)]
        parent_node_token: Option<String>,
        #[serde(default)]
        title: Option<String>,
    },
    DriveListFiles {
        #[serde(default)]
        folder_token: Option<String>,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    DriveFileMeta {
        request_docs: Vec<DriveDocRef>,
    },
    DriveCreateFolder {
        name: String,
        folder_token: String,
    },
    DriveDownload {
        file_token: String,
    },
    DriveUpload {
        file_name: String,
        parent_type: String,
        parent_node: String,
        data_base64: String,
    },
    DriveListPermissions {
        token: String,
        doc_type: String,
    },
    DriveAddPermission {
        token: String,
        doc_type: String,
        member_type: String,
        member_id: String,
        perm: String,
    },
    ContactSearch {
        query: String,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    ContactGet {
        user_id: String,
        #[serde(default)]
        user_id_type: Option<String>,
    },
    SheetsInfo {
        spreadsheet_token: String,
    },
    SheetsRead {
        spreadsheet_token: String,
        range: String,
    },
    SheetsWrite {
        spreadsheet_token: String,
        range: String,
        values: serde_json::Value,
    },
    BitableTables {
        app_token: String,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    BitableRecords {
        app_token: String,
        table_id: String,
        #[serde(default)]
        filter: Option<String>,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    BitableCreate {
        app_token: String,
        table_id: String,
        fields: serde_json::Value,
    },
    BitableUpdate {
        app_token: String,
        table_id: String,
        record_id: String,
        fields: serde_json::Value,
    },
    CalendarAgenda {
        #[serde(default)]
        calendar_id: Option<String>,
        start_time: String,
        end_time: String,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    CalendarFreebusy {
        time_min: String,
        time_max: String,
        #[serde(default)]
        user_id: Option<String>,
        #[serde(default)]
        room_id: Option<String>,
    },
    TaskList {
        #[serde(default)]
        completed: Option<bool>,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    TaskGet {
        task_guid: String,
    },
    TaskCreate {
        summary: String,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        due_timestamp: Option<String>,
    },
    ApprovalGet {
        approval_code: String,
    },
    ApprovalList {
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
}

impl OfficeAction {
    pub fn is_write(&self) -> bool {
        matches!(
            self,
            Self::DocCreate { .. }
                | Self::DocAppendBlocks { .. }
                | Self::DocUpdateBlock { .. }
                | Self::WikiCreateNode { .. }
                | Self::DriveCreateFolder { .. }
                | Self::DriveUpload { .. }
                | Self::DriveAddPermission { .. }
                | Self::SheetsWrite { .. }
                | Self::BitableCreate { .. }
                | Self::BitableUpdate { .. }
                | Self::TaskCreate { .. }
        )
    }

    pub fn is_permission_write(&self) -> bool {
        matches!(self, Self::DriveAddPermission { .. })
    }

    pub fn scope(&self) -> &'static str {
        match self {
            Self::DocGet { .. } | Self::DocRawContent { .. } | Self::DocListBlocks { .. } => {
                "docx:document:readonly"
            }
            Self::DocCreate { .. } | Self::DocAppendBlocks { .. } | Self::DocUpdateBlock { .. } => {
                "docx:document"
            }
            Self::WikiListSpaces { .. } | Self::WikiGetNode { .. } | Self::WikiListNodes { .. } => {
                "wiki:wiki:readonly"
            }
            Self::WikiCreateNode { .. } => "wiki:wiki",
            Self::DriveListFiles { .. }
            | Self::DriveFileMeta { .. }
            | Self::DriveDownload { .. }
            | Self::DriveListPermissions { .. } => "drive:drive:readonly",
            Self::DriveCreateFolder { .. }
            | Self::DriveUpload { .. }
            | Self::DriveAddPermission { .. } => "drive:drive",
            Self::ContactSearch { .. } | Self::ContactGet { .. } => "contact:user.base:readonly",
            Self::SheetsInfo { .. } | Self::SheetsRead { .. } => "sheets:spreadsheet:readonly",
            Self::SheetsWrite { .. } => "sheets:spreadsheet",
            Self::BitableTables { .. } | Self::BitableRecords { .. } => "bitable:app:readonly",
            Self::BitableCreate { .. } | Self::BitableUpdate { .. } => "bitable:app",
            Self::CalendarAgenda { .. } | Self::CalendarFreebusy { .. } => {
                "calendar:calendar:readonly"
            }
            Self::TaskList { .. } | Self::TaskGet { .. } => "task:task:read",
            Self::TaskCreate { .. } => "task:task:write",
            Self::ApprovalGet { .. } | Self::ApprovalList { .. } => "approval:approval:readonly",
        }
    }

    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::DocGet { .. } => "doc_get",
            Self::DocRawContent { .. } => "doc_raw_content",
            Self::DocListBlocks { .. } => "doc_list_blocks",
            Self::DocCreate { .. } => "doc_create",
            Self::DocAppendBlocks { .. } => "doc_append_blocks",
            Self::DocUpdateBlock { .. } => "doc_update_block",
            Self::WikiListSpaces { .. } => "wiki_list_spaces",
            Self::WikiGetNode { .. } => "wiki_get_node",
            Self::WikiListNodes { .. } => "wiki_list_nodes",
            Self::WikiCreateNode { .. } => "wiki_create_node",
            Self::DriveListFiles { .. } => "drive_list_files",
            Self::DriveFileMeta { .. } => "drive_file_meta",
            Self::DriveCreateFolder { .. } => "drive_create_folder",
            Self::DriveDownload { .. } => "drive_download",
            Self::DriveUpload { .. } => "drive_upload",
            Self::DriveListPermissions { .. } => "drive_list_permissions",
            Self::DriveAddPermission { .. } => "drive_add_permission",
            Self::ContactSearch { .. } => "contact_search",
            Self::ContactGet { .. } => "contact_get",
            Self::SheetsInfo { .. } => "sheets_info",
            Self::SheetsRead { .. } => "sheets_read",
            Self::SheetsWrite { .. } => "sheets_write",
            Self::BitableTables { .. } => "bitable_tables",
            Self::BitableRecords { .. } => "bitable_records",
            Self::BitableCreate { .. } => "bitable_create",
            Self::BitableUpdate { .. } => "bitable_update",
            Self::CalendarAgenda { .. } => "calendar_agenda",
            Self::CalendarFreebusy { .. } => "calendar_freebusy",
            Self::TaskList { .. } => "task_list",
            Self::TaskGet { .. } => "task_get",
            Self::TaskCreate { .. } => "task_create",
            Self::ApprovalGet { .. } => "approval_get",
            Self::ApprovalList { .. } => "approval_list",
        }
    }
}
