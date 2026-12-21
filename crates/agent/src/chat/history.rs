//! Up and down in the composer recall the earlier messages of the thread, as a shell does.

/// An arrow key past the first or the last row of the composer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrow {
    Up,
    Down,
}

/// Where the composer is among the earlier messages. Only an empty composer, or one that still
/// shows a recalled message as it was, moves through them, so a draft is never lost.
#[derive(Debug, Default)]
pub(super) struct History {
    /// How far back from the newest message, which is 0. `None` while none shows.
    position: Option<usize>,
}

impl History {
    /// The text the composer shows next, or `None` to leave it as it is. `messages` are the
    /// thread's, oldest first; `text` is what the composer shows now. Up goes back from the
    /// newest, down goes forward again and past the newest to an empty composer.
    pub(super) fn recall(&mut self, messages: &[&str], text: &str, arrow: Arrow) -> Option<String> {
        let newest_first = |position: usize| {
            messages
                .len()
                .checked_sub(position + 1)
                .and_then(|index| messages.get(index))
        };
        let shown = self.position.and_then(newest_first);
        let position = match shown {
            Some(shown) if *shown == text => self.position,
            _ if text.is_empty() => None,
            _ => return None,
        };
        let next = match (arrow, position) {
            (Arrow::Up, None) => 0,
            (Arrow::Up, Some(position)) => position + 1,
            (Arrow::Down, None) => return None,
            (Arrow::Down, Some(0)) => {
                self.position = None;
                return Some(String::new());
            }
            (Arrow::Down, Some(position)) => position - 1,
        };
        let message = newest_first(next)?;
        self.position = Some(next);
        Some(message.to_string())
    }

    /// After a send, or in a new thread: up starts again from the newest.
    pub(super) fn reset(&mut self) {
        self.position = None;
    }
}
