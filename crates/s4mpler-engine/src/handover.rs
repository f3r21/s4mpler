//! How what plays is replaced and handed back without freeing it on the audio thread.

/// What playback plays, and what is queued to play in its place.
#[derive(Debug)]
pub(crate) struct Handover<T> {
    /// Kept when playback stops, until the next one that starts hands it back.
    pub(crate) current: T,
    /// The one that plays from the next pass when `queued`. Otherwise the one that played
    /// before, until it is handed back. One place does for both, so the engine always has
    /// room for the one it stops playing.
    other: Option<T>,
    queued: bool,
}

impl<T> Handover<T> {
    /// Puts `new` in `slot` with nothing queued. Returns the one that was current; one that
    /// was queued comes back through [`Handover::released`].
    pub(crate) fn start(slot: &mut Option<Self>, new: T) -> Option<T> {
        let (old, other) = match slot.take() {
            Some(old) => (Some(old.current), old.other),
            None => (None, None),
        };
        *slot = Some(Self {
            current: new,
            other,
            queued: false,
        });
        old
    }

    /// Queues `next` for the next pass. Returns the one queued before, or the one played
    /// before if it was not taken back yet.
    pub(crate) fn queue(&mut self, next: T) -> Option<T> {
        self.queued = true;
        self.other.replace(next)
    }

    /// Keeps the queued one, if any, from playing.
    pub(crate) fn cancel(&mut self) {
        self.queued = false;
    }

    /// Makes the queued one, if any, current.
    pub(crate) fn start_next_pass(&mut self) {
        if self.queued
            && let Some(queued) = &mut self.other
        {
            std::mem::swap(&mut self.current, queued);
            self.queued = false;
        }
    }

    /// The one that plays from the next pass.
    pub(crate) fn next(&self) -> &T {
        match &self.other {
            Some(queued) if self.queued => queued,
            _ => &self.current,
        }
    }

    /// Whether one is queued.
    pub(crate) fn is_queued(&self) -> bool {
        self.queued
    }

    /// The one let go of, if it was not taken back yet.
    pub(crate) fn released(&mut self) -> Option<T> {
        if self.queued { None } else { self.other.take() }
    }
}
