use facet::Facet;
use std::fmt;
use std::str::FromStr;

#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ClientTitleScreen {
    TextEditor,
    InputDiag,
    DrawCanvas,
}

impl ClientTitleScreen {
    #[must_use]
    pub const fn property_value(self) -> &'static str {
        match self {
            Self::TextEditor => "text-editor",
            Self::InputDiag => "input-diag",
            Self::DrawCanvas => "draw-canvas",
        }
    }
}

impl fmt::Display for ClientTitleScreen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.property_value())
    }
}

impl FromStr for ClientTitleScreen {
    type Err = eyre::Report;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        match input.trim().to_ascii_lowercase().as_str() {
            "text-editor" | "text_editor" | "editor" => Ok(Self::TextEditor),
            "input-diag" | "input_diag" | "input-diagnostics" | "key-diag" | "key-debug" => {
                Ok(Self::InputDiag)
            }
            "draw-canvas" | "draw_canvas" | "draw" | "canvas" => Ok(Self::DrawCanvas),
            _ => {
                eyre::bail!(
                    "Invalid --title-screen '{input}'. Expected 'text-editor', 'input-diag', or 'draw-canvas'."
                );
            }
        }
    }
}
