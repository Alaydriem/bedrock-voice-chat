/// Text after scrubbing, with every reference it now carries. The references are sent beside
/// the text so a scrubbed event is found by a `player_ref` / `server_ref` search exactly as if
/// the value had arrived in a declared field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scrubbed {
    pub text: String,
    pub player_refs: Vec<String>,
    pub server_refs: Vec<String>,
}

impl Scrubbed {
    pub fn new(text: String) -> Self {
        Self {
            text,
            player_refs: Vec::new(),
            server_refs: Vec::new(),
        }
    }

    /// Merges `other`'s references into this one and returns `other`'s text, so one
    /// accumulator gathers the references of every string in an event.
    pub fn take(&mut self, other: Scrubbed) -> String {
        Self::extend_unique(&mut self.player_refs, other.player_refs);
        Self::extend_unique(&mut self.server_refs, other.server_refs);
        other.text
    }

    pub fn push_player(&mut self, reference: String) {
        Self::extend_unique(&mut self.player_refs, [reference]);
    }

    pub fn push_server(&mut self, reference: String) {
        Self::extend_unique(&mut self.server_refs, [reference]);
    }

    fn extend_unique(into: &mut Vec<String>, references: impl IntoIterator<Item = String>) {
        for reference in references {
            if !into.contains(&reference) {
                into.push(reference);
            }
        }
    }
}
