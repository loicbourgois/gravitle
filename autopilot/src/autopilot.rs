#[derive(Clone, Copy)]
pub(super) enum Autopilot {
    Naive,
    Pid,
    Advanced,
    Mistral,
    Gpt,
    Gemini,
}

impl Autopilot {
    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Naive => "01",
            Self::Pid => "02",
            Self::Advanced => "03",
            Self::Mistral => "04",
            Self::Gpt => "05",
            Self::Gemini => "06",
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Naive => "naive",
            Self::Pid => "pid",
            Self::Advanced => "advanced",
            Self::Mistral => "mistral",
            Self::Gpt => "gpt",
            Self::Gemini => "gemini",
        }
    }
}