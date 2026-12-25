use super::*;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
pub(crate) enum BackendMethod {
    #[serde(rename = "app/bootstrap")]
    AppBootstrap,
    #[serde(rename = "update/check")]
    UpdateCheck,
    #[serde(rename = "update/install")]
    UpdateInstall,
    #[serde(rename = "settings/update")]
    SettingsUpdate,
    #[serde(rename = "settings/reset")]
    SettingsReset,
    #[serde(rename = "settings/followUpExceptions")]
    SettingsFollowUpExceptions,
    #[serde(rename = "settings/changeFollowUpException")]
    SettingsChangeFollowUpException,
    #[serde(rename = "settings/params")]
    SettingsParams,
    #[serde(rename = "settings/saveParams")]
    SettingsSaveParams,
    #[serde(rename = "settings/presets")]
    SettingsPresets,
    #[serde(rename = "settings/savePreset")]
    SettingsSavePreset,
    #[serde(rename = "settings/deletePreset")]
    SettingsDeletePreset,
    #[serde(rename = "support/diagnostics")]
    SupportDiagnostics,
    #[serde(rename = "support/copyDiagnostics")]
    SupportCopyDiagnostics,
    #[serde(rename = "support/activityLog")]
    SupportActivityLog,
    #[serde(rename = "auth/signIn")]
    AuthSignIn,
    #[serde(rename = "auth/signUp")]
    AuthSignUp,
    #[serde(rename = "auth/signOut")]
    AuthSignOut,
    #[serde(rename = "auth/usernameAvailable")]
    AuthUsernameAvailable,
    #[serde(rename = "auth/loadMe")]
    AuthLoadMe,
    #[serde(rename = "auth/setUsername")]
    AuthSetUsername,
    #[serde(rename = "auth/listUsers")]
    AuthListUsers,
    #[serde(rename = "auth/setFlags")]
    AuthSetFlags,
    #[serde(rename = "selfTest/status")]
    SelfTestStatus,
    #[serde(rename = "selfTest/run")]
    SelfTestRun,
    #[serde(rename = "selfTest/submit")]
    SelfTestSubmit,
    #[serde(rename = "engine/preview")]
    EnginePreview,
    #[serde(rename = "engine/apply")]
    EngineApply,
    #[serde(rename = "engine/cancel")]
    EngineCancel,
    #[serde(rename = "engine/printQueueLatest")]
    EnginePrintQueueLatest,
    #[serde(rename = "engine/printQueueDiscard")]
    EnginePrintQueueDiscard,
    #[serde(rename = "engine/printQueueResume")]
    EnginePrintQueueResume,
    #[serde(rename = "engine/revise")]
    EngineRevise,
    #[serde(rename = "engine/copyTable")]
    EngineCopyTable,
    #[serde(rename = "engine/signedPageComparison")]
    EngineSignedPageComparison,
    #[serde(rename = "engine/reviewScan")]
    EngineReviewScan,
    #[serde(rename = "engine/reviewPagePreview")]
    EngineReviewPagePreview,
    #[serde(rename = "engine/reviewPreview")]
    EngineReviewPreview,
    #[serde(rename = "engine/undo")]
    EngineUndo,
    #[serde(rename = "history/list")]
    HistoryList,
    #[serde(rename = "paths/select")]
    PathsSelect,
    #[serde(rename = "paths/reveal")]
    PathsReveal,
    #[serde(rename = "recovery/list")]
    RecoveryList,
    #[serde(rename = "rfi/dashboard")]
    RfiDashboard,
    #[serde(rename = "pdf/inspect")]
    PdfInspect,
    #[serde(rename = "rfi/printFind")]
    RfiPrintFind,
    #[serde(rename = "templates/status")]
    TemplatesStatus,
    #[serde(rename = "templates/sync")]
    TemplatesSync,
    #[serde(rename = "templates/editable")]
    TemplatesEditable,
    #[serde(rename = "templates/openDraft")]
    TemplatesOpenDraft,
    #[serde(rename = "templates/create")]
    TemplatesCreate,
    #[serde(rename = "templates/replaceFile")]
    TemplatesReplaceFile,
    #[serde(rename = "templates/saveDraft")]
    TemplatesSaveDraft,
    #[serde(rename = "templates/publish")]
    TemplatesPublish,
    #[serde(rename = "templates/archive")]
    TemplatesArchive,
    #[serde(rename = "templates/blocks")]
    TemplatesBlocks,
    #[serde(rename = "templates/editText")]
    TemplatesEditText,
    #[serde(rename = "templates/cells")]
    TemplatesCells,
    #[serde(rename = "templates/suggestFromCopies")]
    TemplatesSuggestFromCopies,
    #[serde(rename = "templates/versions")]
    TemplatesVersions,
    #[serde(rename = "templates/restoreVersion")]
    TemplatesRestoreVersion,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MethodOwner {
    Rust,
}

impl BackendMethod {
    pub(crate) const ALL: [Self; 61] = [
        Self::AppBootstrap,
        Self::UpdateCheck,
        Self::UpdateInstall,
        Self::AuthUsernameAvailable,
        Self::AuthSignIn,
        Self::AuthSignUp,
        Self::AuthSignOut,
        Self::AuthLoadMe,
        Self::AuthSetUsername,
        Self::AuthListUsers,
        Self::AuthSetFlags,
        Self::SettingsUpdate,
        Self::SettingsReset,
        Self::SettingsFollowUpExceptions,
        Self::SettingsChangeFollowUpException,
        Self::SettingsParams,
        Self::SettingsSaveParams,
        Self::SettingsPresets,
        Self::SettingsSavePreset,
        Self::SettingsDeletePreset,
        Self::SupportDiagnostics,
        Self::SupportCopyDiagnostics,
        Self::SupportActivityLog,
        Self::SelfTestStatus,
        Self::SelfTestRun,
        Self::SelfTestSubmit,
        Self::EnginePreview,
        Self::EngineApply,
        Self::EngineCancel,
        Self::EnginePrintQueueLatest,
        Self::EnginePrintQueueDiscard,
        Self::EnginePrintQueueResume,
        Self::EngineRevise,
        Self::EngineCopyTable,
        Self::EngineSignedPageComparison,
        Self::EngineReviewScan,
        Self::EngineReviewPagePreview,
        Self::EngineReviewPreview,
        Self::EngineUndo,
        Self::HistoryList,
        Self::PathsSelect,
        Self::PathsReveal,
        Self::RecoveryList,
        Self::RfiDashboard,
        Self::PdfInspect,
        Self::RfiPrintFind,
        Self::TemplatesStatus,
        Self::TemplatesSync,
        Self::TemplatesEditable,
        Self::TemplatesOpenDraft,
        Self::TemplatesCreate,
        Self::TemplatesReplaceFile,
        Self::TemplatesSaveDraft,
        Self::TemplatesPublish,
        Self::TemplatesArchive,
        Self::TemplatesBlocks,
        Self::TemplatesEditText,
        Self::TemplatesCells,
        Self::TemplatesSuggestFromCopies,
        Self::TemplatesVersions,
        Self::TemplatesRestoreVersion,
    ];

