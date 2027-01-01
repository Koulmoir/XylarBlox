use super::Choice;
use gtk::glib;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Default, Clone, PartialEq, Eq, glib::Boxed, Serialize, Deserialize)]
#[boxed_type(name = "XylarBloxProfileUsernames")]
#[serde(transparent)]
pub struct ProfileUsernames(pub BTreeMap<String, String>);

impl ProfileUsernames {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, glib::Enum, Serialize, Deserialize)]
#[enum_type(name = "XylarBloxRuntime")]
#[serde(rename_all = "snake_case")]
pub enum Runtime {
    #[default]
    Rosemary,
    Android,
    Yx,
}

impl Choice for Runtime {
    const ALL: &'static [Self] = &[Self::Rosemary, Self::Android, Self::Yx];

    fn label(self) -> &'static str {
        match self {
            Self::Rosemary => "Rosemary",
            Self::Android => "Android",
            Self::Yx => "yx",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yx_is_a_distinct_saved_runtime_choice() {
        assert_eq!(
            Runtime::at_position(Runtime::Yx.position()),
            Some(Runtime::Yx)
        );
        assert_eq!(serde_json::to_string(&Runtime::Yx).unwrap(), "\"yx\"");
        assert_eq!(Runtime::default(), Runtime::Rosemary);
    }
}
