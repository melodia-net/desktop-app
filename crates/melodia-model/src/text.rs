use serde::{Deserialize, Serialize};

use crate::{Length, is_default};

/// Text with mixed styles, music symbols and automatic values.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    /// The pieces, in reading order. A new line is `\n` in plain text.
    #[serde(default, skip_serializing_if = "is_default")]
    pub runs: Vec<TextRun>,
}

/// A stretch of text in one style.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextRun {
    /// What it says.
    pub content: TextContent,
    /// What differs from the usual style of this kind of text.
    #[serde(default, skip_serializing_if = "is_default")]
    pub style: TextStyle,
}

/// What a piece of text says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextContent {
    /// Ordinary text.
    Plain(String),
    /// Symbols of the music font, by their SMuFL code points.
    Music(String),
    /// A value that is filled in when it is drawn.
    Insert(Insert),
}

/// Values that are filled in automatically.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[expect(missing_docs, reason = "the names say it all")]
pub enum Insert {
    Title,
    Subtitle,
    Composer,
    Arranger,
    Lyricist,
    Copyright,
    PageNumber,
    PageCount,
    /// The name of the score or linked part.
    LayoutName,
    FileName,
    /// The day on which someone looks at it or prints it.
    Date,
    Time,
}

/// What a document cannot know by itself, as text for its [`Insert`]s. It is
/// not saved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it all")]
pub struct Surroundings {
    pub file_name: String,
    pub date: String,
    pub time: String,
}

/// Font choices. What is not set comes from the document's styles.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextStyle {
    /// Name of the font family.
    #[serde(default, skip_serializing_if = "is_default")]
    pub family: Option<String>,
    /// Size of the letters.
    #[serde(default, skip_serializing_if = "is_default")]
    pub size: Option<Length>,
    /// Bold.
    #[serde(default, skip_serializing_if = "is_default")]
    pub bold: Option<bool>,
    /// Italic.
    #[serde(default, skip_serializing_if = "is_default")]
    pub italic: Option<bool>,
    /// A line below the letters.
    #[serde(default, skip_serializing_if = "is_default")]
    pub underline: bool,
    /// How far the letters stand above the line, or below it if negative.
    #[serde(default, skip_serializing_if = "is_default")]
    pub raise: Length,
    /// More space after each letter, in thousandths of the size.
    #[serde(default, skip_serializing_if = "is_default")]
    pub tracking: i16,
}

impl Text {
    /// Creates text in the usual style.
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            runs: vec![TextRun {
                content: TextContent::Plain(text.into()),
                style: TextStyle::default(),
            }],
        }
    }

    /// Creates a value that is filled in automatically.
    #[must_use]
    pub fn insert(insert: Insert) -> Self {
        Self {
            runs: vec![TextRun {
                content: TextContent::Insert(insert),
                style: TextStyle::default(),
            }],
        }
    }

    /// The ordinary text without its style, symbols and automatic values.
    #[must_use]
    pub fn to_plain(&self) -> String {
        self.runs
            .iter()
            .filter_map(|run| match &run.content {
                TextContent::Plain(text) => Some(text.as_str()),
                TextContent::Music(_) | TextContent::Insert(_) => None,
            })
            .collect()
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self::plain(text)
    }
}