    pub(crate) const fn owner(self) -> MethodOwner {
        MethodOwner::Rust
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::AppBootstrap => "app/bootstrap",
            Self::UpdateCheck => "update/check",
            Self::UpdateInstall => "update/install",
            Self::SettingsUpdate => "settings/update",
            Self::SettingsReset => "settings/reset",
            Self::SettingsFollowUpExceptions => "settings/followUpExceptions",
            Self::SettingsChangeFollowUpException => "settings/changeFollowUpException",
            Self::SettingsParams => "settings/params",
            Self::SettingsSaveParams => "settings/saveParams",
            Self::SettingsPresets => "settings/presets",
            Self::SettingsSavePreset => "settings/savePreset",
            Self::SettingsDeletePreset => "settings/deletePreset",
            Self::SupportDiagnostics => "support/diagnostics",
            Self::SupportCopyDiagnostics => "support/copyDiagnostics",
            Self::SupportActivityLog => "support/activityLog",
            Self::SelfTestStatus => "selfTest/status",
            Self::SelfTestRun => "selfTest/run",
            Self::SelfTestSubmit => "selfTest/submit",
            Self::AuthSignIn => "auth/signIn",
            Self::AuthSignUp => "auth/signUp",
            Self::AuthSignOut => "auth/signOut",
            Self::AuthUsernameAvailable => "auth/usernameAvailable",
            Self::AuthLoadMe => "auth/loadMe",
            Self::AuthSetUsername => "auth/setUsername",
            Self::AuthListUsers => "auth/listUsers",
            Self::AuthSetFlags => "auth/setFlags",
            Self::EnginePreview => "engine/preview",
            Self::EngineApply => "engine/apply",
            Self::EngineCancel => "engine/cancel",
            Self::EnginePrintQueueLatest => "engine/printQueueLatest",
            Self::EnginePrintQueueDiscard => "engine/printQueueDiscard",
            Self::EnginePrintQueueResume => "engine/printQueueResume",
            Self::EngineRevise => "engine/revise",
            Self::EngineCopyTable => "engine/copyTable",
            Self::EngineSignedPageComparison => "engine/signedPageComparison",
            Self::EngineReviewScan => "engine/reviewScan",
            Self::EngineReviewPagePreview => "engine/reviewPagePreview",
            Self::EngineReviewPreview => "engine/reviewPreview",
            Self::EngineUndo => "engine/undo",
            Self::HistoryList => "history/list",
            Self::PathsSelect => "paths/select",
            Self::PathsReveal => "paths/reveal",
            Self::RfiDashboard => "rfi/dashboard",
            Self::PdfInspect => "pdf/inspect",
            Self::RfiPrintFind => "rfi/printFind",
            Self::RecoveryList => "recovery/list",
            Self::TemplatesStatus => "templates/status",
            Self::TemplatesSync => "templates/sync",
            Self::TemplatesEditable => "templates/editable",
            Self::TemplatesOpenDraft => "templates/openDraft",
            Self::TemplatesCreate => "templates/create",
            Self::TemplatesReplaceFile => "templates/replaceFile",
            Self::TemplatesSaveDraft => "templates/saveDraft",
            Self::TemplatesPublish => "templates/publish",
            Self::TemplatesArchive => "templates/archive",
            Self::TemplatesBlocks => "templates/blocks",
            Self::TemplatesEditText => "templates/editText",
            Self::TemplatesCells => "templates/cells",
            Self::TemplatesSuggestFromCopies => "templates/suggestFromCopies",
            Self::TemplatesVersions => "templates/versions",
            Self::TemplatesRestoreVersion => "templates/restoreVersion",
        }
    }

    pub(super) fn authorize(self, state: &AuthState) -> Result<(), BackendError> {
        if matches!(
            self,
            Self::AppBootstrap
                | Self::UpdateCheck
                | Self::UpdateInstall
                | Self::SettingsUpdate
                | Self::SettingsReset
                | Self::SupportDiagnostics
                | Self::SupportCopyDiagnostics
                | Self::SupportActivityLog
                | Self::AuthSignIn
                | Self::AuthSignUp
                | Self::AuthSignOut
                | Self::AuthUsernameAvailable
                | Self::AuthLoadMe
                | Self::AuthSetUsername
                | Self::AuthListUsers
                | Self::AuthSetFlags
        ) {
            return Ok(());
        }
        if !state.signed_in {
            return Err(BackendError::auth_required());
        }
        if !state.allowed {
            return Err(BackendError::permission_denied());
        }
        Ok(())
    }
}
