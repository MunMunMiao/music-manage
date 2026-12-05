//! Column, theme, playback, and provider identifiers.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Info,
    Debug,
}

/// Visible track-table columns. `added-at` is the only kebab-case id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ColumnId {
    Cover,
    Title,
    Artist,
    Album,
    Format,
    Health,
    Duration,
    Genre,
    Year,
    TrackNo,
    DiscNo,
    AlbumArtist,
    SampleSpec,
    Bitrate,
    Size,
    Path,
    #[serde(rename = "added-at")]
    AddedAt,
}

impl ColumnId {
    pub const ALL: [Self; 17] = [
        Self::Cover,
        Self::Title,
        Self::Artist,
        Self::Album,
        Self::Format,
        Self::Health,
        Self::Duration,
        Self::Genre,
        Self::Year,
        Self::TrackNo,
        Self::DiscNo,
        Self::AlbumArtist,
        Self::SampleSpec,
        Self::Bitrate,
        Self::Size,
        Self::Path,
        Self::AddedAt,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Title => "title",
            Self::Artist => "artist",
            Self::Album => "album",
            Self::Format => "format",
            Self::Health => "health",
            Self::Duration => "duration",
            Self::Genre => "genre",
            Self::Year => "year",
            Self::TrackNo => "trackNo",
            Self::DiscNo => "discNo",
            Self::AlbumArtist => "albumArtist",
            Self::SampleSpec => "sampleSpec",
            Self::Bitrate => "bitrate",
            Self::Size => "size",
            Self::Path => "path",
            Self::AddedAt => "added-at",
        }
    }
}

impl fmt::Display for ColumnId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PlaybackMode {
    #[default]
    Sequential,
    RepeatAll,
    RepeatOne,
    Random,
    Shuffle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockZoneId {
    Left,
    Right,
    Bottom,
}

impl DockZoneId {
    pub const ALL: [Self; 3] = [Self::Left, Self::Right, Self::Bottom];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum TranscodePresetId {
    #[serde(rename = "mp3-cbr-320")]
    Mp3Cbr320,
    #[serde(rename = "mp3-vbr-0")]
    Mp3Vbr0,
    #[serde(rename = "aac-256")]
    Aac256,
    Alac,
    #[default]
    Flac,
    #[serde(rename = "opus-160")]
    Opus160,
    Wav,
}

impl TranscodePresetId {
    pub const ALL: [Self; 7] = [
        Self::Mp3Cbr320,
        Self::Mp3Vbr0,
        Self::Aac256,
        Self::Alac,
        Self::Flac,
        Self::Opus160,
        Self::Wav,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mp3Cbr320 => "mp3-cbr-320",
            Self::Mp3Vbr0 => "mp3-vbr-0",
            Self::Aac256 => "aac-256",
            Self::Alac => "alac",
            Self::Flac => "flac",
            Self::Opus160 => "opus-160",
            Self::Wav => "wav",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReasoningEffort {
    Off,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl ReasoningEffort {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PopoutWindowKind {
    Tab,
    BottomDock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryChangeReason {
    Scan,
    Import,
    Edit,
    Undo,
    Remove,
    Roots,
    Worklists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum McpConnectionState {
    Disconnected,
    Connecting,
    Connected,
    AuthRequired,
    Error,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryView {
    All,
    NeedsAttention,
    RecentlyAdded,
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttentionReason {
    MissingFile,
    Unreadable,
    NoCover,
    NoTitle,
    NoArtist,
    NoAlbum,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchColumn {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Genre,
    Path,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortField {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Duration,
    Format,
    AddedAt,
    Path,
    Year,
    DiscNo,
    TrackNo,
    WorklistPosition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortDir {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissingField {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Genre,
    Year,
    TrackNo,
    Cover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListField {
    Artist,
    Album,
    AlbumArtist,
    Genre,
    Year,
    Format,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileFailureCode {
    Io,
    Unsupported,
    Corrupt,
    Internal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditSource {
    UiSingle,
    UiBatch,
    Agent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaseMode {
    None,
    Upper,
    Lower,
    Title,
    Sentence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BatchEditWarningKind {
    Readonly,
    Missing,
    ShortenReadonly,
    WmaMultiValue,
    CueCoverUnsupported,
    CueFieldIgnored,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TranscodeOutcomeStatus {
    Completed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FrontendLogLevel {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProviderKind {
    #[serde(rename = "openai")]
    Openai,
    #[serde(rename = "anthropic")]
    Anthropic,
    #[serde(rename = "gemini")]
    Gemini,
    #[serde(rename = "openai-compatible")]
    OpenaiCompatible,
    #[serde(rename = "ollama")]
    Ollama,
}

impl ProviderKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Openai => "openai",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::OpenaiCompatible => "openai-compatible",
            Self::Ollama => "ollama",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillSourceKind {
    Builtin,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentMessageRole {
    User,
    Assistant,
    System,
    Tool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum McpAuthKind {
    None,
    Token,
    Headers,
    Oauth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsKey {
    Locale,
    Theme,
    Library,
    Playback,
    Startup,
    Diagnostics,
    Workspace,
}

impl SettingsKey {
    pub const ALL: [Self; 7] = [
        Self::Locale,
        Self::Theme,
        Self::Library,
        Self::Playback,
        Self::Startup,
        Self::Diagnostics,
        Self::Workspace,
    ];
}
